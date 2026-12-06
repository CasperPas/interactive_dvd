/*
 * Scenario parser: the grammar documented in dvd_core::trace
 * (crates/dvd-core/src/trace/mod.rs). Errors mirror the Rust parser.
 */
#include <ctype.h>
#include <string.h>

#include "oracle.h"

typedef struct {
    const char *word;
    step_kind_t kind;
    int needs_number;
} keyword_t;

static const keyword_t KEYWORDS[] = {
    {"start", STEP_START, 0},
    {"wait-cell-end", STEP_WAIT_CELL_END, 0},
    {"wait-still", STEP_WAIT_STILL, 0},
    {"wait-buttons", STEP_WAIT_BUTTONS, 0},
    {"wait-title", STEP_WAIT_TITLE, 0},
    {"for-each-button", STEP_FOR_EACH_BUTTON, 0},
    {"nav-timer", STEP_NAV_TIMER, 0},
    {"activate", STEP_ACTIVATE, 0},
    {"up", STEP_UP, 0},
    {"down", STEP_DOWN, 0},
    {"left", STEP_LEFT, 0},
    {"right", STEP_RIGHT, 0},
    {"resume", STEP_RESUME, 0},
    {"next-chapter", STEP_NEXT_CHAPTER, 0},
    {"prev-chapter", STEP_PREV_CHAPTER, 0},
    {"select", STEP_SELECT, 1},
    {"angle", STEP_ANGLE, 1},
    {"audio", STEP_AUDIO, 1},
    {"subpicture", STEP_SUBPICTURE, 1},
};

static int menu_id(const char *name) {
    if (strcmp(name, "root") == 0) return DVD_MENU_Root;
    if (strcmp(name, "title") == 0) return DVD_MENU_Title;
    if (strcmp(name, "audio") == 0) return DVD_MENU_Audio;
    if (strcmp(name, "subpicture") == 0) return DVD_MENU_Subpicture;
    if (strcmp(name, "angle") == 0) return DVD_MENU_Angle;
    if (strcmp(name, "chapter") == 0) return DVD_MENU_Part;
    return -1;
}

/* Parses one comment-free, trimmed line; returns 0 or -1 with `msg` set. */
static int parse_step(char *content, step_t *step, const char **msg) {
    char *keyword = strtok(content, " \t");
    char *arg = strtok(NULL, " \t");
    if (strtok(NULL, " \t") != NULL) {
        *msg = "unexpected extra word";
        return -1;
    }
    if (strcmp(keyword, "menu") == 0) {
        step->kind = STEP_MENU;
        step->arg = arg ? menu_id(arg) : -1;
        *msg = "unknown menu";
        return step->arg < 0 ? -1 : 0;
    }
    for (size_t i = 0; i < sizeof KEYWORDS / sizeof KEYWORDS[0]; i++) {
        if (strcmp(keyword, KEYWORDS[i].word) != 0) continue;
        step->kind = KEYWORDS[i].kind;
        step->arg = 0;
        if (!KEYWORDS[i].needs_number) {
            *msg = "step takes no argument";
            return arg ? -1 : 0;
        }
        char *end = NULL;
        long n = arg ? strtol(arg, &end, 10) : -1;
        if (!arg || *end != '\0' || n < 0 || n > 255) {
            *msg = "needs a number 0..255";
            return -1;
        }
        step->arg = (int)n;
        return 0;
    }
    *msg = "unknown step";
    return -1;
}

static void set_name(scenario_t *out, const char *path) {
    const char *base = path;
    for (const char *p = path; *p; p++)
        if (*p == '/' || *p == '\\') base = p + 1;
    snprintf(out->name, sizeof out->name, "%s", base);
    char *dot = strrchr(out->name, '.');
    if (dot) *dot = '\0';
}

int scenario_load(const char *path, scenario_t *out) {
    FILE *f = fopen(path, "r");
    if (!f) {
        fprintf(stderr, "cannot read scenario %s\n", path);
        return -1;
    }
    memset(out, 0, sizeof *out);
    set_name(out, path);
    char buf[512];
    int line = 0, capacity = 0, branches = 0;
    while (fgets(buf, sizeof buf, f)) {
        line++;
        char *hash = strchr(buf, '#');
        if (hash) *hash = '\0';
        char *s = buf;
        while (isspace((unsigned char)*s)) s++;
        size_t n = strlen(s);
        while (n > 0 && isspace((unsigned char)s[n - 1])) s[--n] = '\0';
        if (n == 0) continue;
        step_t step = {.line = line};
        const char *msg = NULL;
        if (parse_step(s, &step, &msg) != 0 ||
            (step.kind == STEP_FOR_EACH_BUTTON && ++branches > 1)) {
            fprintf(stderr, "scenario %s, line %d: %s\n", out->name, line,
                    msg ? msg : "only one for-each-button per scenario");
            fclose(f);
            scenario_free(out);
            return -1;
        }
        if (out->count == capacity) {
            capacity = capacity ? capacity * 2 : 16;
            out->steps = realloc(out->steps, (size_t)capacity * sizeof(step_t));
            if (!out->steps) abort();
        }
        out->steps[out->count++] = step;
    }
    fclose(f);
    return 0;
}

void scenario_free(scenario_t *s) {
    free(s->steps);
    s->steps = NULL;
    s->count = 0;
}
