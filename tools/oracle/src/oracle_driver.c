/*
 * Replays scenario steps on libdvdnav.
 *
 * Media is skipped: when a cell starts, its NAV packs are read VOBU by VOBU
 * (data blocks skipped) until one carries highlight information or 32 VOBUs
 * were read, the same rule `dvd-packer-cli trace` uses to find a cell's
 * buttons. The cell then "plays" (PHASE_PARKED) until `wait-cell-end`
 * jumps to its end by marking the current VOBU as the cell's last one.
 */
#include <string.h>

#include "oracle.h"

#define VOBU_SCAN_LIMIT 32
#define WAIT_BUTTONS_LIMIT 64
#define WAIT_TITLE_LIMIT 256
#define EVENT_LIMIT 1000000

void oracle_init(oracle_t *o, const char *source, FILE *out) {
    memset(o, 0, sizeof *o);
    o->source = source;
    o->out = out;
    o->phase = PHASE_IDLE;
}

void oracle_close(oracle_t *o) {
    if (o->nav) dvdnav_close(o->nav);
    o->nav = NULL;
}

/* True when the next dvdnav_get_next_block call would report a change
 * (stop, jump, highlight or cell change) rather than read more media. */
static int change_pending(const oracle_t *o) {
    const dvdnav_t *nav = o->nav;
    const vm_t *vm = nav->vm;
    const vm_position_t *cur = &nav->position_current;
    return vm->stopped || vm->hop_channel != cur->hop_channel ||
           (vm->state.registers.SPRM[8] >> 10) != cur->button ||
           vm->state.domain != cur->domain || vm->state.vtsN != cur->vts ||
           vm->state.cellN != cur->cell || vm->state.cell_restart != cur->cell_restart ||
           nav->sync_wait;
}

/* Pulls libdvdnav events until the replay reaches a point that waits for
 * the next step: a cell playing, a still, or stop. */
int oracle_settle(oracle_t *o, char *error, size_t error_len) {
    uint8_t block[DVD_VIDEO_LB_LEN];
    for (long i = 0; i < EVENT_LIMIT; i++) {
        if (o->phase == PHASE_STOPPED) return 0;
        if (o->phase == PHASE_PARKED && !change_pending(o)) return 0;
        int32_t event = 0, len = 0;
        if (dvdnav_get_next_block(o->nav, block, &event, &len) != DVDNAV_STATUS_OK) {
            snprintf(error, error_len, "libdvdnav: %s", dvdnav_err_to_string(o->nav));
            return -1;
        }
        dvdnav_vobu_t *vobu = &o->nav->vobu;
        switch (event) {
        case DVDNAV_STOP:
            trace_write_line(o, 1);
            o->phase = PHASE_STOPPED;
            return 0;
        case DVDNAV_VTS_CHANGE:
        case DVDNAV_CELL_CHANGE:
            trace_write_line(o, 0);
            o->phase = PHASE_SCANNING;
            o->vobus_scanned = 0;
            break;
        case DVDNAV_HIGHLIGHT:
            trace_write_line(o, 0);
            break;
        case DVDNAV_STILL_FRAME:
            trace_write_line(o, 0);
            o->phase = PHASE_STILL;
            return 0;
        case DVDNAV_WAIT:
            dvdnav_wait_skip(o->nav); /* no decoder to drain */
            break;
        case DVDNAV_NAV_PACKET:
            vobu->blockN = vobu->vobu_length; /* skip the VOBU's media blocks */
            if (o->phase == PHASE_ADVANCING) {
                vobu->vobu_next = SRI_END_OF_CELL;
            } else if (o->phase == PHASE_SCANNING) {
                o->vobus_scanned++;
                if (o->nav->pci.hli.hl_gi.hli_ss || o->vobus_scanned >= VOBU_SCAN_LIMIT ||
                    vobu->vobu_next == SRI_END_OF_CELL)
                    o->phase = PHASE_PARKED;
            }
            break;
        default:
            break; /* media blocks, stream and CLUT changes, hops, NOPs */
        }
    }
    snprintf(error, error_len, "no stop point after %d libdvdnav events", EVENT_LIMIT);
    return -1;
}

/* Ends the playing cell: the current VOBU becomes the cell's last one. */
static int end_cell(oracle_t *o, char *error, size_t error_len) {
    o->nav->vobu.blockN = o->nav->vobu.vobu_length;
    o->nav->vobu.vobu_next = SRI_END_OF_CELL;
    o->phase = PHASE_ADVANCING;
    return oracle_settle(o, error, error_len);
}

static int end_still(oracle_t *o, char *error, size_t error_len) {
    dvdnav_still_skip(o->nav);
    o->phase = PHASE_ADVANCING;
    return oracle_settle(o, error, error_len);
}

int oracle_button_count(const oracle_t *o) {
    if (o->phase != PHASE_PARKED && o->phase != PHASE_STILL) return 0;
    const hl_gi_t *hl = &o->nav->pci.hli.hl_gi;
    return hl->hli_ss ? hl->btn_ns : 0;
}

static int is_title_cell(const oracle_t *o) {
    return o->phase == PHASE_PARKED && o->nav->vm->state.domain == DVD_DOMAIN_VTSTitle;
}

/* Ends cells and stills until `done` holds (wait-buttons, wait-title). */
static int advance_until(oracle_t *o, int limit, const char *what, int (*done)(const oracle_t *),
                         char *error, size_t error_len) {
    for (int i = 0; i < limit; i++) {
        if (done(o)) return 0;
        int rc;
        if (o->phase == PHASE_PARKED) rc = end_cell(o, error, error_len);
        else if (o->phase == PHASE_STILL) rc = end_still(o, error, error_len);
        else {
            snprintf(error, error_len, "stopped before a %s", what);
            return -1;
        }
        if (rc != 0) return rc;
    }
    if (done(o)) return 0;
    snprintf(error, error_len, "no %s after %d cell/still ends", what, limit);
    return -1;
}

static int has_buttons(const oracle_t *o) { return oracle_button_count(o) > 0; }

int oracle_run_steps(oracle_t *o, const step_t *steps, int from, int to, char *error,
                     size_t error_len) {
    char inner[256];
    for (int i = from; i < to; i++) {
        const step_t *s = &steps[i];
        int rc = 0;
        inner[0] = '\0';
        switch (s->kind) {
        case STEP_WAIT_CELL_END:
            if (o->phase == PHASE_PARKED) rc = end_cell(o, inner, sizeof inner);
            break;
        case STEP_WAIT_STILL:
            if (o->phase == PHASE_STILL) rc = end_still(o, inner, sizeof inner);
            break;
        case STEP_WAIT_BUTTONS:
            rc = advance_until(o, WAIT_BUTTONS_LIMIT, "button set", has_buttons, inner,
                               sizeof inner);
            break;
        case STEP_WAIT_TITLE:
            rc = advance_until(o, WAIT_TITLE_LIMIT, "title cell", is_title_cell, inner,
                               sizeof inner);
            break;
        case STEP_FOR_EACH_BUTTON:
            break;
        default:
            rc = oracle_apply_input(o, s, inner, sizeof inner);
            break;
        }
        if (rc != 0) {
            snprintf(error, error_len, "line %d: %s", s->line, inner);
            return -1;
        }
    }
    return 0;
}
