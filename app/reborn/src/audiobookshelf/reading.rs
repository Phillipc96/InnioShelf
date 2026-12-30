//! Persistent, account-specific reading state. A local playback session uses
//! one stable id throughout its life. ABS can update it after a lost reply.
use super::*;
use crate::Runtime;
use reborn_ui::innio::Request;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    hash::{BuildHasher, DefaultHasher, Hash, Hasher, RandomState},
    path::PathBuf,
};

type Marks = BTreeMap<String, BTreeMap<u64, String>>;
type Point = (u64, u64, u64); // absolute position, duration, local timestamp in milliseconds
fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}
fn uuid() -> String {
    let bits = || RandomState::new().hash_one(now());
    let (a, b) = (bits(), bits());
    format!(
        "{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}",
        a >> 32,
        (a >> 16) & 65535,
        a & 4095,
        0x8000 | ((b >> 48) & 0x3fff),
        b & 0xffffffffffff
    )
}
fn key(id: &str) -> String {
    format!("abs_book:{id}")
}
fn id_of(k: &str) -> Option<&str> {
    k.strip_prefix("abs_book:").filter(|id| ident(id))
}
fn millis(p: &Value) -> u64 {
    (p.get("currentTime")
        .and_then(Value::as_f64)
        .unwrap_or_default()
        * 1000.)
        .round() as u64
}
fn remote(p: &Value) -> Option<(&str, u64, bool)> {
    let id = p.get("libraryItemId")?.as_str().filter(|id| ident(id))?;
    if p.get("episodeId").is_some_and(|v| !v.is_null()) {
        return None;
    }
    Some((
        id,
        millis(p),
        p.get("isFinished")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    ))
}
fn bookmarks(raw: &Value) -> Marks {
    let mut result = Marks::new();
    for b in raw.as_array().into_iter().flatten() {
        let Some(id) = b
            .get("libraryItemId")
            .and_then(Value::as_str)
            .filter(|id| ident(id))
        else {
            continue;
        };
        let Some(t) = b.get("time").and_then(Value::as_u64) else {
            continue;
        };
        let title = b
            .get("title")
            .and_then(Value::as_str)
            .filter(|t| !t.trim().is_empty())
            .unwrap_or("Bookmark");
        result
            .entry(key(id))
            .or_default()
            .insert(t, title.chars().take(120).collect());
    }
    result
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
struct Edit {
    id: String,
    seconds: u64,
    label: Option<String>,
}
impl Edit {
    fn apply(&self, marks: &mut Marks) {
        let entry = marks.entry(key(&self.id)).or_default();
        if let Some(label) = &self.label {
            entry.insert(self.seconds, label.clone());
        } else {
            entry.remove(&self.seconds);
        }
    }
}
#[derive(Clone, Default, Serialize, Deserialize)]
struct Session {
    uuid: String,
    id: String,
    title: String,
    author: String,
    start: u64,
    at: u64,
    duration: u64,
    listened: u64,
    started: u64,
    updated: u64,
    dirty: bool,
    #[serde(default)]
    checkpoint: u64,
    stream: bool,
}
impl Session {
    fn record(&self) -> Value {
        json!({"id":self.uuid,"libraryItemId":self.id,"mediaType":"book","displayTitle":self.title,
        "displayAuthor":self.author,"duration":self.duration as f64/1000.,
        "mediaPlayer":"InnioShelf",
        "playMethod":if self.stream{1}else{3},"startTime":self.start as f64/1000.,
        "currentTime":self.at as f64/1000., "timeListening":self.listened/1000,
        "startedAt":self.started,"updatedAt":self.updated,"mediaMetadata":{},"chapters":[]})
    }
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Data {
    owner: String,
    device: String,
    marks: Marks,
    edits: Vec<Edit>,
    sessions: Vec<Session>,
    flags: BTreeMap<String, bool>,
    last_server: BTreeMap<String, (u64, bool)>,
    choices: BTreeMap<String, (u64, u64)>,
    force: BTreeMap<String, u64>,
}
#[derive(Default)]
pub(super) struct Journal {
    data: Data,
    path: PathBuf,
    playing: Option<(String, Instant, u64)>,
    saved_at: u64,
    loaded: bool,
}
fn range_duration(index: &Index, ui: &Ui, id: &str) -> u64 {
    index
        .books
        .iter()
        .find(|b| b.id == id)
        .map(|b| b.tracks.iter().map(|t| t.duration_ms).sum())
        .unwrap_or_else(|| {
            ui.shelf
                .books
                .get(&key(id))
                .map_or(0, |b| b.seconds.saturating_mul(1000))
        })
}
impl Journal {
    pub(super) fn restore(&mut self, file: &Path, index: &Index, ui: &mut Ui) {
        if self.loaded && self.data.owner == index.account {
            return;
        }
        let mut hash = DefaultHasher::new();
        index.account.hash(&mut hash);
        let path = file.with_extension(format!("reading-{:016x}", hash.finish()));
        let mut data = fs::read(&path)
            .ok()
            .and_then(|v| serde_json::from_slice::<Data>(&v).ok())
            .filter(|d| d.owner == index.account)
            .unwrap_or_default();
        if data.device.is_empty() {
            data.device = uuid();
        }
        data.owner = index.account.clone();
        *self = Self {
            data,
            path,
            loaded: true,
            ..Default::default()
        };
        self.publish(ui);
        self.progress(index, ui);
    }
    fn progress(&self, index: &Index, ui: &mut Ui) {
        ui.shelf.replace_progress(
            self.data
                .last_server
                .iter()
                .map(|(id, (p, f))| (key(id), *p, *f)),
        );
        for b in &index.books {
            if b.dirty || !self.data.last_server.contains_key(&b.id) {
                ui.shelf.set_progress(&key(&b.id), b.position, false);
            }
        }
        for (id, (p, _, _)) in &index.pending_progress {
            ui.shelf.set_progress(&key(id), *p, false);
        }
        for (id, f) in &self.data.flags {
            ui.shelf.set_progress(&key(id), 0, *f);
        }
    }
    fn publish(&self, ui: &mut Ui) {
        ui.shelf.extra.marks = self.data.marks.clone();
        ui.shelf.extra.conflicts = self.data.choices.clone();
        self.show_history(ui);
    }
    fn show_history(&self, ui: &mut Ui) {
        ui.shelf.extra.history = self
            .data
            .sessions
            .iter()
            .rev()
            .filter(|s| s.listened >= 1000)
            .take(100)
            .map(|s| (key(&s.id), s.title.clone(), s.listened / 1000))
            .collect();
    }
    fn save(&self, ui: &mut Ui) {
        if self.data.owner.is_empty() {
            return;
        }
        let ok = serde_json::to_vec(&self.data)
            .ok()
            .is_some_and(|v| reborn_core::atomic_write(&self.path, &v).is_ok());
        if !ok {
            ui.flash("Could not save listening data");
        }
    }
    pub(super) fn protected(&self, id: &str) -> bool {
        self.data.choices.contains_key(&key(id)) || self.data.flags.contains_key(id)
    }
    pub(super) fn import(&mut self, raw: &Value, marks: &Value, index: &Index, ui: &mut Ui) {
        if marks.is_array() {
            self.data.marks = bookmarks(marks);
            for edit in &self.data.edits {
                edit.apply(&mut self.data.marks);
            }
        }
        if let Some(records) = raw.as_array() {
            let mut next = BTreeMap::new();
            for (id, ms, done) in records.iter().filter_map(remote) {
                let server = if done { 0 } else { ms };
                let local = index
                    .books
                    .iter()
                    .find(|b| b.id == id)
                    .map(|b| b.position)
                    .or_else(|| index.pending_progress.get(id).map(|q| q.0));
                let changed = self
                    .data
                    .last_server
                    .get(id)
                    .is_none_or(|p| p.0.abs_diff(ms) > 15000 || p.1 != done);
                if let Some(local) = local {
                    if local.abs_diff(server) <= 15000 {
                        self.data.choices.remove(&key(id));
                    } else if local > 0
                        && (changed || self.protected(id))
                        && !self.data.flags.contains_key(id)
                        && !self.data.force.contains_key(id)
                    {
                        self.data.choices.insert(key(id), (local, server));
                    }
                }
                next.insert(id.to_string(), (ms, done));
            }
            self.data.last_server = next;
        }
        self.progress(index, ui);
        self.publish(ui);
        ui.shelf.extra.sync_status = if self.data.choices.is_empty() {
            "Updated"
        } else {
            "Choose position"
        }
        .into();
        self.save(ui);
    }
    fn edit(&mut self, ui: &mut Ui, k: &str, t: u64, label: Option<String>) {
        let Some(id) = id_of(k) else { return };
        let e = Edit {
            id: id.into(),
            seconds: t,
            label,
        };
        e.apply(&mut self.data.marks);
        self.data
            .edits
            .retain(|item| item.id != id || item.seconds != t);
        self.data.edits.push(e);
        self.publish(ui);
        self.save(ui);
        ui.shelf.extra.sync_status = "Pending".into();
    }
    pub(super) fn reset(&mut self, k: &str, ui: &mut Ui) {
        if let Some(id) = id_of(k) {
            self.data.choices.remove(k);
            self.data.flags.remove(id);
            self.data.force.remove(id);
            self.data.last_server.remove(id);
            // An older session must never recreate deleted progress.
            for s in self.data.sessions.iter_mut().filter(|s| s.id == id) {
                s.dirty = false;
            }
            self.playing = None;
            ui.shelf.set_progress(k, 0, false);
            self.publish(ui);
            self.save(ui);
        }
    }
    pub(super) fn advanced(&mut self, k: &str, ms: u64, ui: &mut Ui) {
        if let Some(id) = id_of(k) {
            if let Some(point) = self.data.choices.get_mut(k) {
                point.0 = ms;
                ui.shelf.extra.conflicts.insert(k.into(), *point);
            }
            if self.data.flags.remove(id).is_some() || self.data.choices.contains_key(k) {
                self.save(ui);
            }
        }
    }
    // Only a moving, playing transport counts. Seeking cannot add skipped
    // minutes and listening at 2x still counts elapsed listening time.
    fn sample(&mut self, model: &AppModel, linked: Option<&str>, ui: &mut Ui) {
        let live = model.book_part().filter(|(b, _)| {
            model.playback == PlaybackState::Playing
                && linked == Some(b.key.as_str())
                && id_of(&b.key).is_some()
        });
        let Some((b, part)) = live else {
            self.flush(ui);
            return;
        };
        let id = b.key.trim_start_matches("abs_book:");
        let Some((ms, total)) = b.progress(part, model.position_ms) else {
            return;
        };
        if self.playing.as_ref().is_none_or(|(k, _, _)| k != id) {
            self.flush(ui);
            let time = now();
            self.data.sessions.retain(|s| s.listened >= 1000);
            if self.data.sessions.len() >= 128 {
                if let Some(i) = self.data.sessions.iter().position(|s| !s.dirty) {
                    self.data.sessions.remove(i);
                }
            }
            self.data.sessions.push(Session {
                uuid: uuid(),
                id: id.into(),
                title: b.title.clone(),
                author: b.author.clone(),
                start: ms,
                at: ms,
                duration: total,
                started: time,
                updated: time,
                stream: model
                    .current()
                    .is_some_and(|t| t.source_id == stream::SOURCE),
                ..Default::default()
            });
            self.playing = Some((id.to_owned(), Instant::now(), ms));
            self.saved_at = 0;
            return;
        }
        let Some((_, clock, at)) = self.playing.as_mut() else {
            return;
        };
        if *at == ms {
            return;
        }
        let elapsed = clock.elapsed().as_millis() as u64;
        *clock = Instant::now();
        *at = ms;
        if let Some(s) = self.data.sessions.last_mut() {
            s.listened += elapsed.min(5000);
            s.at = ms;
            s.updated = now();
            if s.listened >= self.saved_at + 30000 {
                s.dirty = true;
                s.checkpoint = s.checkpoint.wrapping_add(1);
                self.saved_at = s.listened;
                self.show_history(ui);
                self.save(ui);
            }
        }
    }
    fn flush(&mut self, ui: &mut Ui) {
        if self.playing.take().is_none() {
            return;
        }
        if let Some(s) = self.data.sessions.last_mut().filter(|s| s.listened >= 1000) {
            s.dirty = true;
            s.checkpoint = s.checkpoint.wrapping_add(1);
            self.show_history(ui);
            self.save(ui);
        }
    }
}

#[derive(Clone)]
enum Work {
    Position(String, Point, bool, Option<(u64, bool)>),
    Mark(String, bool, u64),
    Bookmark(Edit),
    History(String, Vec<Session>),
}
pub(super) struct Reply {
    work: Work,
    conflict: Option<u64>,
}
fn conflict(local: Point, force: bool, known: Option<(u64, bool)>, p: &Value) -> Option<u64> {
    let (_, ms, done) = remote(p)?;
    let (at, _, stamp) = local;
    let server = if done { 0 } else { ms };
    if force || at.abs_diff(server) <= 15000 || stamp == 0 {
        return None;
    }
    let newer = p
        .get("lastUpdate")
        .and_then(Value::as_u64)
        .is_some_and(|t| t > stamp);
    let moved = known.is_some_and(|(old, finished)| finished != done || old.abs_diff(ms) > 15000);
    (moved || (newer && known.is_none())).then_some(server)
}
fn send(file: &Path, work: Work) -> Result<Reply> {
    let (url, token, payload) = session(file, None)?;
    let auth = format!("Authorization: Bearer {token}");
    let user = payload.get("user").ok_or("Missing user")?;
    let send = |path: &str, body| request(&url, path, &auth, body);
    let mut choice = None;
    match &work {
        Work::Position(id, point, force, known) => {
            let (ms, total, _) = *point;
            choice = user
                .get("mediaProgress")
                .and_then(Value::as_array)
                .and_then(|a| {
                    a.iter().find(|p| {
                        p.get("libraryItemId").and_then(Value::as_str) == Some(id.as_str())
                    })
                })
                .and_then(|p| conflict(*point, *force, *known, p));
            if choice.is_none() {
                if total == 0 {
                    return Err("Unknown duration");
                }
                send(
                    &format!("/api/me/progress/{id}"),
                    Some(json!({"currentTime":ms as f64/1000.,
                    "duration":total as f64/1000.,"progress":ms.min(total) as f64/total as f64})),
                )?;
            }
        }
        Work::Mark(id, done, total) => {
            let mut body = json!({"isFinished":done});
            if *total > 0 && *done {
                body = json!({"isFinished":true,"duration":*total as f64/1000.,
                    "currentTime":*total as f64/1000.,"progress":1.});
            } else if !*done {
                body = json!({"isFinished":false,"progress":0.,"currentTime":0.});
            }
            send(&format!("/api/me/progress/{id}"), Some(body))?;
        }
        Work::Bookmark(edit) => {
            let path = format!("/api/me/item/{}/bookmark", edit.id);
            let raw = user.get("bookmarks");
            let exists = raw.is_some_and(|v| {
                bookmarks(v)
                    .get(&key(&edit.id))
                    .is_some_and(|m| m.contains_key(&edit.seconds))
            });
            match &edit.label {
                Some(title) if !exists => {
                    send(&path, Some(json!({"time":edit.seconds,"title":title})))?;
                }
                None if exists || !raw.is_some_and(Value::is_array) => {
                    send(&format!("{path}/{}", edit.seconds), None)?;
                }
                _ => {}
            }
        }
        Work::History(device, sessions) => {
            let entries = sessions.iter().map(Session::record).collect::<Vec<_>>();
            let body = json!({"deviceInfo":{"deviceId":device,"clientName":"InnioShelf",
                "clientVersion":"11",
                "deviceName":"Innioasis Y2","model":"Y2","osName":"Linux",
                "manufacturer":"Innioasis"},"sessions":entries});
            let response = send("/api/session/local-all", Some(body))?;
            let results = response
                .get("results")
                .and_then(Value::as_array)
                .ok_or("History sync pending")?;
            if !sessions.iter().all(|s| {
                results.iter().any(|r| {
                    r.get("id").and_then(Value::as_str) == Some(&s.uuid)
                        && r.get("success").and_then(Value::as_bool) == Some(true)
                })
            }) {
                return Err("History sync pending");
            }
        }
    }
    Ok(Reply {
        work,
        conflict: choice,
    })
}
impl Journal {
    fn pending(&self, index: &Index, ui: &Ui) -> Option<Work> {
        let data = &self.data;
        if let Some((id, finished)) = data.flags.iter().find(|(id, _)| ident(id)) {
            return Some(Work::Mark(
                id.clone(),
                *finished,
                range_duration(index, ui, id),
            ));
        }
        let remaining = index.pending_progress.iter().map(|(id, p)| (id, *p)).chain(
            index.books.iter().filter(|b| b.dirty).map(|b| {
                (
                    &b.id,
                    (
                        b.position,
                        b.tracks.iter().map(|t| t.duration_ms).sum(),
                        b.stamp,
                    ),
                )
            }),
        );
        for (id, p) in remaining {
            if ident(id) && !self.protected(id) && p.1 > 0 {
                return Some(Work::Position(
                    id.clone(),
                    p,
                    data.force.contains_key(id),
                    data.last_server.get(id).copied(),
                ));
            }
        }
        if let Some(edit) = data.edits.iter().find(|e| ident(&e.id)) {
            return Some(Work::Bookmark(edit.clone()));
        }
        let sessions: Vec<_> = data
            .sessions
            .iter()
            .filter(|s| s.dirty && s.listened >= 1000 && ident(&s.id) && !self.protected(&s.id))
            .take(12)
            .cloned()
            .collect();
        (!sessions.is_empty()).then(|| Work::History(data.device.clone(), sessions))
    }
}
impl Runtime {
    pub(super) fn begin_reading_sync(&mut self, file: &Path) {
        if self.abs.sync.is_some() || self.abs.index.account.is_empty() {
            return;
        }
        let Some(work) = self.abs.reading.pending(&self.abs.index, &self.ui) else {
            return;
        };
        let (tx, rx) = mpsc::channel();
        let file = file.to_owned();
        self.abs.sync = Some(rx);
        self.ui.shelf.extra.sync_status = "Syncing…".into();
        std::thread::spawn(move || {
            let _ = tx.send(send(&file, work));
        });
    }
    pub(super) fn poll_reading_sync(&mut self, file: &Path) -> bool {
        let Some(rx) = &self.abs.sync else {
            return false;
        };
        let reply = match rx.try_recv() {
            Ok(r) => r,
            Err(mpsc::TryRecvError::Empty) => return true,
            Err(_) => Err("Sync interrupted"),
        };
        self.abs.sync = None;
        self.dirty.mark_render();
        let Ok(reply) = reply else {
            self.abs.retry = Some(Instant::now());
            self.ui.shelf.extra.sync_status = "Retry pending".into();
            return false;
        };
        self.abs.retry = None;
        self.ui.shelf.extra.sync_status = "Synced".into();
        let data = &mut self.abs.reading.data;
        match reply.work {
            Work::Position(id, (at, _, stamp), _, _) => {
                if let Some(other) = reply.conflict {
                    if !data.flags.contains_key(&id) {
                        let local = self
                            .abs
                            .index
                            .books
                            .iter()
                            .find(|b| b.id == id)
                            .map_or(at, |b| b.position);
                        data.choices.insert(key(&id), (local, other));
                        self.ui.shelf.extra.conflicts = data.choices.clone();
                        self.ui.shelf.extra.sync_status = "Choose position".into();
                        self.ui.flash("Two resume points saved");
                    }
                } else {
                    data.last_server.insert(id.clone(), (at, false));
                    data.force.remove(&id);
                    if self
                        .abs
                        .index
                        .pending_progress
                        .get(&id)
                        .is_some_and(|p| p.0 == at && p.2 == stamp)
                    {
                        self.abs.index.pending_progress.remove(&id);
                    }
                    if self
                        .abs
                        .stream_progress
                        .as_ref()
                        .is_some_and(|v| v.0 == id && v.1 == at && v.3 == stamp)
                    {
                        self.abs.stream_progress = None;
                    }
                    if let Some(b) = self
                        .abs
                        .index
                        .books
                        .iter_mut()
                        .find(|b| b.id == id && b.position == at && b.stamp == stamp)
                    {
                        b.dirty = false;
                    }
                    self.abs.index.save(file, &mut self.ui);
                }
            }
            Work::Mark(id, done, total) => {
                if data.flags.get(&id) == Some(&done) {
                    data.flags.remove(&id);
                    data.last_server
                        .insert(id, (if done { total } else { 0 }, done));
                }
            }
            Work::Bookmark(edit) => data.edits.retain(|e| e != &edit),
            Work::History(_, sent) => {
                for s in &mut data.sessions {
                    if sent
                        .iter()
                        .any(|p| s.uuid == p.uuid && s.checkpoint == p.checkpoint)
                    {
                        s.dirty = false;
                    }
                }
            }
        }
        self.abs.reading.save(&mut self.ui);
        false
    }
    fn mark_reading(&mut self, k: &str, done: bool) {
        let Some(id) = id_of(k) else { return };
        self.abs.reading.flush(&mut self.ui);
        self.abs.reading.data.flags.insert(id.to_owned(), done);
        self.abs.reading.data.choices.remove(k);
        self.abs.reading.data.force.remove(id);
        self.ui.shelf.extra.conflicts.remove(k);
        self.abs.index.pending_progress.remove(id);
        if self.abs.stream_progress.as_ref().is_some_and(|e| e.0 == id) {
            self.abs.stream_progress = None;
        }
        if let Some(b) = self.abs.index.books.iter_mut().find(|b| b.id == id) {
            b.position = 0;
            b.dirty = false;
            b.continuing = false;
            b.stamp = now();
        }
        if let Some((list, _)) = &mut self.abs.remote {
            list.retain(|r| r.key != k);
        }
        self.ui.shelf.set_progress(k, 0, done);
        self.abs.index.show(&mut self.ui, self.abs.remote.as_ref());
        self.abs
            .index
            .save(&self.root.join("state/audiobookshelf.json"), &mut self.ui);
        self.abs.reading.save(&mut self.ui);
        self.ui.shelf.extra.sync_status = "Pending".into();
        self.abs.retry = None;
        self.dirty.mark_render();
    }
    pub(crate) fn abs_finish(&mut self, k: &str) {
        if self.abs.linked.as_deref() != Some(k) {
            return;
        }
        self.mark_reading(k, true);
        self.queue_next(k);
    }
    fn queue_next(&mut self, k: &str) {
        if !self.ui.shelf.settings.auto_next || self.abs.next_for.as_deref() == Some(k) {
            return;
        }
        let Some(next) = self.ui.shelf.next_book(k) else {
            // A catalog refresh resets this guard. Never scan the catalog on each audio tick.
            if self.ui.shelf.books.contains_key(k) {
                self.abs.next_for = Some(k.into());
            }
            return;
        };
        self.abs.next_for = Some(k.to_owned());
        if !self.ui.shelf.settings.excluded.contains(&next)
            && !self.ui.shelf.finished(&next)
            && !self.ui.abs_downloads.iter().any(|row| row.key == next)
        {
            self.abs.queue.enqueue(&next);
        }
    }
    pub(super) fn take_abs_jump(&mut self, k: &str) -> Option<u64> {
        if self.abs.jump.as_ref().is_some_and(|(key, _)| key == k) {
            return self.abs.jump.take().map(|(_, ms)| ms);
        }
        None
    }
    fn jump_reading(&mut self, k: String, ms: u64) {
        let Some(id) = id_of(&k) else { return };
        if self.abs.linked.as_ref() == Some(&k)
            && self
                .model
                .book_part()
                .is_some_and(|(book, _)| book.key == k)
        {
            if self.jump_abs(&k, ms).is_err() {
                self.ui.flash("Cannot jump to position");
            } else {
                Ui::show_abs_playback(&mut self.model);
            }
        } else if self.abs.index.books.iter().any(|b| b.id == id) {
            self.ui.abs_play = Some(id.into());
            self.abs.jump = Some((k, ms));
        } else if self.abs.online && !self.ui.abs_busy {
            Ui::innio_details(&mut self.model, &k);
            self.ui.shelf.stream = Some(k.clone());
            self.abs.jump = Some((k, ms));
        } else {
            self.ui.flash("Connect to Wi-Fi or download first");
        }
    }
    fn resolve_reading(&mut self, file: &Path, k: String, server: bool) {
        let Some(id) = id_of(&k) else { return };
        let Some((local, other)) = self.abs.reading.data.choices.remove(&k) else {
            return;
        };
        self.ui.shelf.extra.conflicts.remove(&k);
        let ms = if server { other } else { local };
        let stamp = now();
        let total = range_duration(&self.abs.index, &self.ui, id);
        self.abs.index.pending_progress.remove(id);
        if self.abs.stream_progress.as_ref().is_some_and(|p| p.0 == id) {
            self.abs.stream_progress = None;
        }
        if !server {
            self.abs.reading.data.force.insert(id.into(), stamp);
        }
        if let Some(b) = self.abs.index.books.iter_mut().find(|b| b.id == id) {
            b.position = ms;
            b.dirty = !server;
            b.stamp = stamp;
            b.continuing = ms > 0;
        } else if !server && total > 0 {
            self.abs
                .index
                .pending_progress
                .insert(id.into(), (ms, total, stamp));
        }
        if server {
            for session in self
                .abs
                .reading
                .data
                .sessions
                .iter_mut()
                .filter(|s| s.id == id)
            {
                if session.dirty {
                    session.updated = session.updated.min(stamp.saturating_sub(1));
                }
            }
            // Reassert the chosen point before sending any outstanding sessions.
            if total > 0 && ms > 0 {
                self.abs
                    .index
                    .pending_progress
                    .insert(id.into(), (ms, total, stamp));
                self.abs.reading.data.force.insert(id.into(), stamp);
            }
        }
        self.ui.shelf.set_progress(&k, ms, false);
        self.abs.index.save(file, &mut self.ui);
        self.abs.index.show(&mut self.ui, self.abs.remote.as_ref());
        self.abs.reading.save(&mut self.ui);
        self.abs.retry = None;
        self.jump_reading(k, ms);
    }
    pub(super) fn abs_reading(&mut self, file: &Path) {
        self.abs
            .reading
            .sample(&self.model, self.abs.linked.as_deref(), &mut self.ui);
        if self.model.playback == PlaybackState::Playing
            && self.ui.shelf.settings.auto_next
            && self.abs.linked != self.abs.next_for
        {
            if let Some(k) = self
                .abs
                .linked
                .clone()
                .filter(|k| self.model.book_part().is_some_and(|(b, _)| &b.key == k))
            {
                self.queue_next(&k);
            }
        }
        if !self.ui.shelf.settings.auto_next {
            self.abs.next_for = None;
        }
        let Some(req) = self.ui.shelf.extra.request.take() else {
            return;
        };
        match req {
            Request::Refresh => {
                self.abs.refreshed = None;
                self.abs.retry = None;
                self.ui.flash(if self.abs.online {
                    "Refreshing…"
                } else {
                    "Offline"
                });
            }
            Request::Add(k, t, label) => {
                self.abs.reading.edit(&mut self.ui, &k, t, Some(label));
                self.ui.flash("Bookmark saved");
            }
            Request::Remove(k, t) => {
                self.abs.reading.edit(&mut self.ui, &k, t, None);
                self.ui.flash("Bookmark removed");
            }
            Request::Jump(k, t) => self.jump_reading(k, t.saturating_mul(1000)),
            Request::Mark(k, done) => {
                self.stop_matching(&k);
                self.mark_reading(&k, done);
                self.ui.flash(if done {
                    "Marked finished"
                } else {
                    "Marked unfinished"
                });
            }
            Request::Resolve(k, server) => self.resolve_reading(file, k, server),
        }
        self.dirty.mark_render();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paused_on_two_devices_and_replay_of_an_acknowledged_position() {
        let server = json!({"libraryItemId":"abc","currentTime":140,"lastUpdate":2000});
        assert_eq!(
            conflict((30000, 200000, 1000), false, None, &server),
            Some(140000)
        );
        assert_eq!(conflict((30000, 200000, 1000), true, None, &server), None);
        assert_eq!(
            conflict((30000, 200000, 1000), false, Some((140000, false)), &server),
            None
        );
        assert_eq!(
            conflict((30000, 200000, 3000), false, Some((10000, false)), &server),
            Some(140000)
        );
        assert_eq!(conflict((138000, 200000, 0), false, None, &server), None);
    }
    #[test]
    fn offline_edits_survive_restart_and_do_not_leak_to_another_account() {
        let mut index = Index {
            account: "url\nuser".to_string(),
            ..Default::default()
        };
        let dir = std::env::temp_dir().join(uuid());
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("user");
        let mut ui = Ui::default();
        let mut state = Journal::default();
        state.restore(&path, &index, &mut ui);
        let k = "abs_book:abc";
        state.edit(&mut ui, k, 22, Some("One".into()));
        state.import(
            &json!([]),
            &json!([{"libraryItemId":"abc","time":33,"title":"Phone"}]),
            &index,
            &mut ui,
        );
        assert_eq!(ui.shelf.extra.marks[k].len(), 2);
        state.edit(&mut ui, k, 33, None);
        let mut restored = Journal::default();
        restored.restore(&path, &index, &mut ui);
        assert_eq!(ui.shelf.extra.marks[k].len(), 1);
        assert_eq!(ui.shelf.extra.marks[k][&22], "One");
        assert_eq!(restored.data.edits.len(), 2);
        index.account = "url\nsecond".into();
        restored.restore(&path, &index, &mut ui);
        assert!(ui.shelf.extra.marks.is_empty());
        assert!(restored.pending(&index, &ui).is_none());
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn disagreement_survives_refresh_and_suppresses_upload_until_chosen() {
        let mut index = Index {
            account: "demo".into(),
            ..Default::default()
        };
        index
            .pending_progress
            .insert("abc".into(), (33_000, 300_000, 3500));
        let mut state = Journal::default();
        let mut ui = Ui::default();
        for _ in 0..2 {
            state.import(
                &json!([{"libraryItemId":"abc","currentTime":250}]),
                &Value::Null,
                &index,
                &mut ui,
            );
            assert_eq!(ui.shelf.extra.conflicts["abs_book:abc"], (33000, 250000));
            assert!(state.pending(&index, &ui).is_none());
        }
        state.data.choices.clear();
        state.data.force.insert("abc".into(), 3900);
        assert!(matches!(
            state.pending(&index, &ui),
            Some(Work::Position(_, _, true, _))
        ));
    }
    #[test]
    fn history_sends_elapsed_listening_not_the_distance_skipped() {
        let s = Session {
            uuid: uuid(),
            id: "abc".into(),
            duration: 1800000,
            start: 10000,
            at: 550000,
            listened: 15240,
            updated: now(),
            ..Default::default()
        };
        let payload = s.record();
        assert_eq!(payload["timeListening"], 15);
        assert_eq!(payload["currentTime"], 550.);
        assert_eq!(payload["playMethod"], 3);
        assert_eq!(payload["id"], s.record()["id"]);
        assert_eq!(s.uuid.len(), 36);
    }
    #[test]
    #[ignore = "isolated v11 HTTPS fixture"]
    fn fixture_reading_round_trip() {
        let file = Path::new("/tmp/innio-reading-test.json");
        let login = (
            "https://localhost:9443".into(),
            "reader".into(),
            "demo-secret".into(),
        );
        session(file, Some(login)).unwrap();
        let s = Session {
            uuid: uuid(),
            id: "abc".into(),
            duration: 1800000,
            start: 10000,
            at: 550000,
            listened: 15240,
            updated: now(),
            ..Default::default()
        };
        send(
            file,
            Work::Bookmark(Edit {
                id: "abc".into(),
                seconds: 11,
                label: Some("Y2".into()),
            }),
        )
        .unwrap();
        send(
            file,
            Work::Bookmark(Edit {
                id: "abc".into(),
                seconds: 11,
                label: None,
            }),
        )
        .unwrap();
        send(file, Work::Mark("abc".into(), true, 1800000)).unwrap();
        send(file, Work::Mark("abc".into(), false, 1800000)).unwrap();
        send(file, Work::History(uuid(), vec![s])).unwrap();
    }
}
