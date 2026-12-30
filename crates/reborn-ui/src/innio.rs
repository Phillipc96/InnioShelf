//! Classic-wheel controls for the InnioShelf player. Only options are
//! serialized here. The runtime owns the account-scoped sync journal.
use crate::{AppModel, Item, Screen, Ui, WifiStatus};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub location: u8,
    pub home_ssid: String,
    pub home_url: String,
    pub skip_back: u16,
    pub skip_forward: u16,
    pub skip_silence: bool,
    pub voice_boost: bool,
    pub night_sleep: u16,
    pub night_start: u8,
    pub night_end: u8,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            location: 0,
            home_ssid: String::new(),
            home_url: String::new(),
            skip_back: 0,
            skip_forward: 0,
            skip_silence: false,
            voice_boost: false,
            night_sleep: 0,
            night_start: 22,
            night_end: 6,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    Add(String, u64, String),
    Remove(String, u64),
    Jump(String, u64),
    Mark(String, bool),
    Resolve(String, bool),
    Refresh,
}
#[derive(Default)]
pub struct State {
    pub internal_free: String,
    pub card_free: String,
    pub move_requested: bool,
    pub moving: String,
    pub queued: Vec<String>,
    pub active_download: Option<String>,
    pub queue_paused: bool,
    pub transfer_action: Option<(String, String)>,
    pub free_space: String,
    pub sync_status: String,
    pub marks: BTreeMap<String, BTreeMap<u64, String>>,
    pub history: Vec<(String, String, u64)>,
    // Global millisecond positions on the Y2 and the server.
    pub conflicts: BTreeMap<String, (u64, u64)>,
    pub request: Option<Request>,
}
pub(crate) fn home_url(url: &str) -> bool {
    let Some(host) = url.strip_prefix("https://") else {
        return false;
    };
    let (host, port) = host
        .split_once(':')
        .map_or((host, None), |(h, p)| (h, Some(p)));
    !host.is_empty()
        && host.len() <= 253
        && host.split('.').all(|s| {
            !s.is_empty()
                && !s.starts_with('-')
                && !s.ends_with('-')
                && s.len() <= 63
                && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
        && port.is_none_or(|n| {
            n.parse::<u16>().is_ok_and(|p| p > 0) && n.bytes().all(|b| b.is_ascii_digit())
        })
}
fn clock(sec: u64) -> String {
    format!("{}:{:02}:{:02}", sec / 3600, sec / 60 % 60, sec % 60)
}
fn named(ui: &Ui, key: &str) -> String {
    ui.shelf
        .books
        .get(key)
        .map(|b| b.title.clone())
        .or_else(|| {
            ui.abs_downloads
                .iter()
                .find(|b| b.key == key)
                .map(|b| b.label.clone())
        })
        .unwrap_or_else(|| "Audiobook".into())
}
fn item(label: &str, key: &str, value: impl Into<String>) -> Item {
    Item::new(label, format!("v11/{key}")).with_secondary(value)
}
pub(crate) fn destination(n: u8) -> &'static str {
    match n {
        1 => "Internal",
        2 => "microSD only",
        _ => "Prefer microSD",
    }
}
fn toggle(v: bool) -> &'static str {
    if v {
        "On"
    } else {
        "Off"
    }
}
fn skip(value: u16) -> String {
    if value == 0 {
        "Chapters".into()
    } else {
        format!("{value} sec")
    }
}
pub(crate) fn title(filter: &str) -> &'static str {
    match filter.split('/').nth(1).unwrap_or("") {
        "playback" => "Playback Options",
        "back" => "Skip Back",
        "forward" => "Skip Forward",
        "night" => "Night Sleep Timer",
        "duration" => "Timer Length",
        "start" => "Start Hour",
        "end" => "End Hour",
        "home" => "Home Wi-Fi",
        "queue" => "Downloads",
        "location" => "Download Location",
        "move" => "Move all audio to SD?",
        "marks" => "Bookmarks",
        "mark" => "Bookmark",
        "choose" => "Resume From",
        "history" => "Listening History",
        _ => "InnioShelf",
    }
}
pub(crate) fn details(ui: &Ui, key: &str, local: bool, rows: &mut Vec<Item>) {
    let x = &ui.shelf.extra;
    if ui.shelf.books.get(key).is_some_and(|b| !b.audio) && !local {
        return;
    }
    if !local {
        if x.active_download.as_deref() == Some(key) || x.queued.iter().any(|k| k == key) {
            rows.push(item("Download Queue", "queue", &ui.abs_status));
        } else {
            rows.push(item(
                "Download Only",
                &format!("enqueue/{key}"),
                if ui.shelf.connected { "" } else { "On Wi-Fi" },
            ));
        }
    }
    if x.conflicts.contains_key(key) {
        rows.insert(
            0,
            item(
                "Choose Resume Point",
                &format!("choose/{key}"),
                "Y2 or server",
            ),
        );
    }
    let count = x.marks.get(key).map_or(0, |v| v.len());
    if count > 0 || local || ui.abs_continue.iter().any(|r| r.key == key) {
        rows.push(item(
            "Bookmarks",
            &format!("marks/{key}"),
            count.to_string(),
        ));
    }
    let finished = ui.shelf.finished(key);
    rows.push(item(
        if finished {
            "Mark as Unfinished"
        } else {
            "Mark as Finished"
        },
        &format!("finish/{key}"),
        "",
    ));
}

pub(crate) fn rows(ui: &Ui, m: &AppModel) -> Vec<Item> {
    let o = &ui.shelf.settings.extra;
    let x = &ui.shelf.extra;
    let mut parts = m.navigation.filter.split('/').skip(1);
    let mode = parts.next().unwrap_or("");
    let key = parts.next().unwrap_or("");
    match mode {
        "playback" => vec![
            item("Skip Back", "back", skip(o.skip_back)),
            item("Skip Forward", "forward", skip(o.skip_forward)),
            item("Voice Boost", "boost", toggle(o.voice_boost)),
            item("Skip Silence", "silence", toggle(o.skip_silence)),
        ],
        "night" => vec![
            item(
                "Timer Length",
                "duration",
                if o.night_sleep == 0 {
                    "Off".into()
                } else {
                    format!("{} min", o.night_sleep)
                },
            ),
            item("Start Hour", "start", format!("{:02}:00", o.night_start)),
            item("End Hour", "end", format!("{:02}:00", o.night_end)),
        ],
        "back" | "forward" | "duration" | "start" | "end" => {
            let (value, choices) = match mode {
                "duration" => (o.night_sleep, vec![0, 5, 10, 15, 20, 30, 45, 60, 90, 120]),
                "start" => (u16::from(o.night_start), (0..24).collect()),
                "end" => (u16::from(o.night_end), (0..24).collect()),
                _ => (
                    if mode == "back" {
                        o.skip_back
                    } else {
                        o.skip_forward
                    },
                    vec![0, 5, 10, 15, 20, 30, 45, 60, 90, 120],
                ),
            };
            choices
                .into_iter()
                .map(|n| {
                    let label = match mode {
                        "start" | "end" => format!("{n:02}:00"),
                        "duration" if n == 0 => "Off".into(),
                        "duration" => format!("{n} minutes"),
                        _ => skip(n),
                    };
                    item(
                        &label,
                        &format!("set/{mode}/{n}"),
                        if n == value { "Selected" } else { "" },
                    )
                })
                .collect()
        }
        "home" => vec![
            item("Use Current Wi-Fi", "ssid", &o.home_ssid),
            item("Local HTTPS Address", "address", &o.home_url),
            item("Disable Local Access", "remote", ""),
        ],
        "location" => vec![
            item(
                "Prefer microSD",
                "dest/0",
                if o.location == 0 { "On" } else { "" },
            ),
            item(
                "Internal Storage",
                "dest/1",
                if o.location == 1 { "On" } else { "" },
            ),
            item(
                "microSD Only",
                "dest/2",
                if o.location == 2 { "On" } else { "" },
            ),
            item("Internal", "info", &x.internal_free),
            item("microSD", "info", &x.card_free),
        ],
        "move" => vec![
            item("Cancel", "close", ""),
            item("Move Audiobooks", "confirmmove", "To microSD"),
        ],
        "queue" => {
            let mut out = vec![
                Item::new("Downloaded Books", "abs_downloads"),
                item("Download Location", "location", destination(o.location)),
                item("Internal", "info", &x.internal_free),
                item("microSD", "info", &x.card_free),
                item("Move to microSD", "move", &x.moving),
                item(
                    if x.queue_paused {
                        "Resume Queue"
                    } else {
                        "Pause Queue"
                    },
                    "pause",
                    &ui.abs_status,
                ),
            ];
            if let Some(k) = &x.active_download {
                out.push(item(
                    "Cancel Download",
                    &format!("cancel/{k}"),
                    named(ui, k),
                ));
            }
            for k in &x.queued {
                if x.active_download.as_ref() != Some(k) {
                    out.push(item(&named(ui, k), &format!("cancel/{k}"), "Remove"));
                }
            }
            out
        }
        "marks" => {
            let mut out = vec![];
            if m.book_part().is_some_and(|(b, _)| b.key == key) {
                out.push(item("Add Bookmark", "add", ""))
            }
            if let Some(marks) = x.marks.get(key) {
                out.extend(
                    marks
                        .iter()
                        .map(|(t, label)| item(label, &format!("mark/{key}/{t}"), clock(*t))),
                );
            }
            if out.is_empty() {
                out.push(item("No bookmarks", "close", ""))
            }
            out
        }
        "mark" => {
            let time = parts.next().unwrap_or("");
            vec![
                item(
                    "Play from Here",
                    &format!("jump/{key}/{time}"),
                    clock(time.parse().unwrap_or(0)),
                ),
                item("Delete Bookmark", &format!("delete/{key}/{time}"), ""),
            ]
        }
        "choose" => x
            .conflicts
            .get(key)
            .map(|(local, server)| {
                vec![
                    item("This Y2", &format!("local/{key}"), clock(*local / 1000)),
                    item(
                        "Audiobookshelf",
                        &format!("server/{key}"),
                        clock(*server / 1000),
                    ),
                ]
            })
            .unwrap_or_else(|| vec![item("In sync", "close", "")]),
        "history" => {
            let mut out = vec![item("Sync Now", "refresh", &x.sync_status)];
            out.extend(
                x.history
                    .iter()
                    .map(|(k, label, sec)| Item::new(label, k).with_secondary(clock(*sec))),
            );
            out
        }
        _ => vec![],
    }
}
impl Ui {
    pub fn innio_details(m: &mut AppModel, key: &str) {
        Self::go(m, Screen::AbsDetail, key)
    }
    pub fn innio_choose(m: &mut AppModel, key: &str) {
        Self::go(m, Screen::AbsOptions, format!("v11/choose/{key}"))
    }
    pub(crate) fn innio_action(&mut self, m: &mut AppModel, action: &str) {
        let mut parts = action.split('/').skip(1);
        let name = parts.next().unwrap_or("");
        let key = parts.next().unwrap_or("");
        let o = &mut self.shelf.settings.extra;
        let x = &mut self.shelf.extra;
        match name {
            "info" => return,
            "dest" => {
                o.location = match key {
                    "1" => 1,
                    "2" => 2,
                    _ => 0,
                };
                Self::back(m);
            }
            "confirmmove" => {
                x.move_requested = true;
                Self::back(m);
                return;
            }
            "boost" => o.voice_boost = !o.voice_boost,
            "silence" => o.skip_silence = !o.skip_silence,
            "set" => {
                let Some(n) = parts.next().and_then(|v| v.parse::<u16>().ok()) else {
                    return;
                };
                match key {
                    "duration" if n <= 120 => o.night_sleep = n,
                    "start" if n < 24 => o.night_start = n as u8,
                    "end" if n < 24 => o.night_end = n as u8,
                    "back" if n <= 120 => o.skip_back = n,
                    "forward" if n <= 120 => o.skip_forward = n,
                    _ => return,
                }
                Self::back(m);
            }
            "ssid" => match &self.wifi.status {
                WifiStatus::Connected(ssid) | WifiStatus::NoInternet(ssid) => {
                    o.home_ssid = ssid.clone()
                }
                _ => {
                    self.flash("Connect to home Wi-Fi first");
                    return;
                }
            },
            "address" => {
                let url = if o.home_url.is_empty() {
                    "https://"
                } else {
                    &o.home_url
                };
                self.keyboard = Some(crate::keyboard::Keyboard::new(
                    crate::keyboard::Purpose::AbsHome,
                    url,
                ));
                return;
            }
            "remote" => {
                o.home_url.clear();
                o.home_ssid.clear();
            }
            "enqueue" | "pause" | "cancel" => {
                let op = match name {
                    "enqueue" => "add",
                    "pause" if x.queue_paused => "resume",
                    _ => name,
                };
                x.transfer_action = Some((op.into(), key.into()));
                return;
            }
            "refresh" => {
                x.request = Some(Request::Refresh);
                return;
            }
            "add" => {
                if let Some((book, part)) = m
                    .book_part()
                    .filter(|(b, _)| b.key.starts_with("abs_book:"))
                {
                    if let Some((ms, _)) = book.progress(part, m.position_ms) {
                        let label = book
                            .chapter_at(part, m.position_ms)
                            .and_then(|i| book.chapters.get(i))
                            .map(|c| c.title.clone())
                            .filter(|s| !s.is_empty() && s != &book.title)
                            .unwrap_or_else(|| "Bookmark".into());
                        x.request = Some(Request::Add(book.key.clone(), ms / 1000, label));
                    }
                }
                return;
            }
            "jump" | "delete" => {
                if let Some(t) = parts.next().and_then(|v| v.parse::<u64>().ok()) {
                    x.request = Some(if name == "jump" {
                        Request::Jump(key.into(), t)
                    } else {
                        Request::Remove(key.into(), t)
                    });
                    Self::back(m);
                }
                return;
            }
            "local" | "server" => {
                x.request = Some(Request::Resolve(key.into(), name == "server"));
                Self::back(m);
                return;
            }
            "finish" => {
                self.shelf.extra.request =
                    Some(Request::Mark(key.into(), !self.shelf.finished(key)));
                return;
            }
            "close" => {
                Self::back(m);
                return;
            }
            _ => {
                Self::go(m, Screen::AbsOptions, action);
                return;
            }
        }
        self.shelf.changed = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validate_home_server() {
        for ok in ["https://192.168.1.10:8443", "https://library.home"] {
            assert!(home_url(ok));
        }
        for wrong in [
            "http://server",
            "https://me@host",
            "https://host:0",
            "https://host/path",
            "https://:443",
            "https://host?token",
        ] {
            assert!(!home_url(wrong));
        }
    }
    #[test]
    fn previous_install_keeps_defaults() {
        let o: Options = serde_json::from_str("{}").unwrap();
        assert_eq!((o.skip_back, o.skip_forward, o.night_sleep), (0, 0, 0));
        assert_eq!((o.night_start, o.night_end), (22, 6));
        assert!(!o.skip_silence && !o.voice_boost);
    }
}
