mod catalog;
use crate::{
    canvas::Canvas,
    text::{self, Face},
    Action, AppModel, Item, Screen, Ui,
};
pub(crate) use catalog::{category_name, category_title, section};
pub use catalog::{ReadState, Series};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    hash::{DefaultHasher, Hash, Hasher},
};
pub fn group(s: Screen) -> Option<&'static str> {
    Some(match s {
        Screen::AbsAll => "all",
        Screen::AbsGenres | Screen::AbsGenre => "genre",
        Screen::AbsResults => "search",
        Screen::AbsContinue => "continue",
        Screen::AbsRecent => "recent",
        Screen::AbsDownloads => "downloads",
        _ => return None,
    })
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub authors: Vec<String>,
    pub narrators: Vec<String>,
    pub series: Vec<Series>,
    pub collections: Vec<String>,
    pub description: String,
    pub published: String,
    pub library: String,
    pub title: String,
    pub author: String,
    pub genres: Vec<String>,
    pub seconds: u64,
    pub epub: bool,
    pub audio: bool,
}
impl Entry {
    pub fn row(&self, key: &str) -> Item {
        Item::new(&self.title, key).with_secondary(&self.author)
    }
}
#[derive(Default, Clone, Copy, Serialize, Deserialize)]
pub struct Pref {
    #[serde(default)]
    pub progress: u8,
    pub grid: bool,
    pub sort: u8,
    pub epub: bool,
}
fn normal_speed() -> u16 {
    100
}
fn enabled() -> bool {
    true
}
#[derive(Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub auto_next: bool,
    #[serde(default)]
    pub reading: BTreeMap<String, ReadState>,
    #[serde(default)]
    pub extra: crate::innio::Options,
    #[serde(default)]
    pub default_sort: u8,
    #[serde(default = "normal_speed")]
    pub speed: u16,
    #[serde(default = "enabled")]
    pub remember: bool,
    #[serde(default)]
    pub speeds: BTreeMap<String, u16>,
    #[serde(default)]
    pub auto_download: bool,
    #[serde(default)]
    pub excluded: BTreeSet<String>,
    pub prefs: BTreeMap<String, Pref>,
    pub marks: BTreeMap<String, usize>,
    pub large: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            extra: Default::default(),
            auto_next: false,
            reading: BTreeMap::new(),
            default_sort: 0,
            speed: 100,
            remember: true,
            speeds: BTreeMap::new(),
            auto_download: false,
            excluded: BTreeSet::new(),
            prefs: BTreeMap::new(),
            marks: BTreeMap::new(),
            large: false,
        }
    }
}
pub const SORTS: [&str; 5] = [
    "Section Order",
    "Title A–Z",
    "Title Z–A",
    "Shortest First",
    "Longest First",
];
impl Settings {
    pub fn speed_for(&self, key: &str) -> f32 {
        let pct = if self.remember {
            self.speeds.get(key).copied().unwrap_or(self.speed)
        } else {
            self.speed
        };
        pct.clamp(50, 200) as f32 / 100.
    }
}
#[derive(Default)]
pub struct Shelf {
    next_cache: std::cell::RefCell<BTreeMap<String, Option<String>>>,
    pub extra: crate::innio::State,
    pub stream: Option<String>,
    pub reset: Option<String>,
    pub remove: Option<String>,
    pub prompt: Option<(String, bool)>,
    pub automatic: bool,
    pub settings: Settings,
    pub changed: bool,
    pub connected: bool,
    pub books: BTreeMap<String, Entry>,
    pub saved: BTreeSet<String>,
    pub request: Option<(String, bool)>,
    pub owner: String,
    pub reader: String,
    pub body: String,
    pub offset: usize,
    history: Vec<usize>,
    cache: std::cell::RefCell<Option<(Screen, String, Vec<Item>)>>,
}
impl Ui {
    pub fn open_reader(m: &mut AppModel) {
        Self::go(m, Screen::AbsReader, "");
    }
}
impl Shelf {
    pub fn pref(&self, s: Screen) -> Pref {
        self.preference(group(s))
    }
    pub fn view(&self, m: &AppModel) -> Pref {
        self.preference(section(m))
    }
    fn preference(&self, section: Option<&str>) -> Pref {
        let Some(g) = section else {
            return Pref::default();
        };
        let mut pref = self.settings.prefs.get(g).copied().unwrap_or_default();
        if pref.sort == 0 && g != "series" {
            pref.sort = self.settings.default_sort.min(4);
        }
        pref
    }
    pub fn options(&self, g: &str) -> Vec<Item> {
        let p = self.settings.prefs.get(g).copied().unwrap_or_default();
        let mut options: Vec<_> = [
            ("Titles", "list", !p.grid),
            ("Cover Art", "grid", p.grid),
            (
                if g == "series" {
                    "Series Order"
                } else {
                    "Use Default"
                },
                "default",
                p.sort == 0,
            ),
            ("Title A–Z", "az", p.sort == 1),
            ("Title Z–A", "za", p.sort == 2),
            ("Shortest First", "short", p.sort == 3),
            ("Longest First", "long", p.sort == 4),
            ("Only Show Ebooks", "epub", p.epub),
            ("Any Progress", "any", p.progress == 0),
            ("Finished", "finished", p.progress == 1),
            ("Unfinished", "unfinished", p.progress == 2),
            ("Unstarted", "unstarted", p.progress == 3),
            ("In Progress", "started", p.progress == 4),
        ]
        .into_iter()
        .map(|(label, key, on)| {
            Item::new(label, format!("view:{key}")).with_secondary(if on { "On" } else { "" })
        })
        .collect();
        if g == "series" {
            options.push(
                Item::new("Auto-download Next Book", "view:next")
                    .with_secondary(if self.settings.auto_next { "On" } else { "Off" }),
            );
        }
        if g == "continue" {
            options.push(
                Item::new("Auto-download Continue Listening", "view:auto").with_secondary(
                    if self.settings.auto_download {
                        "On"
                    } else {
                        "Off"
                    },
                ),
            );
        }
        options
    }
    pub fn invalidate(&self) {
        self.cache.replace(None);
    }
    pub fn change(&mut self, g: &str, k: &str) {
        self.invalidate();
        let p = self.settings.prefs.entry(g.into()).or_default();
        match k {
            "auto" if g == "continue" => self.settings.auto_download = !self.settings.auto_download,
            "list" => p.grid = false,
            "grid" => p.grid = true,
            "default" => p.sort = 0,
            "az" => p.sort = 1,
            "za" => p.sort = 2,
            "short" => p.sort = 3,
            "long" => p.sort = 4,
            "epub" => p.epub = !p.epub,
            "next" if g == "series" => self.settings.auto_next = !self.settings.auto_next,
            "any" => p.progress = 0,
            "finished" => p.progress = 1,
            "unfinished" => p.progress = 2,
            "unstarted" => p.progress = 3,
            "started" => p.progress = 4,
            _ => return,
        }
        self.changed = true;
    }
    pub fn rows(&self, ui: &Ui, m: &AppModel) -> Vec<Item> {
        if !matches!(
            m.screen,
            Screen::AbsGenres | Screen::AbsGenre | Screen::AbsAll | Screen::AbsResults
        ) {
            return self.build(ui, m);
        }
        if let Some((screen, filter, rows)) = self.cache.borrow().as_ref() {
            if m.screen == *screen && &m.navigation.filter == filter {
                return rows.clone();
            }
        }
        let rows = self.build(ui, m);
        self.cache
            .replace(Some((m.screen, m.navigation.filter.clone(), rows.clone())));
        rows
    }
    fn build(&self, ui: &Ui, m: &AppModel) -> Vec<Item> {
        let p = self.view(m);
        let mut rows = match m.screen {
            Screen::AbsContinue => ui.abs_continue.clone(),
            Screen::AbsRecent => ui.abs_recent.clone(),
            Screen::AbsDownloads => {
                let mut r = ui.abs_downloads.clone();
                for k in &self.saved {
                    if !r.iter().any(|i| &i.key == k) {
                        if let Some(b) = self.books.get(k) {
                            r.push(b.row(k));
                        }
                    }
                }
                r
            }
            _ => self.catalog_rows(ui, m, p),
        };
        if matches!(
            m.screen,
            Screen::AbsContinue | Screen::AbsRecent | Screen::AbsDownloads
        ) {
            rows.retain(|r| self.accepts(&r.key, p));
        }
        if matches!(
            m.screen,
            Screen::AbsAll | Screen::AbsGenre | Screen::AbsGenres | Screen::AbsResults
        ) || p.sort != 0
        {
            rows.sort_by_cached_key(|r| r.label.to_lowercase());
            if p.sort == 2 && m.screen != Screen::AbsGenres {
                rows.reverse();
            }
            if p.sort >= 3 && m.screen != Screen::AbsGenres {
                let seconds = |r: &Item| self.books.get(&r.key).map_or(0, |b| b.seconds);
                rows.sort_by_key(|r| {
                    let n = seconds(r);
                    (n == 0, if p.sort == 4 { u64::MAX - n } else { n })
                });
                for r in &mut rows {
                    let n = seconds(r);
                    if n > 0 {
                        r.secondary = format!("{}h {:02}m", n / 3600, n / 60 % 60);
                    }
                }
            }
        }
        if m.screen == Screen::AbsGenre && section(m) == Some("series") {
            self.series_rows(&mut rows, category_name(&m.navigation.filter), p.sort == 0);
        }
        rows
    }
    pub fn covers(&self, ui: &Ui, m: &AppModel) -> Vec<(u64, Item)> {
        if !self.view(m).grid || m.screen == Screen::AbsGenres {
            return vec![];
        }
        self.rows(ui, m)
            .into_iter()
            .skip(m.navigation.focus / 6 * 6)
            .take(6)
            .map(|r| {
                let mut h = DefaultHasher::new();
                (&self.owner, &r.key).hash(&mut h);
                (h.finish() | 1 << 63, r)
            })
            .collect()
    }
    pub fn open(&mut self, key: String, body: String) {
        self.offset = self
            .settings
            .marks
            .get(&key)
            .copied()
            .filter(|o| *o < body.len() && body.is_char_boundary(*o))
            .unwrap_or(0);
        self.body = body;
        self.reader = key;
        self.history.clear();
    }
    fn page(&self, mut c: Option<&mut Canvas>) -> usize {
        let (face, height, count) = if self.settings.large {
            (Face::L23, 30., 10)
        } else {
            (Face::R17, 23., 13)
        };
        let mut offset = self.offset;
        for i in 0..count {
            let mut line = String::new();
            for word in self.body[offset..].split_inclusive(char::is_whitespace) {
                if !line.is_empty()
                    && text::width(face, &line) + text::width(face, word.trim_end()) > 450.
                {
                    break;
                }
                let mut end = false;
                for ch in word.chars() {
                    if text::width(face, &line) + text::advance(face, ch) > 452. && !line.is_empty()
                    {
                        end = true;
                        break;
                    }
                    offset += ch.len_utf8();
                    if ch == '\n' {
                        end = true;
                        break;
                    }
                    line.push(ch);
                }
                if end {
                    break;
                }
            }
            if let Some(canvas) = c.as_mut() {
                canvas.text(14., 27. + height * i as f32, &line, face, 0x17202aff);
            }
            if offset >= self.body.len() {
                break;
            }
        }
        offset
    }
    pub fn turn(&mut self, a: Action) -> bool {
        match a {
            Action::WheelClockwise(_) | Action::NavigateDown => {
                let n = self.page(None);
                if n < self.body.len() {
                    self.history.push(self.offset);
                    self.offset = n;
                }
            }
            Action::WheelCounterClockwise(_) | Action::NavigateUp => {
                if let Some(n) = self.history.pop() {
                    self.offset = n;
                } else {
                    let old = self.offset;
                    self.offset = old.saturating_sub(4096);
                    while !self.body.is_char_boundary(self.offset) {
                        self.offset += 1;
                    }
                    while self.offset < old {
                        let n = self.page(None);
                        if n >= old || n <= self.offset {
                            break;
                        }
                        self.offset = n;
                    }
                }
            }
            Action::Select | Action::ContextMenu => {
                self.settings.large = !self.settings.large;
                self.history.clear();
            }
            _ => return false,
        }
        if !self.reader.is_empty() {
            self.settings.marks.insert(self.reader.clone(), self.offset);
        }
        self.changed = true;
        true
    }
    pub fn draw(&self, ui: &Ui, m: &AppModel) -> Option<Canvas> {
        let mut c = Canvas::new();
        if m.screen == Screen::AbsReader {
            c.rect(0., 0., 480., 360., 0xfffaefff);
            let end = self.page(Some(&mut c));
            c.text(
                14.,
                345.,
                &format!(
                    "{}%     Wheel: page     Center: text size",
                    100 * end / self.body.len().max(1)
                ),
                Face::R15,
                0x405369ff,
            );
            return Some(c);
        }
        let covers = self.covers(ui, m);
        if covers.is_empty() {
            return None;
        }
        c.rect(0., 0., 480., 360., 0xf3f5f8ff);
        for (i, (key, r)) in covers.iter().enumerate() {
            let x = 16. + (i % 3) as f32 * 160.;
            let y = 8. + (i / 3) as f32 * 176.;
            let selected = i == m.navigation.focus % 6;
            if selected {
                c.rect(x - 7., y - 5., 142., 170., 0x2466acff);
            }
            c.rect(x, y, 128., 128., 0x354862ff);
            ui.want_logo(*key, "");
            if ui.thumb_resident(*key) {
                c.draw.push(reborn_graphics::Quad {
                    tex: reborn_graphics::Tex::Thumb(*key),
                    ..reborn_graphics::Quad::rect(x, y, 128., 128., 0xffffffff)
                });
            } else {
                c.text_center(
                    x + 64.,
                    y + 76.,
                    &r.label.chars().take(1).collect::<String>(),
                    Face::S36,
                    0xffffffff,
                );
            }
            let ink = if selected { 0xffffffff } else { 0x152436ff };
            c.text_center(
                x + 64.,
                y + 145.,
                &text::fit(Face::S15, &r.label, 136.),
                Face::S15,
                ink,
            );
            c.text_center(
                x + 64.,
                y + 160.,
                &text::fit(Face::R13, &r.secondary, 136.),
                Face::R13,
                ink,
            );
        }
        Some(c)
    }
}
