//! Cover Flow: the album covers stand in a row, the focused one faces the
//! listener and the others turn toward it. The wheel glides the row; Select
//! flies the centre cover into the album page.
use crate::{
    canvas::{self, Canvas, Icon},
    components::{self, art_key},
    flow::{self, TransitionKind},
    play_options,
    screens::screen_title,
    text::{self, Face},
    theme::{alpha, color, fade, mix, HEIGHT, WIDTH},
    Ui,
};
use reborn_core::{AppModel, Screen, Track};
use reborn_graphics::{Quad, Tex, Warp};

/// Covers drawn on each side of the centre.
const SIDE: usize = 5;
/// The album page's cover box, where the centre cover flies to.
pub const PAGE_COVER: (f32, f32, f32) = (24., 44., 104.);

fn gray(level: f32, a: u8) -> u32 {
    let v = (level.clamp(0., 1.) * 255.).round() as u32;
    v << 24 | v << 16 | v << 8 | u32::from(a)
}

fn box_corners(x: f32, y: f32, s: f32) -> [[f32; 2]; 4] {
    [[x, y], [x + s, y], [x + s, y + s], [x, y + s]]
}

fn lerp_corners(a: [[f32; 2]; 4], b: [[f32; 2]; 4], t: f32) -> [[f32; 2]; 4] {
    let mut out = a;
    for i in 0..4 {
        for k in 0..2 {
            out[i][k] = a[i][k] + (b[i][k] - a[i][k]) * t;
        }
    }
    out
}

fn warp(tex: Tex, src: [u16; 4], corners: [[f32; 2]; 4], colors: [u32; 4]) -> Quad {
    Quad {
        tex,
        src,
        warp: Some(Warp { corners, colors }),
        ..Quad::rect(0., 0., 1., 1., colors[0])
    }
}

/// The icon on a card without a picture: what it is (`components::media_icon`), and Play All's or
/// Shuffle All's own.
fn card_icon(track: Option<&Track>, key: &str) -> Icon {
    match play_options::header_choice(key) {
        Some(play_options::Choice::Play) => Icon::Play,
        Some(_) => Icon::Shuffle,
        None => track.map_or(Icon::Note, components::media_icon),
    }
}

/// `icon` lying on the card `d` places from the middle, or on its way from the album page's cover
/// box (`landing`, 0 to 1).
fn icon_on_card(icon: Icon, d: f32, landing: Option<f32>, color: u32) -> Quad {
    let (share, _) = components::PLACEHOLDER_ICON;
    // Shuffle has no larger sprite: at its own size it stays sharp.
    let side = if icon == Icon::Shuffle {
        f32::from(icon.fit(1.).0[2])
    } else {
        flow::SIZE * share
    };
    let (src, side) = icon.fit(side.round());
    let mut corners = flow::square_corners(d, side);
    if let Some(t) = landing {
        let (x, y, s) = PAGE_COVER;
        let page = icon.fit((s * share).round()).1;
        let inset = (s - page) / 2.;
        corners = lerp_corners(box_corners(x + inset, y + inset, page), corners, t);
    }
    warp(Tex::Mask, src, corners, [color; 4])
}

/// A card without a picture, its corners round as a cover's: nine pieces of the card `d` places
/// from the middle (or landing, as `icon_on_card`), and before them its reflection, whose colour
/// fades from `top` at the card's edge. The place of its middle among the quads.
fn blank_card(c: &mut Canvas, d: f32, landing: Option<f32>, tint: u32, top: u32) -> usize {
    let half = flow::SIZE / 2.;
    let (r, sprites) = canvas::corner_sprites(components::cover_radius(flow::SIZE));
    // The sprites without the texel at their inner sides: turned, it blended with what lies beyond
    // it in the atlas, a dark dot at each joint.
    let r = r - 1.;
    let inner = |i: usize| {
        let [x, y, w, h] = sprites[i];
        [x + (i % 2) as u16, y + (i / 2) as u16, w - 1, h - 1]
    };
    let lines = [-half, r - half, half - r, half];
    let at = |column: usize, row: usize| {
        let (lx, ly) = (lines[column], lines[row]);
        let place = flow::on_cover(d, lx, ly);
        landing.map_or(place, |t| {
            let (x, y, s) = PAGE_COVER;
            let scale = s / flow::SIZE;
            let page = [x + (lx + half) * scale, y + (ly + half) * scale];
            [0, 1].map(|k| page[k] + (place[k] - page[k]) * t)
        })
    };
    let mirrored = |column: usize, row: usize| {
        let ([x, y], edge) = (at(column, row), at(column, 3)[1]);
        [x, 2. * edge - y]
    };
    // How much of `top` is left at each line of the reflection.
    let left = |row: usize| {
        let share = (lines[row] + half) / flow::SIZE;
        alpha(top, (share * (top & 0xff) as f32).round() as u8)
    };
    // The plain pieces together, then the corners: two textures, not nine changes between them.
    let pieces = [(1, 1), (1, 0), (0, 1), (2, 1), (1, 2)].map(|p| (p, Tex::Solid, [0; 4]));
    let corners = [(0, 0), (2, 0), (0, 2), (2, 2)];
    let pieces: Vec<_> = pieces
        .into_iter()
        .chain((0..4).map(|i| (corners[i], Tex::Mask, inner(i))))
        .collect();
    for &((x, y), tex, src) in &pieces {
        let box_ = [(x, y), (x + 1, y), (x + 1, y + 1), (x, y + 1)];
        let colors = [left(y), left(y), left(y + 1), left(y + 1)];
        c.draw
            .push(warp(tex, src, box_.map(|(x, y)| mirrored(x, y)), colors));
    }
    let middle = c.draw.len();
    for &((x, y), tex, src) in &pieces {
        let box_ = [(x, y), (x + 1, y), (x + 1, y + 1), (x, y + 1)];
        c.draw
            .push(warp(tex, src, box_.map(|(x, y)| at(x, y)), [tint; 4]));
    }
    middle
}

pub fn albums(c: &mut Canvas, ui: &Ui, m: &AppModel, tracks: &[Track], interactive: bool) {
    let count = ui.row_count(m, tracks);
    let focus = m.navigation.focus.min(count.saturating_sub(1));
    // Where you are goes up with the screen's name (Y2Reborn #70), so the album below has room.
    let title = match count {
        0 => screen_title(m),
        _ if ui.selecting(m).is_some() => ui.list_title(m),
        _ => format!("{} · {} of {count}", screen_title(m), focus + 1),
    };
    components::status_bar(c, ui, m, &title, true);
    // The glide is stamped by screen and filter only, so a list that shrank (a card pulled,
    // a rescan) can leave it past the new end: keep it inside the list.
    let pos = ui
        .flow_position(m, focus)
        .clamp(0., count.saturating_sub(1) as f32);
    // Back from the album page: the cover lands and the row fades in.
    let landing = ui
        .transition_progress()
        .filter(|(kind, _)| *kind == TransitionKind::Close)
        .map(|(_, t)| t);
    let first = (pos.floor() as usize).saturating_sub(SIDE);
    let last = ((pos.ceil() as usize) + SIDE).min(count.saturating_sub(1));
    let rows = ui.visible_rows(m, tracks, first, last + 1 - first);
    let mut order: Vec<usize> = (0..rows.len()).collect();
    let offset = |i: usize| (first + i) as f32 - pos;
    // Far covers first, the centre last.
    order.sort_by(|a, b| offset(*b).abs().total_cmp(&offset(*a).abs()));
    let mut focus_quad = None;
    for i in order {
        let row = &rows[i];
        let index = first + i;
        let d = offset(i);
        let mut corners = flow::cover_corners(d);
        let mut fade = 1.;
        if let Some(t) = landing {
            if index == focus {
                let (x, y, s) = PAGE_COVER;
                corners = lerp_corners(box_corners(x, y, s), corners, t);
            } else {
                fade = t;
            }
        }
        let level = 1. - 0.16 * d.abs().min(3.);
        let a = (255. * fade).round() as u8;
        let art = row.art.and_then(|a| tracks.get(a).map(|t| (a, t)));
        let key = art.map(|(_, t)| art_key(t));
        let tex = match (art, key) {
            (Some(_), Some(k)) if index == focus && ui.collection_art.get() == Some(k) => {
                Some(Tex::CollectionArt)
            }
            (Some(_), Some(k)) if ui.thumb_resident(k) => Some(Tex::Thumb(k)),
            (Some((at, _)), Some(k)) => {
                ui.want_thumb(k, at);
                None
            }
            _ => None,
        };
        // The skin's pictures for Play All, Shuffle All (Y2Reborn #290) and a missing cover
        // (Y2Reborn #289), turned and dimmed like a cover.
        let skin = match tex {
            Some(_) => None,
            None => ui.skin_header_picture(&row.key).or_else(|| match art {
                Some(_) => ui.skin_no_cover(key),
                None if row.key.starts_with("album:") => ui.skin_no_cover(None),
                None => None,
            }),
        };
        let (tex, src, tint) = match (tex, skin) {
            (Some(tex), _) => (tex, [0; 4], gray(level, a)),
            (None, Some(src)) => (Tex::Skin, src, gray(level, a)),
            // Loading or no cover: the calm placeholder tint, dimmed the same way.
            (None, None) => {
                let base = components::placeholder_color(key.unwrap_or(index as u64 * 977));
                (
                    Tex::Solid,
                    [0; 4],
                    mix(base & !0xff | u32::from(a), color::BG, 1. - level),
                )
            }
        };
        // Reflection first: the cover's own bottom edge sits on it.
        let top = alpha(tint, (0x50 as f32 * fade) as u8);
        let at = if tex == Tex::Solid {
            let landing = landing.filter(|_| index == focus);
            let at = blank_card(c, d, landing, tint, top);
            let shown = components::PLACEHOLDER_ICON.1 * level * fade;
            let color = alpha(color::TEXT, (255. * shown).round() as u8);
            let icon = card_icon(art.map(|(_, t)| t), &row.key);
            c.draw.push(icon_on_card(icon, d, landing, color));
            at
        } else {
            let r = flow::reflection_corners(corners);
            c.draw
                .push(warp(tex, src, r, [tint & !0xff, tint & !0xff, top, top]));
            c.draw.push(warp(tex, src, corners, [tint; 4]));
            c.draw.len() - 1
        };
        if index == focus {
            focus_quad = Some(at);
        }
    }
    // The reflections melt into the background above the titles.
    let floor = flow::CENTRE_Y + flow::SIZE / 2.;
    let clear = color::BG & !0xff;
    c.draw.push(warp(
        Tex::Solid,
        [0; 4],
        [
            [0., floor + 4.],
            [WIDTH, floor + 4.],
            [WIDTH, floor + 52.],
            [0., floor + 52.],
        ],
        [clear, clear, color::BG, color::BG],
    ));
    c.rect(0., floor + 52., WIDTH, HEIGHT - floor - 52., color::BG);
    if interactive {
        if let Some(at) = focus_quad {
            c.mark_focus(at);
        }
    }
    // The album's text rides under its cover while the row glides, fading as it travels
    // (Y2Reborn #71); at rest it stands in the middle.
    let d = focus as f32 - pos;
    let (x, shown) = (flow::centre_x(d), 1. - d.abs().min(1.) * 0.6);
    // A skin may draw the captions in its own fonts (`{flow_title}`…, Y2Reborn #100); they
    // ride and fade the same way (Y2Reborn #112).
    if c.skin_captions {
        c.flow_caption = Some((x - flow::centre_x(0.), shown));
    }
    if let Some([title, artist, detail]) = captions(ui, m, tracks).filter(|_| !c.skin_captions) {
        for (y, line, face, colour) in [
            (270., title, Face::S20, color::TEXT),
            (298., artist, Face::R15, color::MUTED),
            (324., detail, Face::R13, color::DIM),
        ] {
            let line = text::fit(face, &line, 440.);
            c.text_center(x, y + face.mid_offset(), &line, face, fade(colour, shown));
        }
    }
    // Selecting: whether the album in the middle is one of those chosen, on its corner.
    if let Some(on) = ui
        .row_at(m, tracks, focus)
        .and_then(|row| ui.selection_mark(m, &row.key))
    {
        let half = flow::SIZE / 2.;
        components::select_mark(
            c,
            x + half - 18.,
            flow::CENTRE_Y - half + 18.,
            on,
            ui.accent(),
        );
    }
    // Once the row rests, ask for the centre cover at full resolution.
    if let Some((at, t)) = ui
        .row_at(m, tracks, focus)
        .and_then(|r| r.art)
        .and_then(|a| tracks.get(a).map(|t| (a, t)))
    {
        ui.request_cover(art_key(t), at);
    }
    // Scrolling fast through Albums: the letter, as in the lists (#30).
    if m.screen == Screen::Albums {
        crate::views_library::letter_bubble(c, ui, m, tracks, focus);
    }
}

/// What Cover Flow says under its centre cover: the title, an album's artist alone (its year is
/// in the line below, #73) or a book's line, and an album's songs and length (empty for a book,
/// whose progress is its second line). Also a skin's `{flow_title}`, `{flow_artist}` and
/// `{flow_detail}` (Y2Reborn #100).
pub(crate) fn captions(ui: &Ui, m: &AppModel, tracks: &[Track]) -> Option<[String; 3]> {
    let focus = m
        .navigation
        .focus
        .min(ui.row_count(m, tracks).saturating_sub(1));
    let row = ui.row_at(m, tracks, focus)?;
    let album = row.key.starts_with("album:");
    let artist = match row.art.and_then(|i| tracks.get(i)) {
        Some(t) if album => crate::catalog::album_artist(t).to_string(),
        _ => row.secondary.clone(),
    };
    let detail = if album {
        ui.album_detail(m, tracks, &row.key)
    } else {
        String::new()
    };
    Some([row.label, artist, detail])
}
