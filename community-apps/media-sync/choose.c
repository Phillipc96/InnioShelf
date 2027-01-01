/* Choosing playlists, artists and albums of a server. SPDX-License-Identifier: MIT */
#ifndef _GNU_SOURCE
#define _GNU_SOURCE
#endif
#include "app.h"
#include "covers.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

bool next_chosen(const char **at, group *g, entry *one) {
    while (**at) {
        const char *line = *at, *end = strchrnul(line, '\n'), *id = memchr(line, '\t', (size_t)(end - line));
        const char *name = id ? memchr(id + 1, '\t', (size_t)(end - id - 1)) : NULL;
        *at = *end ? end + 1 : end;
        if (!name || *line < '0' || *line >= '0' + GROUPS) continue;
        *g = (group)(*line - '0');
        snprintf(one->id, sizeof(one->id), "%.*s", (int)(name - id - 1), id + 1);
        snprintf(one->name, sizeof(one->name), "%.*s", (int)(end - name - 1), name + 1);
        return true;
    }
    return false;
}
static char *line_of(const server *s, group g, const char *id) {
    char start[140];
    int size = snprintf(start, sizeof(start), "%d\t%s\t", (int)g, id);
    for (char *at = s->chosen; at && *at; at = strchr(at, '\n') ? strchr(at, '\n') + 1 : NULL)
        if (!strncmp(at, start, (size_t)size)) return at;
    return NULL;
}
bool is_chosen(const server *s, group g, const char *id) { return line_of(s, g, id); }
int chosen_count(const server *s, group wanted) {
    int count = 0;
    group g;
    entry one;
    for (const char *at = s->chosen; next_chosen(&at, &g, &one);) count += g == wanted;
    return count;
}
static void toggle(server *s, group g, const entry *one) {
    char *at = line_of(s, g, one->id), *more = NULL, name[200];
    if (at) {
        char *end = strchrnul(at, '\n');
        end += *end == '\n';
        memmove(at, end, strlen(end) + 1);
        return;
    }
    snprintf(name, sizeof(name), "%s", one->name);
    for (char *c = name; *c; c++) if ((unsigned char)*c < 32) *c = ' ';
    if (asprintf(&more, "%s%d\t%s\t%s\n", s->chosen, (int)g, one->id, name) > 0) { free(s->chosen); s->chosen = more; }
}

/* What the page shows: first what is chosen, then what the server has. */
typedef struct {
    entries rows;
    int asked;                       /* how many the server told of */
    bool more;
    char search[80];
} choice;

static entry *shown(const choice *c, const char *id) {
    for (int i = 0; i < c->rows.count; i++) if (!strcmp(c->rows.all[i].id, id)) return &c->rows.all[i];
    return NULL;
}
static const char *begin(choice *c, const server *s, group wanted) {
    group g;
    entry one;
    c->rows.count = 0; c->asked = 0; c->more = true;
    if (*c->search) return NULL;
    if (wanted == PLAYLISTS && !entries_add(&c->rows, &(entry){.id = FAVORITES, .name = "Favorites"})) return NO_MEMORY;
    for (const char *at = s->chosen; next_chosen(&at, &g, &one);)
        if (g == wanted && !shown(c, one.id) && !entries_add(&c->rows, &one)) return NO_MEMORY;
    return NULL;
}
static const char *get_more(app *a, const server *s, group g, choice *c) {
    entry *found = NULL;
    int count = 0, before = c->rows.count;
    y2_working(a->p, "Loading…", -1);
    const char *problem = s->kind->list(a->p, &s->at, g, c->search, c->asked, &found, &count, &c->more);
    for (int i = 0; i < count && !problem; i++) {
        /* Only what was chosen can be there twice. */
        entry *twice = is_chosen(s, g, found[i].id) ? shown(c, found[i].id) : NULL;
        if (twice) *twice = found[i];    /* now its cover is known too */
        else if (!entries_add(&c->rows, &found[i])) problem = NO_MEMORY;
    }
    c->asked += count;
    c->more = c->more && (count || before != c->rows.count);
    free(found);
    return problem;
}
/* ---- The page: Search, the rows, and Show More while there are others ---- */

enum { TOP = 40, TALL = 54, SHOWN = 5, COVER = 42, FOOT = 314 };
static void draw_choice(app *a, const server *s, group g, const choice *c, int i, int y, bool focus) {
    const look *l = &group_looks[g];
    const entry *one = &c->rows.all[i];
    bool favorites = g == PLAYLISTS && !strcmp(one->id, FAVORITES);
    const char *about = favorites ? "What you marked on the server" : one->about;
    if (favorites) y2_tile(a->p, Y2_ICON_HEART, 22, y + 6, COVER, 6, Y2_RED);
    else draw_cover(a->p, cover_get(a->p, s->kind, &s->at, one->cover, COVER), 22, y + 6, COVER, g == ARTISTS ? COVER / 2 : 6, l->icon);
    y2_write(a->p, 78, y + (*about ? 7 : 17), 340, one->name, focus ? Y2_S15 : Y2_R15, Y2_TEXT, Y2_LEFT);
    y2_write(a->p, 78, y + 30, 340, about, Y2_R11, Y2_MUTED, Y2_LEFT);
    y2_mark(a->p, 438, y + 16, is_chosen(s, g, one->id));
}
static void draw_tool(y2_program *p, y2_icon icon, const char *label, const char *note, int y, bool focus) {
    y2_tile(p, icon, 29, y + 13, 28, 8, Y2_TILE_GREY);
    y2_write(p, 78, y + 17, 140, label, focus ? Y2_S15 : Y2_R15, Y2_TEXT, Y2_LEFT);
    y2_write(p, 220, y + 18, 236, note, Y2_R13, Y2_MUTED, Y2_RIGHT);
}
static void draw_page(app *a, const server *s, group g, const choice *c, const y2_storage *there, int first, int at) {
    char text[80], size[24];
    int count = c->rows.count + 1 + c->more, chosen = chosen_count(s, g);
    y2_program *p = a->p;
    y2_page(p, group_looks[g].title, true);
    for (int i = first; i < count && i < first + SHOWN; i++) {
        int y = TOP + (i - first) * TALL;
        if (i == at) y2_round(p, 10, y, 460, TALL, 12, Y2_GLASS);
        if (!i) draw_tool(p, Y2_ICON_SEARCH, "Search", c->search, y, i == at);
        else if (i > c->rows.count) draw_tool(p, Y2_ICON_MORE, "Show More", "", y, i == at);
        else draw_choice(a, s, g, c, i - 1, y, i == at);
    }
    y2_rail(p, 474, TOP, SHOWN * TALL, first, SHOWN, count);
    y2_round(p, 0, FOOT, 480, 60, 0, Y2_GLASS_FAINT);
    snprintf(text, sizeof(text), "%d %s%s chosen", chosen, group_looks[g].one, plural(chosen));
    y2_write(p, 16, FOOT + 6, 220, text, Y2_S13, Y2_TEXT, Y2_LEFT);
    if (!there->total) return;
    y2_size_text(there->free, size, sizeof(size));
    snprintf(text, sizeof(text), "%s · %s free", there->name, size);
    y2_write(p, 240, FOOT + 8, 224, text, Y2_R11, Y2_MUTED, Y2_RIGHT);
    y2_bar(p, 16, FOOT + 32, 448, 5, used_part(there));
}
/* The row chosen, as y2_menu(). */
static int show(app *a, const server *s, group g, const choice *c, const y2_storage *there, int *first, int at) {
    for (bool draw = true;;) {
        if (draw) {
            *first = at < *first ? at : at >= *first + SHOWN ? at - SHOWN + 1 : *first;
            draw_page(a, s, g, c, there, *first, at);
            y2_present(a->p);
        }
        y2_event e = y2_wait(a->p, 150);
        int count = c->rows.count + 1 + c->more, to = at;
        draw = e.kind == Y2_REDRAW || (y2_lit(a->p) && cover_came());
        if (e.kind == Y2_END) return Y2_MUST_END;
        if (e.kind == Y2_RELEASED && e.button == Y2_BACK) return Y2_WENT_BACK;
        if (e.kind != Y2_PRESSED) continue;
        if (e.button == Y2_SELECT) return at;
        if (e.button == Y2_WHEEL_ON) to++;
        if (e.button == Y2_WHEEL_BACK) to--;
        if (e.button == Y2_NEXT) to += SHOWN;
        if (e.button == Y2_PREVIOUS) to -= SHOWN;
        to = to < 0 ? 0 : to >= count ? count - 1 : to;
        draw = draw || to != at;
        at = to;
    }
}
void choose_page(app *a, server *s, group g) {
    choice c = {0};
    y2_storage there = {0};
    int first = 0;
    const char *problem = begin(&c, s, g);
    if (!problem) problem = get_more(a, s, g, &c);
    storage_of(a, &there);
    for (int row = c.rows.count ? 1 : 0; !problem;) {
        row = show(a, s, g, &c, &there, &first, row);
        if (!answered(a, row)) break;
        if (row > c.rows.count) problem = get_more(a, s, g, &c);
        else if (row) { toggle(s, g, &c.rows.all[row - 1]); save_chosen(a, s); }
        else if (answered(a, y2_enter_text(a->p, "Search", c.search, sizeof(c.search)))) {
            problem = begin(&c, s, g);
            if (!problem) problem = get_more(a, s, g, &c);
            row = c.rows.count ? 1 : 0;
            first = 0;
        }
        if (a->end) break;
    }
    if (problem && !a->end) say(a, group_looks[g].title, problem);
    free(c.rows.all);
}
