/* One game, from the shelf until it is left. SPDX-License-Identifier: GPL-2.0-only */
#include "app.h"
#include <algorithm>
#include <cmath>
#include <memory>

/* The motor of the few cartridges that had one stays still. */
void cartridge_set_rumble(unsigned) {}

namespace {
enum { FRAMES_LATE = 3, LOOK_FRAMES = 60, SPEEDS = 3 };
constexpr double FRAME_MS = 1000 / 59.7275;          /* the game's own pace; the player's screen is a little faster */
constexpr unsigned FRAME_SAMPLES = 35112, SPARE_SAMPLES = 2064;
enum class then { GO_ON, MENU, LEAVE, END };

class session {
public:
    session(y2_program *p, const game &chosen, settings &s, const std::vector<uint8_t> &file)
        : p(p), chosen(chosen), s(s), file(file), buttons(s.buttons), pixels(ACROSS * DOWN), samples(FRAME_SAMPLES + 2 * SPARE_SAMPLES) {}
    bool load();
    bool run();
private:
    void frame();
    bool turn(int frames);
    then events(double until);
    then pause(const char *title);
    then choose(int item);
    void restart();
    void keep_all();
    y2_program *p;
    const game &chosen;
    settings &s;
    const std::vector<uint8_t> &file;
    pad buttons;
    std::vector<gambatte::video_pixel_t> pixels, shown;     /* `shown` is empty when all has to be drawn */
    std::vector<gambatte::uint_least32_t> samples;
    std::unique_ptr<gambatte::GB> gb;
    std::unique_ptr<keeper> kept;
    speaker sound;
    int speed = 1, until_look = LOOK_FRAMES;
    bool lost_save = false;
};

bool session::load() {
    gb = std::make_unique<gambatte::GB>();
    gb->setInputGetter(&buttons);
    if (gb->load(file.data(), static_cast<unsigned>(file.size()))) return false;
    picture_colours(*gb, file, s.colours);
    kept = std::make_unique<keeper>(p, *gb, file, chosen.path);
    return true;
}
/* From the start, as if switched off and on: what the game saved stays. */
void session::restart() {
    kept->save();
    gb->reset();
    picture_colours(*gb, file, s.colours);
}
void session::keep_all() {
    lost_save = !kept->save();
    kept->keep("left");
}
/* Until the game has drawn a picture, or as long as one takes: with its screen off it draws none. */
void session::frame() {
    for (unsigned done = 0; done < FRAME_SAMPLES;) {
        unsigned count = FRAME_SAMPLES - done;
        long drawn = gb->runFor(pixels.data(), ACROSS, samples.data(), samples.size(), count);
        sound.add(samples.data(), count);
        done += count;
        if (drawn >= 0) return;
    }
}
/* False when the headphones went. */
bool session::turn(int frames) {
    for (int i = 0; i < frames; i++) {
        bool heard = sound.begin_frame(speed);
        for (int k = 0; k < speed; k++) { buttons.next_frame(); frame(); }
        sound.end_frame();
        if (!heard) return false;
    }
    if ((until_look -= frames) <= 0) { kept->look(); until_look = LOOK_FRAMES; }
    if (pixels == shown) return true;
    picture_show(p, pixels.data(), s.size);
    y2_present(p);
    shown = pixels;
    return true;
}
then session::events(double until) {
    for (;;) {
        y2_event e = y2_wait(p, std::max(0, static_cast<int>(std::ceil(until - static_cast<double>(y2_ms())))));
        if (e.kind == Y2_END) return then::END;
        if (e.kind == Y2_NOTHING) return then::GO_ON;
        if (!buttons.take(e)) continue;
        return pause(chosen.name.c_str());
    }
}
then session::choose(int item) {
    int answer = 0;
    switch (item) {
    case 0: return then::GO_ON;
    case 1: y2_working(p, kept->keep("kept") ? "This moment is kept." : "There is no room to keep it.", -1); y2_wait(p, 900); break;
    case 2:
        answer = y2_confirm(p, "Back to the kept moment?", "What you did in the game since then is lost, also what the game saved.", "Go Back");
        if (answer == 1 && kept->go_back("kept")) { picture_colours(*gb, file, s.colours); return then::GO_ON; }
        break;
    case 3: speed = speed % SPEEDS + 1; break;
    case 4: s.size = (s.size + 1) % SIZES; break;
    case 5: s.colours = (s.colours + 1) % COLOURS; picture_colours(*gb, file, s.colours); break;
    case 6: s.sound = !s.sound; break;
    case 7: if (!volume_page(p)) answer = Y2_MUST_END; break;
    case 8: answer = y2_message(p, "Buttons", layout_help[s.buttons]); break;
    case 9:
        answer = y2_confirm(p, "Restart the game?", "It begins as if it was switched off and on. What the game saved stays.", "Restart");
        if (answer == 1) { restart(); return then::GO_ON; }
        break;
    default: return then::LEAVE;
    }
    return answer == Y2_MUST_END ? then::END : then::MENU;
}
then session::pause(const char *title) {
    static const char *const speeds[SPEEDS] = {"Normal", "Double", "Triple"};
    sound.close();
    buttons.let_go();
    keep_all();
    if (lost_save) title = "No room to save";
    for (int row = 0;;) {
        const y2_item items[] = {{"Go On", nullptr}, {"Keep This Moment", nullptr},
            {"Back to the Kept Moment", kept->has("kept") ? nullptr : "none"}, {"Speed", speeds[speed - 1]}, {"Picture", size_names[s.size]},
            {"Colours", gb->isCgb() ? "of the game" : colour_names[s.colours]}, {"Sound", s.sound ? "On" : "Off"}, {"Volume", nullptr},
            {"Buttons", nullptr}, {"Restart the Game", nullptr}, {"Another Game", nullptr}};
        constexpr int COUNT = sizeof(items) / sizeof(*items);
        row = y2_menu(p, title, items, COUNT, row);
        if (row == Y2_MUST_END) return then::END;
        if (row == Y2_WENT_BACK) row = 0;
        if (row == 2 && !kept->has("kept")) continue;
        then what = choose(row);
        if (what == then::MENU) continue;
        if (what == then::GO_ON) {
            shown.clear();
            y2_fill(p, 0, 0, y2_width(p), y2_height(p), 0);
            if (s.sound) sound.open(p);
        }
        return what;
    }
}
bool session::run() {
    kept->go_back("left");
    picture_colours(*gb, file, s.colours);
    y2_fill(p, 0, 0, y2_width(p), y2_height(p), 0);
    if (s.sound) sound.open(p);
    then what = then::GO_ON;
    for (double due = static_cast<double>(y2_ms()); what == then::GO_ON;) {
        int late = static_cast<int>((static_cast<double>(y2_ms()) - due) / FRAME_MS);
        if (late >= FRAMES_LATE) { due = static_cast<double>(y2_ms()); late = 0; }      /* it was paused */
        bool heard = turn(1 + late);
        due += FRAME_MS * (1 + late);
        if (!heard) what = pause("The headphones are out");
        else if (!y2_lit(p)) what = pause(chosen.name.c_str());
        else what = events(due);
    }
    sound.close();
    keep_all();
    return what != then::END;
}
}

bool play(y2_program *p, const game &chosen, settings &s) {
    const char *why;
    y2_working(p, chosen.name.c_str(), -1);
    std::vector<uint8_t> file = read_game(p, chosen.path, &why);
    if (file.empty()) return y2_message(p, chosen.name.c_str(), why) != Y2_MUST_END;
    session now(p, chosen, s, file);
    if (!now.load()) return y2_message(p, chosen.name.c_str(), "This kind of cartridge can't be played here, or the file is damaged.") != Y2_MUST_END;
    return now.run();
}
