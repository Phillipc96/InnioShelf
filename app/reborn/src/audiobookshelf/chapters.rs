//! Audiobookshelf uses a clock for the whole book. Reborn seeks into a
//! particular file. Keep the chapter starts in that file's coordinates.
use super::{ident, request, resume, Listening, PlaybackState, Track, Value};
use crate::Runtime;
use reborn_core::books::{self, Span};
use std::sync::mpsc;

const LIMIT: usize = 4096;

pub(super) fn parse(media: &Value, tracks: &[Track]) -> Vec<Span> {
    let Some(chapters) = media.get("chapters").and_then(Value::as_array) else {
        return Vec::new();
    };
    if chapters.len() > LIMIT || tracks.is_empty() {
        return Vec::new();
    }
    let total = tracks.iter().map(|t| t.duration_ms).sum::<u64>();
    let mut starts = chapters
        .iter()
        .filter_map(|c| {
            let seconds = c.get("start")?.as_f64()?;
            let ms = (seconds * 1000.).round() as u64;
            let name = c.get("title").and_then(Value::as_str).unwrap_or("").trim();
            (seconds >= 0. && ms < total).then_some((ms, name))
        })
        .collect::<Vec<_>>();
    starts.sort_by_key(|(ms, _)| *ms);
    starts.dedup_by_key(|(ms, _)| *ms);
    // A leading title card belongs to the first chapter. Do not create
    // duplicate entries for chapters that cross file boundaries.
    if let Some(first) = starts.first_mut() {
        first.0 = 0;
    }
    let mut spans = Vec::with_capacity(starts.len());
    for (n, &(start, title)) in starts.iter().enumerate() {
        let (part, start_ms) = resume(tracks, start);
        let end = starts.get(n + 1).map_or(total, |s| s.0);
        spans.push(Span {
            part,
            start_ms,
            end_ms: start_ms + (end - start),
            title: if title.is_empty() {
                format!("Chapter {}", n + 1)
            } else {
                title.chars().take(256).collect()
            },
        });
    }
    spans
}

#[derive(Default)]
pub(super) struct Cache {
    key: Option<String>,
    local_checked: bool,
    server_checked: bool,
    complete: bool,
    pending: Option<Pending>,
}

struct Pending {
    cancel: reborn_media::Cancel,
    rx: mpsc::Receiver<Vec<Span>>,
}
impl Drop for Pending {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

fn embedded(tracks: &[Track], root: &std::path::Path, cancel: &reborn_media::Cancel) -> Vec<Span> {
    let mut marks = Vec::with_capacity(tracks.len());
    let mut count = 0;
    for track in tracks {
        if cancel.is_cancelled() {
            return Vec::new();
        }
        let Ok(pin) = reborn_platform::storage::pin_track(track, root) else {
            return Vec::new();
        };
        let file = crate::books::read_with_cancel(pin.path(), cancel.clone());
        count += file.len().max(1);
        if count > LIMIT {
            return Vec::new();
        }
        marks.push(file);
    }
    if !marks.iter().any(|m| !m.is_empty()) {
        return Vec::new();
    }
    books::spans(&tracks.iter().collect::<Vec<_>>(), &marks)
}

fn valid(l: &Listening, spans: &[Span]) -> bool {
    !spans.is_empty()
        && spans.len() <= LIMIT
        && spans.iter().all(|span| {
            l.part_ms
                .get(span.part)
                .is_some_and(|len| span.start_ms < *len)
        })
        && spans
            .windows(2)
            .all(|pair| (pair[0].part, pair[0].start_ms) < (pair[1].part, pair[1].start_ms))
}

impl Runtime {
    pub(crate) fn install_abs_chapters(&mut self, l: &mut Listening, marks: Vec<Span>) {
        let complete = valid(l, &marks);
        if complete && !self.model.library.shelf.whole.contains(&l.key) {
            l.chapters = marks;
        }
        self.abs.chapters = Cache {
            key: Some(l.key.clone()),
            complete,
            ..Cache::default()
        };
    }

    // Existing downloads have no ABS marks. Recover them after the first
    // audio, with no server or file probe on the Play path. A restored
    // session may also enter through Home → Play without opening InnioShelf.
    pub(crate) fn refresh_abs_chapters(&mut self) {
        let Some((listening, _)) = self.model.book_part() else {
            self.abs.chapters = Cache::default();
            return;
        };
        let Some(id) = listening
            .key
            .strip_prefix("abs_book:")
            .filter(|id| ident(id))
        else {
            self.abs.chapters = Cache::default();
            return;
        };
        if self.model.library.shelf.whole.contains(&listening.key) {
            self.abs.chapters = Cache::default();
            return;
        }
        let cache = &mut self.abs.chapters;
        if cache.key.as_deref() != Some(&listening.key) {
            *cache = Cache {
                key: Some(listening.key.clone()),
                ..Cache::default()
            };
            if let Some(saved) = self.abs.index.books.iter().find(|b| b.id == id) {
                if valid(listening, &saved.chapters) {
                    cache.complete = true;
                    let marks = saved.chapters.clone();
                    self.replace_abs_chapters(marks);
                    return;
                }
            }
        }
        if cache.complete {
            return;
        }
        if let Some(pending) = &cache.pending {
            let marks = match pending.rx.try_recv() {
                Ok(marks) => marks,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => Vec::new(),
            };
            cache.pending = None;
            if valid(listening, &marks) {
                cache.complete = true;
                if let Some(saved) = self.abs.index.books.iter_mut().find(|b| b.id == id) {
                    if saved
                        .tracks
                        .iter()
                        .map(|t| &t.path)
                        .eq(listening.parts.iter())
                    {
                        saved.chapters = marks.clone();
                        self.abs
                            .index
                            .save(&self.root.join("state/audiobookshelf.json"), &mut self.ui);
                    }
                }
                self.replace_abs_chapters(marks);
                return;
            }
        }
        if !self.abs.ready
            || self.pending_reconfiguration.is_some()
            || (self.model.playback != PlaybackState::Playing
                && self.model.screen != reborn_core::Screen::Book)
        {
            return;
        }
        let access = if !cache.server_checked && self.abs.online {
            self.abs.browser.access.clone()
        } else {
            None
        };
        let local = !cache.local_checked
            && self
                .model
                .current()
                .is_some_and(|t| t.source_id == "internal" || t.source_id.starts_with("uuid:"));
        if access.is_none() && !local {
            return;
        }
        cache.server_checked |= access.is_some();
        cache.local_checked |= local;
        let id = id.to_owned();
        let tracks: Vec<_> = listening
            .parts
            .iter()
            .filter_map(|p| self.model.queue.iter().find(|t| &t.path == p).cloned())
            .collect();
        if tracks.len() != listening.parts.len() {
            return;
        }
        let root = self.model.settings.music_directory.clone();
        let (tx, rx) = mpsc::channel();
        let Ok(cancel) = reborn_media::Cancel::new() else {
            return;
        };
        let pending = Pending {
            cancel: cancel.clone(),
            rx,
        };
        if std::thread::Builder::new()
            .name("abs-chapters".into())
            .spawn(move || {
                reborn_platform::lower_thread_priority();
                if let Some((url, auth)) = access {
                    if let Ok(item) =
                        request(&url, &format!("/api/items/{id}?expanded=1"), &auth, None)
                    {
                        if let Some(media) = item.get("media") {
                            let marks = parse(media, &tracks);
                            if !marks.is_empty() {
                                let _ = tx.send(marks);
                                return;
                            }
                        }
                    }
                }
                if local && !cancel.is_cancelled() {
                    let _ = tx.send(embedded(&tracks, &root, &cancel));
                }
            })
            .is_ok()
        {
            cache.pending = Some(pending);
        }
    }

    fn replace_abs_chapters(&mut self, marks: Vec<Span>) {
        let old = self.model.sleep_item();
        if let Some(l) = &mut self.model.book {
            l.chapters = marks;
        }
        // Discovering chapter marks is not a chapter transition.
        self.sleep_timer_follows_listener(old, true);
        self.dirty.mark_render();
    }

    pub(crate) fn jump_abs(&mut self, key: &str, ms: u64) -> Result<(), String> {
        let (book, _) = self
            .model
            .book_part()
            .filter(|(b, _)| b.key == key)
            .ok_or("Open this book first")?;
        let (part, position) = book.at_time(ms).ok_or("Book duration unavailable")?;
        let old = self.model.sleep_item();
        let result = self.with_model_action(|rt| rt.open_book_part(part, position));
        if result.is_ok() {
            self.sleep_timer_follows_listener(old, true);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn abs_marks_use_whole_book_time_even_across_files() {
        let tracks = vec![
            Track {
                duration_ms: 30000,
                ..Track::default()
            };
            2
        ];
        let media = json!({"chapters": [
            {"start": 34.5, "title":"Two"},
            {"start": 0, "title":"One"},
            {"start": 34.5, "title":"duplicate"},
            {"start": -1}, {"start":70}, {"start":null}
        ]});
        let spans = parse(&media, &tracks);
        assert_eq!(spans.len(), 2);
        assert_eq!(spans[1].title, "Two");
        assert_eq!((spans[1].part, spans[1].start_ms), (1, 4500));
        let l = Listening {
            key: "abs_book:example".into(),
            chapters: spans,
            part_ms: vec![30000; 2],
            ..Default::default()
        };
        assert_eq!(l.chapter_at(1, 2200), Some(0));
        assert_eq!(l.chapter_at(1, 4500), Some(1));
        assert_eq!(l.chapter_span(0), Some((0, 34500)));
        assert_eq!(l.next(0, 12000), Some((1, 4500)));
        assert_eq!(l.previous(1, 2200), Some((0, 0)));
        assert_eq!(l.at_time(34500), Some((1, 4500)));
    }
}
