/*
 * dvd-trace-oracle: replays InterDVD navigation scenarios on libdvdnav and
 * writes the same JSONL trace as `dvd-packer-cli trace`.
 *
 * Dev-only tool. It links libdvdnav and libdvdread (GPL-2.0-or-later) and
 * reads libdvdnav's private state through the internal headers of the
 * pinned source release, so the built program is a GPL work: it lives
 * outside the Cargo workspace, no crate depends on it, and it is never
 * shipped. See ../README.md.
 */
#ifndef DVD_TRACE_ORACLE_H
#define DVD_TRACE_ORACLE_H

#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/time.h>

#include <dvdread/dvd_reader.h>
#include <dvdread/ifo_types.h>
#include <dvdread/nav_types.h>
#include <dvdnav/dvdnav.h>

/* Private libdvdnav headers (vendor/libdvdnav-<version>/src, via -idirafter). */
#include "vm/decoder.h"
#include "vm/vm.h"
#include "dvdnav_internal.h"

/* The internal struct layout above belongs to exactly this release. */
#define ORACLE_LIBDVDNAV_VERSION "7.0.0"

/* ---- scenarios (oracle_scenario.c) ---- */

typedef enum {
    STEP_START,
    STEP_WAIT_CELL_END,
    STEP_WAIT_STILL,
    STEP_WAIT_BUTTONS,
    STEP_WAIT_TITLE,
    STEP_FOR_EACH_BUTTON,
    STEP_SELECT,
    STEP_ACTIVATE,
    STEP_UP,
    STEP_DOWN,
    STEP_LEFT,
    STEP_RIGHT,
    STEP_MENU,
    STEP_RESUME,
    STEP_NEXT_CHAPTER,
    STEP_PREV_CHAPTER,
    STEP_ANGLE,
    STEP_AUDIO,
    STEP_SUBPICTURE,
    STEP_NAV_TIMER
} step_kind_t;

typedef struct {
    step_kind_t kind;
    int arg;  /* button / angle / stream number, or a DVDMenuID_t */
    int line; /* 1-based source line */
} step_t;

typedef struct {
    char name[256];
    step_t *steps;
    int count;
} scenario_t;

/* Parses a scenario file; prints the error and returns -1 on failure. */
int scenario_load(const char *path, scenario_t *out);
void scenario_free(scenario_t *s);

/* ---- driver (oracle_driver.c) ---- */

/* Where the replay stands between two scenario steps. */
typedef enum {
    PHASE_IDLE,      /* before `start` */
    PHASE_SCANNING,  /* a cell began; reading its NAV packs for highlight info */
    PHASE_PARKED,    /* a cell plays (media skipped); waits for input or its end */
    PHASE_ADVANCING, /* the cell's end was requested: run to the next stop point */
    PHASE_STILL,     /* a still is held */
    PHASE_STOPPED
} phase_t;

typedef struct {
    const char *source;
    dvdnav_t *nav;
    phase_t phase;
    int vobus_scanned;
    FILE *out; /* JSONL destination, NULL while probing */
    int lines;
} oracle_t;

void oracle_init(oracle_t *o, const char *source, FILE *out);
void oracle_close(oracle_t *o);
/* Runs steps [from, to); returns 0, or -1 with `error` filled. */
int oracle_run_steps(oracle_t *o, const step_t *steps, int from, int to,
                     char *error, size_t error_len);
/* Pulls libdvdnav events until the replay waits for the next step. */
int oracle_settle(oracle_t *o, char *error, size_t error_len);
/* Buttons of the highlight shown now, 0 when none. */
int oracle_button_count(const oracle_t *o);

/* ---- user input steps (oracle_user_input.c) ---- */

/* Applies `start` or one user input step, then settles. */
int oracle_apply_input(oracle_t *o, const step_t *step, char *error, size_t error_len);

/* ---- trace lines (oracle_trace.c) ---- */

/* Writes one JSONL snapshot of the current navigation state. */
void trace_write_line(oracle_t *o, int stopped);

#endif
