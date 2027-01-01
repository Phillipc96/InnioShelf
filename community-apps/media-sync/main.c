/* Media Sync: music from the owner's own servers onto the player. The start page, a server's page and the settings are here;
 * adding a server is in connect.c, choosing in choose.c, the sync as it is seen in sync_page.c and its work in sync.c, and what
 * belongs to one service in services/. SPDX-License-Identifier: MIT */
#ifndef _GNU_SOURCE
#define _GNU_SOURCE
#endif
#include "app.h"
#include "sync.h"
#include <errno.h>
#include <stdio.h>
#include <string.h>

static const char *const quality_names[] = {"Original", "MP3 320", "MP3 192", "MP3 128"};
#define QUALITIES (int)(sizeof(quality_names) / sizeof(*quality_names))

bool answered(app *a, int answer) {
    if (answer == Y2_MUST_END) a->end = true;
    return answer >= 0;
}
bool say(app *a, const char *title, const char *text) { return answered(a, y2_message(a->p, title, text)); }

/* ---- What stands in the card ---- */

static int songs_fact(y2_program *p, int y, int songs, int64_t bytes) {
    char text[24];
    snprintf(text, sizeof(text), "%d", songs > 0 ? songs : 0);
    y = y2_fact(p, y, "Songs", text);
    if (!bytes) return y;
    y2_size_text(bytes, text, sizeof(text));
    return y2_fact(p, y, "They take", text);
}
static int title(y2_program *p, const char *text) { return y2_write_lines(p, Y2_CARD_X, Y2_CARD_Y, Y2_CARD_W, 2, text, Y2_S15, Y2_TEXT, Y2_LEFT) + 10; }
static void words(y2_program *p, int y, const char *text) { y2_write_lines(p, Y2_CARD_X, y, Y2_CARD_W, 9, text, Y2_R13, Y2_MUTED, Y2_LEFT); }
static void server_card(y2_program *p, const server *s) {
    char when[24];
    int y = draw_art(p, s, title(p, s->name));
    if (!s->kind) { words(p, y, "This version of the app doesn't know this kind of server. Update the app."); return; }
    y = songs_fact(p, y, s->songs, s->bytes);
    ago(s->synced, when, sizeof(when));
    if (s->synced || s->songs < 0) y = y2_fact(p, y, "Last sync", when);
    if (*s->at.user) y2_fact(p, y, "Account", s->at.user);
}

/* ---- A server ---- */

/* True when it is gone. */
static bool remove_page(app *a, server *s) {
    int answer = y2_menu(a->p, "Remove Server", (const y2_item[]){{"Cancel", NULL}, {"Remove, Keep Its Music", NULL}, {"Remove with Its Music", NULL}}, 3, 0);
    if (!answered(a, answer) || !answer) return false;
    if (answer == 2) {
        /* Nothing is wanted, so all in its folder is old. */
        sync_job job = {.p = a->p, .storage = *a->storage ? a->storage : "internal", .folder = s->folder, .index = "none"};
        y2_working(a->p, "Removing…", -1);
        const char *problem = sync_compare(&job);
        bool good = !problem && sync_remove_old(&job) >= 0;
        if (!good) { say(a, "Not Removed", problem ? problem : y2_music_problem(errno)); sync_free(&job); return false; }
        sync_free(&job);
    }
    y2_working(a->p, "Signing out…", -1);
    if (s->kind && s->kind->sign_out) s->kind->sign_out(a->p, &s->at);
    drop_server(a, s);
    return true;
}
static void sign_in_again(app *a, server *s) {
    account at = s->at;
    if (!sign_in_page(a, s->kind, &at)) return;
    s->at = at;
    save_servers(a);
    say(a, "Signed In", s->name);
}

enum { SYNC_ROW, FIRST_GROUP, ACCOUNT_ROW = FIRST_GROUP + GROUPS, REMOVE_ROW, SERVER_ROWS };
static void group_card(y2_program *p, const server *s, group which) {
    enum { NAMES = 9 };
    char text[120];
    int y = title(p, group_looks[which].title), count = chosen_count(s, which), seen = 0;
    group g;
    entry one;
    if (!count) {
        snprintf(text, sizeof(text), "Choose %ss. They come with the next sync, and every sync brings what is new in them.", group_looks[which].one);
        words(p, y, text);
        return;
    }
    for (const char *at = s->chosen; next_chosen(&at, &g, &one);) {
        if (g != which || seen++ >= (count > NAMES ? NAMES - 1 : NAMES)) continue;
        y2_write(p, Y2_CARD_X, y, Y2_CARD_W, one.name, Y2_R13, Y2_TEXT, Y2_LEFT);
        y += 24;
    }
    snprintf(text, sizeof(text), "and %d more", count - NAMES + 1);
    if (count > NAMES) y2_write(p, Y2_CARD_X, y, Y2_CARD_W, text, Y2_R13, Y2_MUTED, Y2_LEFT);
}
static void server_row_card(y2_program *p, void *with, int row) {
    const server *s = with;
    if (row == SYNC_ROW) server_card(p, s);
    else if (row < ACCOUNT_ROW) group_card(p, s, (group)(row - FIRST_GROUP));
    else if (row == ACCOUNT_ROW) {
        int y = title(p, *s->at.user ? s->at.user : "Account");
        y = y2_write_lines(p, Y2_CARD_X, y, Y2_CARD_W, 3, s->at.url, Y2_R11, Y2_MUTED, Y2_LEFT) + 10;
        words(p, y, "Sign in again, or with another account.");
    } else words(p, title(p, "Remove Server"), "You can keep the music it brought, or remove that too. Nothing changes on the server.");
}
static void server_page(app *a, server *s) {
    for (int row = s->songs < 0 ? FIRST_GROUP : SYNC_ROW; !a->end;) {
        char notes[GROUPS][24];
        y2_row rows[SERVER_ROWS] = {[SYNC_ROW] = {"Sync This Server", NULL, Y2_ICON_SYNC, Y2_TILE_BLUE, false},
                                    [ACCOUNT_ROW] = {"Account", *s->at.user ? s->at.user : "Sign in again", Y2_ICON_PERSON, Y2_TILE_GREEN, true},
                                    [REMOVE_ROW] = {"Remove Server", NULL, Y2_ICON_REMOVE, Y2_TILE_GREY, true}};
        for (int i = 0; i < GROUPS; i++) {
            snprintf(notes[i], sizeof(notes[i]), "%d chosen", chosen_count(s, (group)i));
            rows[FIRST_GROUP + i] = (y2_row){group_looks[i].title, notes[i], group_looks[i].icon, group_looks[i].colour, true};
        }
        row = y2_halves_menu(a->p, &(y2_halves){.title = s->name, .rows = rows, .count = SERVER_ROWS, .card = server_row_card, .with = s}, row);
        if (!answered(a, row)) return;
        if (row == SYNC_ROW) sync_page(a, s);
        else if (row < ACCOUNT_ROW) choose_page(a, s, (group)(row - FIRST_GROUP));
        else if (row == ACCOUNT_ROW) sign_in_again(a, s);
        else if (remove_page(a, s)) return;
    }
}

/* ---- Settings ---- */

static const char *storage_name(const app *a) { return !*a->storage ? "Not chosen" : strcmp(a->storage, "sd") ? "Internal Storage" : "SD card"; }
static int storage_facts(app *a, int y) {
    y2_storage there;
    char text[24], free[40];
    if (!storage_of(a, &there)) return y;
    y2_size_text(there.free, text, sizeof(text));
    snprintf(free, sizeof(free), "%s free", text);
    y = y2_fact(a->p, y, strcmp(there.id, "sd") ? "Internal" : "SD card", free);
    y2_bar(a->p, Y2_CARD_X, y + 2, Y2_CARD_W, 6, used_part(&there));
    return y + 20;
}
static void settings_card(y2_program *p, void *with, int row) {
    app *a = with;
    if (!row) { words(p, storage_facts(a, title(p, "Save To")), "New music goes here. What another storage holds already stays there."); return; }
    int y = title(p, "Music Quality");
    y = y2_write_lines(p, Y2_CARD_X, y, Y2_CARD_W, 1, quality_names[a->quality], Y2_S20, Y2_TEXT, Y2_LEFT) + 10;
    words(p, y, a->quality ? "The server makes every song smaller first. Songs you have already are loaded again."
                           : "Songs come as they are on the server. What the player can't play comes as MP3 320.");
}
static void settings_page(app *a) {
    for (int row = 0; !a->end;) {
        const y2_row rows[] = {{"Save To", storage_name(a), Y2_ICON_CARD, Y2_TILE_ORANGE, true},
                               {"Music Quality", quality_names[a->quality], Y2_ICON_SONG, Y2_TILE_PURPLE, true}};
        row = y2_halves_menu(a->p, &(y2_halves){.title = "Settings", .rows = rows, .count = 2, .card = settings_card, .with = a}, row);
        if (!answered(a, row)) return;
        if (!row) { if (answered(a, y2_choose_storage(a->p, "Save To", a->storage))) save_settings(a); continue; }
        static const char *const about[QUALITIES] = {"As on the server", "About 2.4 MB a minute", "About 1.4 MB a minute", "About 1 MB a minute"};
        y2_item items[QUALITIES];
        for (int i = 0; i < QUALITIES; i++) items[i] = (y2_item){.label = quality_names[i], .note = about[i]};
        int chosen = y2_menu(a->p, "Music Quality", items, QUALITIES, a->quality);
        if (answered(a, chosen)) { a->quality = chosen; save_settings(a); }
    }
}

/* ---- The start page ---- */

static void start_card(y2_program *p, void *with, int row) {
    app *a = with;
    if (row > 0 && row <= a->count) { server_card(p, a->all[row - 1]); return; }
    if (row == a->count + 1) { words(p, title(p, "Add Server"), "Jellyfin, Navidrome and others like it. Several servers can be synced side by side."); return; }
    if (row > a->count) {
        int y = title(p, "Settings");
        y = y2_fact(p, y, "Save to", !strcmp(a->storage, "internal") ? "Internal" : storage_name(a));
        y2_fact(p, y, "Quality", quality_names[a->quality]);
        return;
    }
    int songs = 0;
    int64_t bytes = 0;
    const server *best = NULL;
    for (int i = 0; i < a->count; i++) {
        const server *s = a->all[i];
        songs += s->songs > 0 ? s->songs : 0;
        bytes += s->bytes;
        if (s->art[0] && (!best || s->synced > best->synced)) best = s;
    }
    int y = songs_fact(p, draw_art(p, best, title(p, "Sync Now")), songs, bytes);
    y = storage_facts(a, y + 6);
    y2_write_lines(p, Y2_CARD_X, y + 4, Y2_CARD_W, 3, "Only what is new or missing is loaded.", Y2_R11, Y2_DIM, Y2_LEFT);
}
static void start_page(app *a) {
    for (int row = 0; !a->end;) {
        y2_row rows[SERVERS + 3];
        char notes[SERVERS][32], when[24], last[40];
        int n = 0;
        int64_t newest = 0;
        for (int i = 0; i < a->count; i++) if (a->all[i]->synced > newest) newest = a->all[i]->synced;
        ago(newest, when, sizeof(when));
        snprintf(last, sizeof(last), "Last: %s", when);
        rows[n++] = (y2_row){"Sync Now", newest ? last : NULL, Y2_ICON_SYNC, Y2_TILE_BLUE, false};
        for (int i = 0; i < a->count; i++) {
            const server *s = a->all[i];
            if (s->songs < 0) snprintf(notes[i], sizeof(notes[i]), "Not synced yet");
            else snprintf(notes[i], sizeof(notes[i]), "%d song%s", s->songs, plural(s->songs));
            rows[n++] = (y2_row){s->name, s->kind ? notes[i] : "Update this app", Y2_ICON_SERVER, colour_of(s), true};
        }
        rows[n++] = (y2_row){"Add Server", NULL, Y2_ICON_PLUS, Y2_TILE_GREEN, true};
        rows[n++] = (y2_row){"Settings", NULL, Y2_ICON_SETTINGS, Y2_TILE_GREY, true};
        row = y2_halves_menu(a->p, &(y2_halves){.title = "Media Sync", .first_page = true, .rows = rows, .count = n, .card = start_card, .with = a}, row);
        if (!answered(a, row)) return;
        if (row == 0) sync_page(a, NULL);
        else if (row <= a->count) { if (a->all[row - 1]->kind) server_page(a, a->all[row - 1]); }
        else if (row == n - 1) settings_page(a);
        else {
            int before = a->count;
            add_page(a);
            if (a->count > before) server_page(a, a->all[before]);
        }
    }
}

int main(void) {
    app a = {.p = y2_open()};
    if (!a.p) { perror("y2_open"); return 1; }
    if (!y2_reborn(a.p)) { perror("fonts"); return 1; }
    if (!load_all(&a)) { perror("load"); return 1; }
    if (a.quality < 0 || a.quality >= QUALITIES) a.quality = 0;
    if (!a.count) add_page(&a);
    if (a.count == 1 && a.all[0]->songs < 0 && a.all[0]->kind && !a.end) server_page(&a, a.all[0]);
    if (!a.end && a.count) start_page(&a);
    y2_close(a.p);                       /* the loader of covers may still be at work, so nothing is freed */
    return 0;
}
