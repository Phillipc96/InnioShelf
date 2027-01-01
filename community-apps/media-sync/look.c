/* What several pages draw, and words for times and sizes. SPDX-License-Identifier: MIT */
#ifndef _GNU_SOURCE
#define _GNU_SOURCE
#endif
#include "app.h"
#include <errno.h>
#include <stdio.h>
#include <string.h>
#include <time.h>

const look group_looks[GROUPS] = {{"Playlists", "playlist", Y2_ICON_PLAYLIST, Y2_TILE_ORANGE}, {"Artists", "artist", Y2_ICON_PERSON, Y2_TILE_BLUE},
                                  {"Albums", "album", Y2_ICON_ALBUM, Y2_TILE_PURPLE}};

const char *plural(int count) { return count == 1 ? "" : "s"; }
void ago(int64_t when, char *text, size_t size) {
    int64_t minutes = when ? ((int64_t)time(NULL) - when) / 60 : -1;
    if (minutes < 0) snprintf(text, size, "%s", when ? "Before" : "Never");         /* the player's clock was wrong once */
    else if (minutes < 2) snprintf(text, size, "Just now");
    else if (minutes < 60) snprintf(text, size, "%d min ago", (int)minutes);
    else if (minutes < 48 * 60) snprintf(text, size, "%d h ago", (int)(minutes / 60));
    else snprintf(text, size, "%d days ago", (int)(minutes / 1440));
}
bool storage_of(app *a, y2_storage *found) {
    y2_storage there[2];
    for (int i = y2_music_storages(a->p, there); i-- > 0;)
        if (!strcmp(there[i].id, a->storage)) { *found = there[i]; return true; }
    return false;
}
int used_part(const y2_storage *s) { return s->total > 0 ? (int)((s->total - s->free) * 1000 / s->total) : 0; }
uint32_t colour_of(const server *s) { return (const uint32_t[]){Y2_TILE_PURPLE, Y2_TILE_TEAL, Y2_TILE_ORANGE}[s->number % 3]; }
void draw_cover(y2_program *p, const uint32_t *pixels, int x, int y, int side, int radius, y2_icon icon) {
    if (pixels) y2_round_image(p, x, y, side, side, pixels, radius);
    else {
        y2_round(p, x, y, side, side, radius, Y2_GLASS_FAINT);
        y2_draw_icon(p, icon, x + side / 4, y + side / 4, side / 2, Y2_DIM);
    }
}
int draw_art(y2_program *p, const server *s, int y) {
    bool any = false;
    for (int i = 0; s && i < ART; i++) {
        if (!s->art[i]) continue;
        y2_round_image(p, Y2_CARD_X + i * (ART_SIDE + 6), y, ART_SIDE, ART_SIDE, s->art[i], 6);
        any = true;
    }
    return any ? y + ART_SIDE + 14 : y;
}
