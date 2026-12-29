/* The player's buttons as those of the game. SPDX-License-Identifier: GPL-2.0-only */
#include "app.h"

const char *const layout_names[LAYOUTS] = {"Volume buttons", "Wheel"};
const char *const layout_help[LAYOUTS] = {
    "Volume + and -: up and down\nPrevious, Next: left and right\nSelect: A\nPlay: B\nBack: Start\n"
    "Wheel to the right: the game's Select\nWheel to the left: pause\n\nHold Back to leave. The game is kept as it is.",
    "Wheel: up and down, a step at a time\nPrevious, Next: left and right\nSelect: A\nPlay: B\nBack: Start\n"
    "Volume -: the game's Select\nVolume +: pause\n\nHold Back to leave. The game is kept as it is."};

enum { STRUCK_FRAMES = 3, TAP_FRAMES = 5, TAP_GAP = 3, TAPS_WAITING = 3 };
enum { LEAVING_MS = 700, WHEEL_PAUSE_MS = 400, WHEEL_MEANT = 3 };

void pad::tap(unsigned button) {
    if (taps.size() < TAPS_WAITING) taps.push_back(button);
}
/* A finger on its way to a button brushes the wheel: only a few steps in one direction count, and once. */
bool pad::turned(bool on) {
    int64_t now = y2_ms();
    if (now - wheel_at > WHEEL_PAUSE_MS || (wheel_steps > 0) != on) wheel_steps = 0;
    wheel_at = now;
    wheel_steps += on ? 1 : -1;
    return wheel_steps == (on ? WHEEL_MEANT : -WHEEL_MEANT);
}
bool pad::take(const y2_event &e) {
    if (e.kind != Y2_PRESSED && e.kind != Y2_RELEASED) return false;
    bool down = e.kind == Y2_PRESSED;
    unsigned button = 0;
    switch (e.button) {
    case Y2_PREVIOUS: button = LEFT; break;
    case Y2_NEXT: button = RIGHT; break;
    case Y2_SELECT: button = A; break;
    case Y2_PLAY: button = B; break;
    case Y2_VOLUME_UP:
        if (layout == WHEEL) return down;
        button = UP;
        break;
    case Y2_VOLUME_DOWN: button = layout == WHEEL ? SELECT : DOWN; break;
    case Y2_BACK:      /* held it leaves the app, so it counts when it is let go */
        if (down) back_since = y2_ms();
        else if (back_since && y2_ms() - back_since < LEAVING_MS) tap(START);
        if (!down) back_since = 0;
        return false;
    case Y2_WHEEL_ON:
    case Y2_WHEEL_BACK:
        if (!down) return false;
        if (layout == WHEEL) { tap(e.button == Y2_WHEEL_ON ? DOWN : UP); return false; }
        if (!turned(e.button == Y2_WHEEL_ON)) return false;
        if (e.button == Y2_WHEEL_BACK) return true;
        tap(SELECT);
        return false;
    default: return false;
    }
    held = down ? held | button : held & ~button;
    if (down) { struck |= button; struck_left = STRUCK_FRAMES + 1; }
    return false;
}
void pad::next_frame() {
    if (struck_left > 0 && --struck_left == 0) struck = 0;
    if (tap_left > 0 && --tap_left == TAP_GAP) tapped = 0;
    if (tap_left || taps.empty()) return;
    tapped = taps.front();
    taps.erase(taps.begin());
    tap_left = TAP_FRAMES + TAP_GAP;
}
void pad::let_go() {
    held = tapped = struck = 0;
    tap_left = struck_left = wheel_steps = 0;
    back_since = 0;
    taps.clear();
}
/* A real cross can't be pressed on two opposite sides, and some games go wrong when it seems so. */
unsigned pad::operator()() {
    unsigned now = held | struck | tapped;
    if ((now & (LEFT | RIGHT)) == (LEFT | RIGHT)) now &= ~(LEFT | RIGHT);
    if ((now & (UP | DOWN)) == (UP | DOWN)) now &= ~(UP | DOWN);
    return now;
}
