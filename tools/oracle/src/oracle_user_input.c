/*
 * `start` and user input steps, mapped to the libdvdnav calls listed in
 * dvd_core::trace. Inputs prohibited by the current PGC's UOP mask are
 * skipped, as the InterDVD VM ignores them (libdvdnav does not check).
 */
#include <stdarg.h>
#include <string.h>

#include "oracle.h"

/* libdvdnav log output: errors only. */
static void log_errors(void *priv, dvdnav_logger_level_t level, const char *fmt, va_list va) {
    (void)priv;
    if (level != DVDNAV_LOGGER_LEVEL_ERROR) return;
    fputs("libdvdnav: ", stderr);
    vfprintf(stderr, fmt, va);
    fputc('\n', stderr);
}
static const dvdnav_logger_cb LOGGER = {log_errors};

static int start(oracle_t *o, char *error, size_t error_len) {
    oracle_close(o);
    if (strcmp(dvdnav_version(), ORACLE_LIBDVDNAV_VERSION) != 0) {
        snprintf(error, error_len, "libdvdnav %s found, the oracle is built for %s",
                 dvdnav_version(), ORACLE_LIBDVDNAV_VERSION);
        return -1;
    }
    if (dvdnav_open2(&o->nav, NULL, &LOGGER, o->source) != DVDNAV_STATUS_OK) {
        snprintf(error, error_len, "dvdnav_open failed for %s", o->source);
        o->nav = NULL;
        return -1;
    }
    dvdnav_set_readahead_flag(o->nav, 0);
    o->phase = PHASE_SCANNING;
    return oracle_settle(o, error, error_len);
}

/* UOP check on the current PGC's prohibited-operation mask. */
static int prohibited(const oracle_t *o, step_kind_t kind, int menu) {
    const pgc_t *pgc = o->nav->vm->state.pgc;
    if (!pgc) return 0;
    const user_ops_t *u = &pgc->prohibited_ops;
    switch (kind) {
    case STEP_SELECT:
    case STEP_ACTIVATE:
    case STEP_UP:
    case STEP_DOWN:
    case STEP_LEFT:
    case STEP_RIGHT: return u->button_select_or_activate;
    case STEP_RESUME: return u->resume;
    case STEP_NEXT_CHAPTER: return u->next_pg_search;
    case STEP_PREV_CHAPTER: return u->prev_or_top_pg_search;
    case STEP_ANGLE: return u->angle_change;
    case STEP_AUDIO: return u->audio_stream_change;
    case STEP_SUBPICTURE: return u->subpic_stream_change;
    case STEP_MENU:
        switch (menu) {
        case DVD_MENU_Title: return u->title_menu_call;
        case DVD_MENU_Root: return u->root_menu_call;
        case DVD_MENU_Subpicture: return u->subpic_menu_call;
        case DVD_MENU_Audio: return u->audio_menu_call;
        case DVD_MENU_Angle: return u->angle_menu_call;
        default: return u->chapter_menu_call;
        }
    default: return 0;
    }
}

/* Stream changes write SPRM 1 / 2 the way SetSTN does, after the same
 * availability check as the InterDVD VM (stream present in the PGC). */
static void set_stream(oracle_t *o, const step_t *s) {
    vm_t *vm = o->nav->vm;
    const pgc_t *pgc = vm->state.pgc;
    if (s->kind == STEP_AUDIO) {
        if (s->arg < 8 && (pgc->audio_control[s->arg] & 0x8000))
            vm->state.registers.SPRM[1] = (uint16_t)s->arg;
    } else if (pgc->subp_control[s->arg & 0x3f] & 0x80000000u) {
        vm->state.registers.SPRM[2] = (uint16_t)(s->arg & 0x7f);
    }
}

int oracle_apply_input(oracle_t *o, const step_t *s, char *error, size_t error_len) {
    if (s->kind == STEP_START) return start(o, error, error_len);
    if (!o->nav || o->phase == PHASE_STOPPED || !o->nav->vm->state.pgc) return 0;
    if (prohibited(o, s->kind, s->arg)) return 0;
    dvdnav_t *nav = o->nav;
    pci_t *pci = &nav->pci;
    DVDDomain_t domain = nav->vm->state.domain;
    /* Failed libdvdnav calls (no menu, no such button, ...) are ignored,
     * like inputs the InterDVD VM cannot apply. */
    switch (s->kind) {
    case STEP_SELECT: dvdnav_button_select(nav, pci, s->arg); break;
    case STEP_ACTIVATE: dvdnav_button_activate(nav, pci); break;
    case STEP_UP: dvdnav_upper_button_select(nav, pci); break;
    case STEP_DOWN: dvdnav_lower_button_select(nav, pci); break;
    case STEP_LEFT: dvdnav_left_button_select(nav, pci); break;
    case STEP_RIGHT: dvdnav_right_button_select(nav, pci); break;
    case STEP_MENU: dvdnav_menu_call(nav, (DVDMenuID_t)s->arg); break;
    case STEP_RESUME:
        /* Escape resumes only from a menu with resume information; without
         * it libdvdnav would open the root menu instead, which `resume`
         * does not mean. */
        if (domain != DVD_DOMAIN_VTSTitle && domain != DVD_DOMAIN_FirstPlay &&
            nav->vm->state.rsm_vtsN != 0)
            dvdnav_menu_call(nav, DVD_MENU_Escape);
        break;
    case STEP_NEXT_CHAPTER: dvdnav_next_pg_search(nav); break;
    case STEP_PREV_CHAPTER: dvdnav_prev_pg_search(nav); break;
    case STEP_ANGLE: dvdnav_angle_change(nav, s->arg); break;
    case STEP_AUDIO:
    case STEP_SUBPICTURE: set_stream(o, s); break;
    case STEP_NAV_TIMER: break; /* libdvdnav has no navigation timer */
    default: break;
    }
    return oracle_settle(o, error, error_len);
}
