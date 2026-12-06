/*
 * dvd-trace-oracle <SOURCE> --out <DIR> <SCENARIO.txt>...
 *     Replays each scenario on libdvdnav and writes <DIR>/<label>.jsonl,
 *     labelled like `dvd-packer-cli trace` (<name> or <name>.b<n>).
 * dvd-trace-oracle <SOURCE> --titles
 *     Prints libdvdnav's title, chapter and angle counts.
 */
#include <string.h>

#include "oracle.h"

static int print_titles(const char *source) {
    dvdnav_t *nav = NULL;
    if (dvdnav_open(&nav, source) != DVDNAV_STATUS_OK) {
        fprintf(stderr, "dvdnav_open failed for %s\n", source);
        return 1;
    }
    int32_t titles = 0;
    dvdnav_get_number_of_titles(nav, &titles);
    printf("titles %d\n", titles);
    for (int32_t t = 1; t <= titles; t++) {
        int32_t parts = 0, angles = 0;
        dvdnav_get_number_of_parts(nav, t, &parts);
        dvdnav_get_number_of_angles(nav, t, &angles);
        printf("title %d chapters %d angles %d\n", t, parts, angles);
    }
    dvdnav_close(nav);
    return 0;
}

/* One run: fresh libdvdnav instance, steps [0, split) then an optional
 * `select <button>`, then steps [resume, count). */
static int run_one(const char *source, const char *out_dir, const scenario_t *sc,
                   const char *label, int split, int button, int resume) {
    char path[1024];
    snprintf(path, sizeof path, "%s/%s.jsonl", out_dir, label);
    FILE *out = fopen(path, "w");
    if (!out) {
        fprintf(stderr, "cannot create %s\n", path);
        return 1;
    }
    oracle_t o;
    oracle_init(&o, source, out);
    char error[512] = "";
    int rc = oracle_run_steps(&o, sc->steps, 0, split, error, sizeof error);
    if (rc == 0 && button > 0) {
        step_t select = {STEP_SELECT, button, sc->steps[split].line};
        rc = oracle_run_steps(&o, &select, 0, 1, error, sizeof error);
    }
    if (rc == 0) rc = oracle_run_steps(&o, sc->steps, resume, sc->count, error, sizeof error);
    oracle_close(&o);
    fclose(out);
    printf("%s: %d line(s) -> %s\n", label, o.lines, path);
    if (rc != 0) fprintf(stderr, "%s: ended early: %s\n", label, error);
    return 0;
}

static int run_scenario(const char *source, const char *out_dir, const scenario_t *sc) {
    int at = -1;
    for (int i = 0; i < sc->count; i++)
        if (sc->steps[i].kind == STEP_FOR_EACH_BUTTON) at = i;
    if (at < 0) return run_one(source, out_dir, sc, sc->name, sc->count, 0, sc->count);

    /* Probe: replay the prefix without output to count the buttons shown. */
    oracle_t probe;
    oracle_init(&probe, source, NULL);
    char error[512] = "";
    int rc = oracle_run_steps(&probe, sc->steps, 0, at, error, sizeof error);
    int count = rc == 0 ? oracle_button_count(&probe) : 0;
    oracle_close(&probe);
    if (count == 0) {
        /* Same as the VM: write the prefix trace under the scenario name. */
        run_one(source, out_dir, sc, sc->name, at, 0, sc->count);
        if (rc == 0)
            fprintf(stderr, "%s: line %d: for-each-button: no buttons shown\n", sc->name,
                    sc->steps[at].line);
        return 0;
    }
    char label[300];
    for (int b = 1; b <= count; b++) {
        snprintf(label, sizeof label, "%s.b%d", sc->name, b);
        run_one(source, out_dir, sc, label, at, b, at + 1);
    }
    return 0;
}

int main(int argc, char **argv) {
    if (argc == 3 && strcmp(argv[2], "--titles") == 0) return print_titles(argv[1]);
    if (argc < 5 || strcmp(argv[2], "--out") != 0) {
        fprintf(stderr,
                "usage: %s <SOURCE> --out <DIR> <SCENARIO.txt>...\n"
                "       %s <SOURCE> --titles\n",
                argv[0], argv[0]);
        return 2;
    }
    int failed = 0;
    for (int i = 4; i < argc; i++) {
        scenario_t sc;
        if (scenario_load(argv[i], &sc) != 0) {
            failed = 1;
            continue;
        }
        failed |= run_scenario(argv[1], argv[3], &sc);
        scenario_free(&sc);
    }
    return failed;
}
