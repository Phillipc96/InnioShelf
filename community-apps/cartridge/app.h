/* Cartridge: plays the owner's own Game Boy and Game Boy Color games. SPDX-License-Identifier: GPL-2.0-only */
#ifndef CARTRIDGE_APP_H
#define CARTRIDGE_APP_H
#include "gambatte/gambatte.h"
#include "y2ui.h"
#include <cstdint>
#include <string>
#include <vector>

enum { ACROSS = 160, DOWN = 144, RATE = 44100 };

struct settings {
    int buttons = 0, colours = 0, size = 0;
    bool sound = true;
    std::string last;                      /* the game played last, as in `game::path` */
};

/* games.cpp: what is on the storages. */
struct game { std::string path, name; };
std::vector<game> find_games(y2_program *);
/* The file, or nothing with the reason in `why`. */
std::vector<uint8_t> read_game(y2_program *, const std::string &path, const char **why);

/* keep.cpp: what a game saves by itself, and the moment it was left at. */
class keeper {
public:
    keeper(y2_program *, gambatte::GB &, const std::vector<uint8_t> &file, const std::string &path);
    /* Once a second: what the game wrote is saved when it has finished writing. */
    void look();
    /* Now: the game's own save. False when it could not be written. */
    bool save();
    /* The moment itself: where the game was left ("left") or what the owner kept ("kept"). */
    bool keep(const char *what);
    bool has(const char *what);
    /* Back to it. The moment of leaving counts only while the game's own save is still the one of then. */
    bool go_back(const char *what);
private:
    std::string name(const char *what) const;
    std::vector<uint8_t> battery() const;
    y2_program *p;
    gambatte::GB &gb;
    uint32_t mark;
    std::vector<uint8_t> saved, seen;
    uint64_t clock = 0;
    int waited = 0;
};

/* picture.cpp */
enum { LARGE, EXACT, WIDE, SIZES };
extern const char *const size_names[SIZES];
void picture_show(y2_program *, const gambatte::video_pixel_t *pixels, int size);
enum { AS_COLOR, GREEN, GREY, COLOURS };
extern const char *const colour_names[COLOURS];
void picture_colours(gambatte::GB &, const std::vector<uint8_t> &file, int colours);

/* sound.cpp: from the 2 MHz of the game to the player's rate, never far behind the picture. */
class speaker {
public:
    ~speaker() { close(); }
    void open(y2_program *p);
    void close();
    bool is_open() const { return out != nullptr; }
    /* False when the headphones went. */
    bool begin_frame(int speed);
    void add(const gambatte::uint_least32_t *samples, unsigned count);
    void end_frame();
private:
    void push(float left, float right);
    y2_sound *out = nullptr;
    float step = 0, left_over = 0, sum[2] = {}, before[2] = {}, level[2] = {};
    std::vector<int16_t> ready;
};

/* pad.cpp: the player's buttons as those of the game. */
class pad : public gambatte::InputGetter {
public:
    explicit pad(int layout) : layout(layout) {}
    /* True when the pause menu is wanted. */
    bool take(const y2_event &);
    void next_frame();                     /* taps end by themselves */
    void let_go();
    unsigned operator()() override;
private:
    void tap(unsigned button);
    bool turned(bool on);
    int layout;
    unsigned held = 0, tapped = 0;
    int tap_left = 0;
    unsigned struck = 0;                   /* pressed just now: seen by the game however short it was */
    int struck_left = 0;
    std::vector<unsigned> taps;
    int64_t back_since = 0, wheel_at = 0;
    int wheel_steps = 0;
};
enum { SIDE, WHEEL, LAYOUTS };
extern const char *const layout_names[LAYOUTS];
extern const char *const layout_help[LAYOUTS];

/* play.cpp: one game until it is left. False when the app has to end. */
bool play(y2_program *, const game &, settings &);
bool volume_page(y2_program *);
#endif
