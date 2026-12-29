//! Settings' first page: the places as a list, and beside it what stands on the one in focus with
//! how it is set now, so most questions are answered before a page is opened.
use crate::{
    canvas::{Canvas, Icon, Moving},
    components, pages,
    pages::Page,
    text::{self, Face},
    theme::{color, HEIGHT},
    views_store::skin_picture,
    Item, RowKind, Ui,
};
use reborn_core::{AppModel, Track};

const TOP: f32 = 38.;
const ROW: f32 = 45.;
const SHOWN: usize = 7;
/// Where the list ends and the panel stands.
const LIST_END: f32 = 254.;
const PANEL: [f32; 4] = [268., 42., 202., 308.];
const PANEL_ROW: f32 = 26.;

pub(crate) fn root(
    c: &mut Canvas,
    ui: &Ui,
    m: &AppModel,
    tracks: &[Track],
    page: &Page,
    interactive: bool,
) {
    let count = page.rows.len();
    let focus = m.navigation.focus.min(count.saturating_sub(1));
    let first = ui.group_window(m, focus, SHOWN, count);
    let start = c.draw.len();
    for (slot, row) in page.rows.iter().skip(first).take(SHOWN).enumerate() {
        let y = TOP + slot as f32 * ROW;
        place(c, row, y, interactive && first + slot == focus);
    }
    let height = SHOWN as f32 * ROW;
    c.mark_moving(Moving::List {
        start,
        end: c.draw.len(),
        top: TOP,
        bottom: TOP + height,
        row_h: ROW,
        first,
    });
    let rail = [TOP + 4., height - 8.];
    components::scroll_rail_at(c, 259., rail, first, (count, SHOWN), ui.accent());
    if let Some(row) = page.rows.get(focus) {
        let hint = page.status.as_deref().unwrap_or_default();
        panel(c, ui, m, tracks, row, hint);
    }
}

fn place(c: &mut Canvas, row: &Item, y: f32, focused: bool) {
    let mid = y + ROW / 2.;
    if focused {
        components::focus_row(c, 10., y + 1., LIST_END - 10., ROW - 2.);
    }
    let (tint, icon) = match row.key.as_str() {
        "bluetooth" => (0x3E82FFFF, Icon::Bluetooth),
        "wifi" => (0x3CBE78FF, Icon::Wifi),
        "audio" => (0xFF6E5AFF, Icon::Speaker),
        "theme" => (0xB45AF0FF, Icon::Palette),
        "customize:browsing" => (0x5A78F0FF, Icon::Vinyl),
        "library" => (0xFF7A59FF, Icon::Drive),
        "display" => (0xFFBE3CFF, Icon::Sun),
        "customize" => (0x2EB8C8FF, Icon::Sliders),
        _ => (0x828CA0FF, Icon::Info),
    };
    c.rrect(22., mid - 14., 28., 28., 8., tint);
    c.icon(icon, 36., mid, 17., color::TEXT);
    let face = if focused { Face::S17 } else { Face::R17 };
    c.text_mid(64., mid, LIST_END - 68., &row.label, face, color::TEXT);
}

fn panel(c: &mut Canvas, ui: &Ui, m: &AppModel, tracks: &[Track], place: &Item, hint: &str) {
    let [x, y, w, h] = PANEL;
    components::card(c, x, y, w, h);
    let (left, width) = (x + 14., w - 28.);
    c.text_mid(left, y + 22., width, &place.label, Face::S15, color::TEXT);
    let mut at = y + 42.;
    let mut rows = vec![];
    if place.key == "theme" {
        let picture = [left, at, width, width * 0.75];
        skin_picture(c, ui, &m.settings.theme, picture);
        at += width * 0.75 + 8.;
        rows.push(Item::new("In use", "").with_secondary(&place.secondary));
        let own = (ui.themes.len() + 2).to_string();
        rows.push(Item::new("On this player", "").with_secondary(own));
        if !ui.store.skins.is_empty() {
            let more = ui.store.skins.len().to_string();
            rows.push(Item::new("In the store", "").with_secondary(more));
        }
    } else {
        let inside = pages::place(ui, m, tracks, &place.key);
        rows.extend(inside.rows);
        if let (true, Some(words)) = (rows.is_empty(), inside.hero) {
            rows.push(Item::new(words.title, ""));
        }
    }
    let lines = text::wrap(Face::R11, hint, width, 4);
    let hint_top = y + h - 10. - lines.len() as f32 * 15.;
    let room = ((hint_top - 6. - at) / PANEL_ROW).max(0.) as usize;
    for row in rows.iter().take(room) {
        fact(c, row, left, at + PANEL_ROW / 2., width);
        at += PANEL_ROW;
    }
    for (n, line) in lines.iter().enumerate() {
        let mid = hint_top + 7. + n as f32 * 15.;
        c.text_mid(left, mid, width, line, Face::R11, color::DIM);
    }
    debug_assert!(y + h < HEIGHT);
}

/// A row of the place and how it is set.
fn fact(c: &mut Canvas, row: &Item, x: f32, mid: f32, width: f32) {
    let value = match row.kind {
        RowKind::Toggle(true) => "On",
        RowKind::Toggle(false) => "Off",
        _ => row.secondary.as_str(),
    };
    let label = text::width(Face::R13, &row.label).min(width);
    c.text_mid(x, mid, width, &row.label, Face::R13, color::MUTED);
    // Whole or not at all: the page itself has the room for a long one.
    let room = width - label - 8.;
    let faces = [Face::S13, Face::R11];
    if let Some(face) = faces.into_iter().find(|f| text::width(*f, value) <= room) {
        c.text_mid_right(x + width, mid, value, face, color::TEXT);
    }
}
