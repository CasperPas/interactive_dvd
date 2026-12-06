/*
 * One JSONL trace line per libdvdnav VTS_CHANGE / CELL_CHANGE / HIGHLIGHT /
 * STILL_FRAME / STOP event, with the fields and order of dvd_core::trace.
 */
#include "oracle.h"

static const char *domain_name(DVDDomain_t domain) {
    switch (domain) {
    case DVD_DOMAIN_FirstPlay: return "fp";
    case DVD_DOMAIN_VMGM: return "vmgm";
    case DVD_DOMAIN_VTSMenu: return "vtsm";
    case DVD_DOMAIN_VTSTitle: return "vtst";
    default: return "unknown";
    }
}

void trace_write_line(oracle_t *o, int stopped) {
    if (!o->out) return;
    o->lines++;
    if (stopped) {
        fputs("{\"domain\":\"stop\",\"vts\":0,\"pgcn\":0,\"pgn\":0,\"celln\":0,"
              "\"button\":0,\"still\":0,\"audio\":-1,\"subpicture\":-1,\"angle\":0}\n",
              o->out);
        return;
    }
    dvdnav_t *nav = o->nav;
    const dvd_state_t *s = &nav->vm->state;
    /* First play has no PGC number (libdvdnav stores the FP PGC's byte
     * offset there); before any title set is loaded the trace says 0. */
    int pgcn = s->domain == DVD_DOMAIN_FirstPlay ? 0 : s->pgcN;
    int vts = s->vtsN < 0 ? 0 : s->vtsN;
    /* position_current.still is the still being held (0 when none). */
    int still = nav->position_current.still;
    /* The getters return int8_t: the hidden flag 0x80 comes back negative.
     * -1 (no stream) stays; anything else is the unsigned byte. */
    int8_t audio = dvdnav_get_active_audio_stream(nav);
    int8_t spu = dvdnav_get_active_spu_stream(nav);
    fprintf(o->out,
            "{\"domain\":\"%s\",\"vts\":%d,\"pgcn\":%d,\"pgn\":%d,\"celln\":%d,"
            "\"button\":%d,\"still\":%d,\"audio\":%d,\"subpicture\":%d,\"angle\":%d}\n",
            domain_name(s->domain), vts, pgcn, s->pgN, s->cellN,
            s->registers.SPRM[8] >> 10, still,
            audio == -1 ? -1 : (uint8_t)audio, spu == -1 ? -1 : (uint8_t)spu,
            s->registers.SPRM[3]);
}
