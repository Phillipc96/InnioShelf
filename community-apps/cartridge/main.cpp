/* Cartridge: the shelf with the games, and what is remembered. SPDX-License-Identifier: GPL-2.0-only */
#include "app.h"
#include <cstdio>
#include <cstdlib>

namespace {
const char *const WHERE =
    "Cartridge comes without games. It plays the files of your own ones, ending in .gb or .gbc.\n\n"
    "Connect the player to a computer and copy them into a folder called Games on the SD card or on Internal Storage. Unpack "
    "zip files first.\n\nA save of another emulator is taken over when it lies beside the game under the same name, ending in .sav.\n\n"
    "Bluetooth headphones can't play apps.";

void save(y2_program *p, const settings &s) {
    std::string text = "1 " + std::to_string(s.buttons) + " " + std::to_string(s.colours) + " " + std::to_string(s.size) + " "
        + std::to_string(static_cast<int>(s.sound)) + "\n" + s.last;
    y2_save(p, "settings", text.data(), text.size());
}
/* Nothing in the file is believed: what doesn't fit stays as in a new app. */
settings load(y2_program *p) {
    settings s;
    char *text = y2_load(p, "settings", nullptr);
    int version = 0, buttons = 0, colours = 0, size = 0, sound = 1, used = 0;
    if (text && sscanf(text, "%d %d %d %d %d%n", &version, &buttons, &colours, &size, &sound, &used) == 5 && version == 1
        && buttons >= 0 && buttons < LAYOUTS && colours >= 0 && colours < COLOURS && size >= 0 && size < SIZES) {
        s.buttons = buttons; s.colours = colours; s.size = size; s.sound = sound != 0;
        if (text[used] == '\n') s.last = text + used + 1;
    }
    free(text);
    return s;
}
/* A game to play, as its place in `games`, or -1 to leave. */
int shelf(y2_program *p, const std::vector<game> &games, settings &s) {
    int count = static_cast<int>(games.size()), start = 0;
    for (int i = 0; i < count; i++)
        if (games[static_cast<size_t>(i)].path == s.last) start = i;
    for (;;) {
        std::vector<y2_item> items;
        for (const game &g : games) items.push_back({g.name.c_str(), nullptr});
        items.push_back({"Buttons", layout_names[s.buttons]});
        items.push_back({"Your Games", games.empty() ? "none found" : nullptr});
        int row = y2_menu(p, "Cartridge", items.data(), static_cast<int>(items.size()), start);
        if (row < count) return row < 0 ? -1 : row;
        start = row;
        int answer;
        if (row == count) {
            s.buttons = (s.buttons + 1) % LAYOUTS;
            answer = y2_message(p, layout_names[s.buttons], layout_help[s.buttons]);
            save(p, s);
        } else {
            answer = y2_message(p, "Your Games", WHERE);
        }
        if (answer == Y2_MUST_END) return -1;
    }
}
}

bool volume_page(y2_program *p) {
    for (int now = y2_volume(p, 0);;) {
        char text[32];
        if (now < 0) snprintf(text, sizeof(text), "No volume here"); else snprintf(text, sizeof(text), "Volume %d", now);
        y2_working(p, text, now);
        y2_event e = y2_wait(p, -1);
        if (e.kind == Y2_END) return false;
        if (e.kind == Y2_RELEASED && (e.button == Y2_BACK || e.button == Y2_SELECT)) return true;
        if (e.kind == Y2_PRESSED && (e.button == Y2_WHEEL_ON || e.button == Y2_VOLUME_UP)) now = y2_volume(p, 2);
        if (e.kind == Y2_PRESSED && (e.button == Y2_WHEEL_BACK || e.button == Y2_VOLUME_DOWN)) now = y2_volume(p, -2);
    }
}

int main() {
    y2_program *p = y2_open();
    if (!p) { perror("y2_open"); return 1; }
    y2_style = {.background = 0x14181C, .text = 0xE8ECEF, .dim = 0x8A959E, .accent = 0x7FB069, .on_accent = 0x10140E};
    settings s = load(p);
    y2_working(p, "Looking for your games …", -1);
    std::vector<game> games = find_games(p);
    if (!games.empty() || y2_message(p, "Your Games", WHERE) != Y2_MUST_END) {
        for (int row; (row = shelf(p, games, s)) >= 0;) {
            s.last = games[static_cast<size_t>(row)].path;
            save(p, s);
            bool stays = play(p, games[static_cast<size_t>(row)], s);
            save(p, s);
            if (!stays) break;
        }
    }
    y2_close(p);
    return 0;
}
