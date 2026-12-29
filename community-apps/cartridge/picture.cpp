/* The game's screen on the player's. SPDX-License-Identifier: GPL-2.0-only */
#include "app.h"
#include "gambatte/gbcpalettes.h"
#include <cstring>
#pragma GCC optimize ("O3")

const char *const size_names[SIZES] = {"Large", "Exact", "Wide"};
const char *const colour_names[COLOURS] = {"As on a Color", "Green", "Grey"};

namespace {
uint32_t between(uint32_t a, uint32_t b) { return (a & b) + (((a ^ b) & 0xFEFEFE) >> 1); }
/* The emulator gives 5 bits a colour. */
uint32_t full(uint32_t c) { return (c << 3 & 0xF8F8F8) | (c >> 2 & 0x070707); }

/* One row, 2, 2.5 or 3 times as wide. */
void widen(const gambatte::video_pixel_t *from, uint32_t *to, int size) {
    for (int x = 0; x < ACROSS; x += 2) {
        uint32_t a = full(from[x]), b = full(from[x + 1]);
        *to++ = a; *to++ = a;
        if (size == WIDE) *to++ = a;
        if (size == LARGE) *to++ = between(a, b);
        *to++ = b; *to++ = b;
        if (size == WIDE) *to++ = b;
    }
}
}

void picture_show(y2_program *p, const gambatte::video_pixel_t *pixels, int size) {
    static const int widths[SIZES] = {ACROSS * 5 / 2, ACROSS * 2, ACROSS * 3};
    int width = widths[size], height = size == EXACT ? DOWN * 2 : DOWN * 5 / 2, row = y2_width(p);
    if (width > row || height > y2_height(p)) return;
    uint32_t *to = y2_pixels(p) + static_cast<ptrdiff_t>((y2_height(p) - height) / 2) * row + (row - width) / 2;
    size_t bytes = static_cast<size_t>(width) * sizeof(*to);
    for (int y = 0; y < DOWN; y += 2, pixels += 2 * ACROSS) {
        int second = size == EXACT ? 2 : 3;
        widen(pixels, to, size);
        memcpy(to + row, to, bytes);
        widen(pixels + ACROSS, to + second * row, size);
        memcpy(to + (second + 1) * row, to + second * row, bytes);
        if (size != EXACT)
            for (int x = 0; x < width; x++) to[2 * row + x] = between(to[x], to[3 * row + x]);
        to += (second + 2) * row;
    }
}

/* Games made for the Color bring their own. For the others a Game Boy Color knows some by name. */
void picture_colours(gambatte::GB &gb, const std::vector<uint8_t> &file, int colours) {
    static const unsigned shades[COLOURS][4] = {{}, {0xE0F0C8, 0x88B868, 0x386850, 0x102018}, {0xF8F8F8, 0xA8A8A8, 0x585858, 0x000000}};
    char title[17] = {};
    if (file.size() > 0x143) memcpy(title, &file[0x134], 16);
    for (size_t end = strlen(title); end && title[end - 1] == ' ';) title[--end] = 0;
    const unsigned short *known = p31C;
    for (const auto &entry : gbcTitlePalettes)
        if (!strcmp(entry.title, title)) known = entry.p;
    for (unsigned part = 0; part < 3; part++)
        for (unsigned shade = 0; shade < 4; shade++)
            gb.setDmgPaletteColor(part, shade, colours == AS_COLOR ? gb.gbcToRgb32(known[part * 4 + shade])
                                                                 : shades[colours][shade] >> 3 & 0x1F1F1F);
}
