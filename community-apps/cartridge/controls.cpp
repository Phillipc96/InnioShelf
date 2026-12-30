/* Pages to read: the player with its buttons, and texts. SPDX-License-Identifier: GPL-2.0-only */
#include "app.h"
#include "look.h"

namespace {
enum { BODY_X = 34, BODY_Y = 60, BODY_W = 150, BODY_H = 246, RING_X = BODY_X + BODY_W / 2, RING_Y = 232 };

void page(y2_program *p, const char *title) {
    y2_fill(p, 0, 0, y2_width(p), y2_height(p), NIGHT);
    text(p, 24, 12, title, INK, TITLE);
}
void hint(y2_program *p, const char *words) {
    text_middle(p, y2_width(p) / 2, y2_height(p) - 30, words, FAINT, SMALL);
}
/* What a button does: its sign in a round field, then the words. */
void row(y2_program *p, int y, const char *sign, const char *what, const char *more) {
    int w = text_width(sign, SMALL) + 20;
    slab(p, 226, y, w, 28, 14, 0x272C34);
    text(p, 236, y + 4, sign, ACCENT, SMALL);
    text(p, 234 + w, y + 2, what, INK, BODY);
    if (more) text(p, 242 + w + text_width(what, BODY), y + 6, more, SOFT, SMALL);
}
void device(y2_program *p) {
    slab(p, BODY_X, BODY_Y, BODY_W, BODY_H, 18, 0x343A43);
    slab(p, BODY_X + 2, BODY_Y + 2, BODY_W - 4, BODY_H - 4, 16, 0x1B1F25);
    slab(p, BODY_X + 12, BODY_Y + 12, BODY_W - 24, 86, 6, 0x9BBC0F);
    text_middle(p, RING_X, BODY_Y + 42, "GAME", 0x0F380F, BODY);
    y2_disc(p, RING_X, RING_Y, 62, 0x2A3038);
    y2_disc(p, RING_X, RING_Y, 25, 0x1B1F25);
    y2_disc(p, RING_X, RING_Y, 21, ACCENT);
    text_middle(p, RING_X, RING_Y - 13, "A", ON_ACCENT, BODY);
    for (int i = -4; i <= 4; i++) {      /* four arrows */
        int thick = 5 - (i < 0 ? -i : i);
        y2_fill(p, RING_X + i, RING_Y - 45 + 4 - thick, 1, thick, INK);
        y2_fill(p, RING_X + i, RING_Y + 41, 1, thick, INK);
        y2_fill(p, RING_X - 45 + 4 - thick, RING_Y + i, thick, 1, INK);
        y2_fill(p, RING_X + 41, RING_Y + i, thick, 1, INK);
    }
    const struct { int y; const char *sign; uint32_t colour; } side[] = {{78, "⏻", SOFT}, {122, "+", ACCENT}, {158, "–", ACCENT}};
    for (const auto &button : side) {
        slab(p, BODY_X + BODY_W, button.y, 7, 30, 3, button.colour);
        if (button.sign[0] == '+' || button.y == 158) text(p, BODY_X + BODY_W + 12, button.y + 2, button.sign, SOFT, BODY);
    }
}
then wait_for_answer(y2_program *p) {
    for (keys k;;) {
        switch (k.next(p, -1)) {
        case key::END: return then::END;
        case key::OK: case key::BACK: case key::MENU: return then::GO_ON;
        case key::DRAW: y2_present(p); break;
        default: break;
        }
    }
}
}

then controls_page(y2_program *p, bool first) {
    page(p, "Controls");
    device(p);
    row(p, 66, "Wheel", "D-pad", "press its edges");
    row(p, 104, "Centre", "A", nullptr);
    row(p, 142, "+", "B", nullptr);
    row(p, 180, "–", "Start", "tap");
    row(p, 218, "–", "Select", "hold");
    row(p, 256, "Power", "Menu", "hold 1 second");
    hint(p, first ? "Press the centre button to begin" : "Press the centre button to go back");
    y2_present(p);
    return wait_for_answer(p);
}
then text_page(y2_program *p, const char *title, const char *words) {
    page(p, title);
    text_lines(p, 24, 66, y2_width(p) - 48, words, SOFT, SMALL, false);
    hint(p, "Press the centre button to go back");
    y2_present(p);
    return wait_for_answer(p);
}
