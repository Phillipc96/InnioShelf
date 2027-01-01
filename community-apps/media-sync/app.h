/* What the pages share. SPDX-License-Identifier: MIT */
#ifndef APP_H
#define APP_H
#include "service.h"
#include "y2reborn.h"

#define SERVERS 12
#define ART 3                        /* covers on the start page */
#define ART_SIDE 54

#define QUALITY_KBITS {0, 320, 192, 128}     /* 0: the original */

typedef struct {
    int number;                      /* for good; its files are named after it */
    char type[24];
    const service *kind;             /* NULL: this version doesn't know it */
    char name[108];                  /* as the owner sees it */
    char folder[108];                /* in App Music/media-sync, for good */
    account at;
    char *chosen;                    /* lines of group, id and name: "1\t8f3a\tBjörk\n" */
    int songs;                       /* after the last sync; -1: never synced */
    int64_t synced, bytes;           /* when, seconds since 1970, and what its files take; 0: not known */
    uint32_t *art[ART];              /* some of its covers, or NULL */
} server;

typedef struct {
    y2_program *p;
    server *all[SERVERS];
    int count;
    char storage[12];                /* "sd", "internal" or "" */
    int quality;                     /* in QUALITY_KBITS */
    bool end;                        /* the app was told to end */
} app;

/* main.c: a page's answer; true when it was given. */
bool answered(app *, int answer);
bool say(app *, const char *title, const char *text);

/* sync_page.c: `only`, or all servers. */
void sync_page(app *, server *only);

/* look.c */
typedef struct { const char *title, *one; y2_icon icon; uint32_t colour; } look;
extern const look group_looks[];
const char *plural(int count);
void ago(int64_t when, char *text, size_t size);             /* "2 h ago" */
bool storage_of(app *, y2_storage *);                        /* where the owner saves; false: not chosen, or not there */
int used_part(const y2_storage *);                           /* of 1000 */
uint32_t colour_of(const server *);                          /* its tile's */
/* A cover, or `icon` where there is none yet. */
void draw_cover(y2_program *, const uint32_t *pixels, int x, int y, int side, int radius, y2_icon icon);
int draw_art(y2_program *, const server *, int y);           /* in the card; the y after it */

/* servers.c: what is kept. Every change is saved at once. */
bool load_all(app *);
void save_settings(const app *);
void save_servers(const app *);
void save_chosen(const app *, const server *);
void save_sync(const app *, const server *);                 /* `synced`, `bytes` and `art` */
server *add_server(app *, const service *, const account *, const char *name);      /* NULL: no room */
void drop_server(app *, server *);                           /* for good */
void free_server(server *);
char *file_of(const server *, const char *what, char name[40]);

/* connect.c */
void add_page(app *);
bool sign_in_page(app *, const service *, account *);        /* `url` is known to answer */

/* choose.c */
bool is_chosen(const server *, group, const char *id);
int chosen_count(const server *, group);
bool next_chosen(const char **at, group *, entry *);         /* walks `chosen` */
void choose_page(app *, server *, group);
#endif
