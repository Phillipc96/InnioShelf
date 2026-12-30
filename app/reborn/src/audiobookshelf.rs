mod browse;
mod chapters;
mod epub;
mod reading;
mod route;
pub(crate) mod stream;
mod transfer;
mod volumes;
mod window;
use super::DirtyState;
use reborn_core::{AppModel, Screen};
use reborn_ui::{Item, Ui};
use serde_json::{json, Value};
use std::{fs, io::Write, os::unix::fs::OpenOptionsExt, path::Path, sync::mpsc};
type Result<T> = std::result::Result<T, &'static str>;
type Login = (String, String, String);
type Shelves = (Vec<Item>, Vec<Item>);
use std::time::Instant;
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Index {
    #[serde(skip)]
    unavailable: std::collections::HashSet<String>,
    account: String,
    #[serde(default)]
    pending_progress: std::collections::BTreeMap<String, (u64, u64, u64)>,
    books: Vec<Saved>,
}
#[derive(serde::Serialize, serde::Deserialize)]
struct Saved {
    #[serde(default)]
    chapters: Vec<reborn_core::books::Span>,
    id: String,
    tracks: Vec<Track>,
    position: u64,
    continuing: bool,
    dirty: bool,
    stamp: u64,
}
impl Saved {
    fn valid(&self, music: &Path) -> bool {
        self.valid_files(music, &self.tracks)
    }
    fn valid_files(&self, music: &Path, tracks: &[Track]) -> bool {
        let Some(first) = self.tracks.first() else {
            return false;
        };
        let root = if first.source_id.starts_with("uuid:") {
            if volumes::card(music, false).as_deref() != Some(first.source_id.as_str()) {
                return false;
            }
            Path::new(volumes::SD)
        } else {
            music
        };
        let dir = root.join("Audiobooks/Audiobookshelf").join(&self.id);
        ident(&self.id)
            && !tracks.is_empty()
            && dir.canonicalize().is_ok_and(|p| p == dir)
            && tracks.iter().all(|t| {
                t.source_id == first.source_id
                    && t.path.parent() == Some(dir.as_path())
                    && t.duration_ms > 0
                    && t.size > 0
                    && t.path
                        .symlink_metadata()
                        .is_ok_and(|f| f.is_file() && f.len() == t.size)
            })
    }
    fn row(&self) -> Item {
        let t = &self.tracks[0];
        Item::new(&t.title, format!("abs_book:{}", self.id)).with_secondary(&t.artist)
    }
    fn open(&self) -> Download {
        let t = &self.tracks[0];
        Download {
            chapters: self.chapters.clone(),
            tracks: self.tracks.clone(),
            position: self.position,
            book: Book {
                key: format!("abs_book:{}", self.id),
                title: t.title.clone(),
                author: t.artist.clone(),
                parts: (0..self.tracks.len()).collect(),
                duration_ms: self.tracks.iter().map(|t| t.duration_ms).sum(),
                art: None,
                series: None,
            },
        }
    }
}
// Optional fields in Audiobookshelf JSON differ across server versions.
trait AbsField {
    fn field(&self, name: &str) -> &Value;
}
impl AbsField for Value {
    fn field(&self, name: &str) -> &Value {
        self.get(name).unwrap_or(&Value::Null)
    }
}
fn account(file: &Path) -> Option<String> {
    let v: Value = serde_json::from_slice(&fs::read(file).ok()?).ok()?;
    Some(format!(
        "{}\n{}",
        v.field("url").as_str()?,
        v.field("uid").as_str()?
    ))
}
impl Index {
    fn restore(file: &Path, music: &Path) -> Self {
        let Some(owner) = account(file) else {
            return Self::default();
        };
        let mut index: Self = fs::read(file.with_extension("downloads"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        if index.account != owner {
            return Self {
                account: owner,
                ..Default::default()
            };
        }
        index.books.retain(|b| b.on_sd() || b.valid(music));
        index.check_card(music);
        index
    }
    fn detach_progress(&mut self, i: usize) {
        let b = &self.books[i];
        if b.dirty {
            self.pending_progress.insert(
                b.id.clone(),
                (
                    b.position,
                    b.tracks.iter().map(|t| t.duration_ms).sum(),
                    b.stamp,
                ),
            );
        }
    }
    fn save(&self, file: &Path, ui: &mut Ui) {
        if let Ok(bytes) = serde_json::to_vec(self) {
            if reborn_core::atomic_write(&file.with_extension("downloads"), &bytes).is_err() {
                ui.flash("Cannot save downloads index");
            }
        }
    }
    fn add(&mut self, d: &Download) {
        let id = d.book.key.trim_start_matches("abs_book:").to_owned();
        self.unavailable.remove(&id);
        self.books.retain(|b| b.id != id);
        self.books.insert(
            0,
            Saved {
                chapters: d.chapters.clone(),
                id,
                tracks: d.tracks.clone(),
                position: d.position,
                continuing: d.position > 0,
                dirty: false,
                stamp: 0,
            },
        );
    }
    fn show(&self, ui: &mut Ui, remote: Option<&Shelves>) {
        ui.shelf.invalidate();
        ui.abs_downloads = self
            .books
            .iter()
            .filter(|b| !self.unavailable.contains(&b.id))
            .map(Saved::row)
            .collect();
        let (mut listening, recent) = remote.cloned().unwrap_or_default();
        for b in self.books.iter().rev() {
            if self.unavailable.contains(&b.id) {
                continue;
            }
            let item = b.row();
            if b.dirty || remote.is_none() {
                listening.retain(|r| r.key != item.key);
            }
            if b.continuing && !listening.iter().any(|r| r.key == item.key) {
                listening.insert(0, item);
            }
        }
        listening.retain(|r| !ui.shelf.finished(&r.key));
        ui.abs_continue = listening;
        ui.abs_recent = recent;
    }
}
struct Refresh {
    url: String,
    auth: String,
    shelves: Shelves,
    imported: Vec<Download>,
    progress: Value,
    bookmarks: Value,
}
#[derive(Default)]
pub struct Client {
    volumes: volumes::Manager,
    chapters: chapters::Cache,
    pub(crate) night: crate::sleep_timer::Night,
    queue: transfer::Queue,
    queued_download: bool,
    reading: reading::Journal,
    jump: Option<(String, u64)>,
    next_for: Option<String>,
    browser: browse::Browser,
    prepared_detail: Option<String>,
    cover_owner: Option<crate::runtime::ArtOwner>,
    streaming: Option<String>,
    opening: bool,
    stream_progress: Option<(String, u64, u64, u64)>,
    resetting: Option<(String, mpsc::Receiver<Result<()>>)>,
    previous_speed: Option<(String, u16)>,
    boot_checked: bool,
    auto_running: bool,
    auto_enabled: bool,
    attempted: std::collections::HashSet<String>,
    pending: Option<mpsc::Receiver<Result<Refresh>>>,
    active: bool,
    ready: bool,
    online: bool,
    refreshed: Option<Instant>,
    remote: Option<Shelves>,
    index: Index,
    meter: Option<mpsc::Receiver<String>>,
    download: Option<mpsc::Receiver<Result<Download>>>,
    sync: Option<mpsc::Receiver<Result<reading::Reply>>>,
    retry: Option<Instant>,
    last: Option<(String, u64, bool)>,
    linked: Option<String>,
}
impl Client {
    fn next_auto(&self, ui: &Ui) -> Option<String> {
        if !self.online
            || !ui.shelf.settings.auto_download
            || self.streaming.is_some()
            || self.stream_progress.is_some()
            || self.remote.is_none()
            || self.index.books.iter().any(|b| b.dirty) && self.retry.is_none()
        {
            return None;
        }
        ui.abs_continue.iter().find_map(|row| {
            let id = row.key.strip_prefix("abs_book:")?;
            if !ident(id)
                || ui.shelf.settings.excluded.contains(&row.key)
                || self.attempted.contains(id)
                || self.index.books.iter().any(|b| b.id == id)
                || !ui.shelf.books.get(&row.key).is_some_and(|b| b.audio)
            {
                return None;
            }
            Some(id.to_owned())
        })
    }

    pub fn tick(&mut self, root: &Path, ui: &mut Ui, m: &mut AppModel, dirty: &mut DirtyState) {
        let active = matches!(
            m.screen,
            Screen::Audiobookshelf
                | Screen::AbsContinue
                | Screen::AbsRecent
                | Screen::AbsDownloads
                | Screen::AbsDetail
        );
        let active =
            active || reborn_ui::shelf::group(m.screen).is_some() || m.screen == Screen::AbsOptions;
        let enter = active && !self.active;
        self.active = active;
        let online = matches!(
            ui.wifi.status,
            reborn_ui::WifiStatus::Connected(_) | reborn_ui::WifiStatus::NoInternet(_)
        );
        let file = root.join("state/audiobookshelf.json");
        let music = &m.settings.music_directory;
        let boot = !self.boot_checked && !music.as_os_str().is_empty();
        self.boot_checked = true;
        if !self.ready && (active || ui.abs_login.is_some() || (boot && file.is_file())) {
            self.index = Index::restore(&file, music);
            self.browser
                .restore(root, &self.index.account, &mut ui.shelf);
            // Restore the actual playback queue, never the order of the downloads list.
            if let Some((listening, _)) = m.book_part() {
                if m.current().is_some_and(|t| {
                    t.source_id == stream::SOURCE
                        && t.path.starts_with(format!(
                            "abs-stream/{}",
                            stream::scope(&self.index.account)
                        ))
                }) {
                    self.linked = Some(listening.key.clone());
                }
                if let Some(saved) = self.index.books.iter().find(|b| {
                    listening.key.strip_prefix("abs_book:") == Some(b.id.as_str())
                        && m.queue.len() == b.tracks.len()
                        && m.queue.iter().zip(&b.tracks).all(|(q, t)| q.path == t.path)
                }) {
                    self.linked = Some(listening.key.clone());
                    for (q, t) in m.queue.iter_mut().zip(&saved.tracks) {
                        if q.size == 0 {
                            *q = t.clone();
                        }
                    }
                }
            }
            self.ready = true;
            self.index.show(ui, None);
            if !online {
                ui.abs_status = "Offline".into();
            }
            dirty.mark_render();
        }
        if self.ready {
            self.reading.restore(&file, &self.index, ui);
            let settings = &ui.shelf.settings.extra;
            if route::update(
                &self.index.account,
                &ui.wifi.status,
                &settings.home_ssid,
                &settings.home_url,
            ) {
                self.refreshed = None;
            }
            self.browser.tick(root, ui, m, dirty, online);
        }
        let music = &m.settings.music_directory;
        let auto = ui.shelf.settings.auto_download;
        let refresh_auto = auto || ui.shelf.settings.auto_next;
        if self.auto_enabled != auto {
            self.auto_enabled = auto;
            self.attempted.clear();
            if auto && self.remote.is_none() {
                self.refreshed = None;
            }
        }
        ui.shelf.automatic = self.auto_running;
        if self.auto_running
            && (!online || !auto || ui.shelf.stream.is_some() || ui.shelf.reset.is_some())
        {
            self.meter = None;
        }
        if online != self.online {
            self.online = online;
            self.refreshed = None;
            self.retry = None;
            self.remote = None;
            self.index.show(ui, None);
            ui.abs_status = if online {
                String::new()
            } else {
                "Offline".into()
            };
            dirty.mark_render();
        }
        if !self.volumes.busy()
            && self.resetting.is_none()
            && self.sync.is_none()
            && self.download.is_none()
            && self.pending.is_none()
            && (ui.abs_login.is_some()
                || ((active || refresh_auto || self.streaming.is_some())
                    && online
                    && self.refreshed.is_none_or(|t| {
                        (enter && t.elapsed().as_secs() >= 60)
                            || (refresh_auto && t.elapsed().as_secs() >= 900)
                    })))
        {
            let login = ui.abs_login.take();
            let old = account(&file);
            let known = self
                .index
                .books
                .iter()
                .map(|b| b.id.clone())
                .collect::<Vec<_>>();
            let music = music.clone();
            let file = file.clone();
            let (tx, rx) = mpsc::channel();
            self.pending = Some(rx);
            ui.abs_busy = true;
            self.refreshed = Some(Instant::now());
            ui.abs_status = if login.is_some() {
                "Signing in…"
            } else {
                "Loading…"
            }
            .into();
            std::thread::spawn(move || {
                let result = (|| {
                    let migrate = login.is_none();
                    let (url, token, user) = session(&file, login)?;
                    let auth = format!("Authorization: Bearer {token}");
                    let shelves = shelves(|p| request(&url, p, &auth, None))?;
                    let mut imported = vec![];
                    // Older builds saved audio but no manifest. Verify against the server once.
                    if migrate && (old.is_none() || old == account(&file)) {
                        for entry in fs::read_dir(music.join("Audiobooks/Audiobookshelf"))
                            .into_iter()
                            .flatten()
                            .flatten()
                        {
                            let id = entry.file_name().to_string_lossy().into_owned();
                            if ident(&id)
                                && !known.contains(&id)
                                && entry.file_type().is_ok_and(|t| t.is_dir())
                            {
                                if let Ok(d) = fetch(&music, &id, &url, &token, &user, None, false)
                                {
                                    imported.push(d);
                                }
                            }
                        }
                    }
                    Ok(Refresh {
                        url,
                        auth,
                        shelves,
                        imported,
                        progress: user.field("user").field("mediaProgress").clone(),
                        bookmarks: user
                            .get("user")
                            .and_then(|u| u.get("bookmarks"))
                            .cloned()
                            .unwrap_or_default(),
                    })
                })();
                let _ = tx.send(result);
            });
        }
        if let Some(rx) = &self.pending {
            let result = match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return,
                Err(_) => Err("Try again"),
                Ok(r) => r,
            };
            self.pending = None;
            ui.abs_busy = false;
            if account(&file).as_deref() != Some(&self.index.account) {
                self.index = Index::restore(&file, music);
                self.browser
                    .restore(root, &self.index.account, &mut ui.shelf);
                self.last = None;
                self.stream_progress = None;
                self.linked = None;
            }
            self.remote = None;
            match result {
                Ok(r) => {
                    self.attempted.clear();
                    self.next_for = None;
                    self.browser.refresh(r.url, r.auth);
                    for d in r.imported {
                        self.index.add(&d);
                    }
                    self.reading.restore(&file, &self.index, ui);
                    self.reading
                        .import(&r.progress, &r.bookmarks, &self.index, ui);
                    for b in &mut self.index.books {
                        if b.dirty || self.reading.protected(&b.id) {
                            continue;
                        }
                        b.continuing = r
                            .shelves
                            .0
                            .iter()
                            .any(|i| i.key == format!("abs_book:{}", b.id));
                        if let Some(p) = r.progress.as_array().and_then(|ps| {
                            ps.iter()
                                .find(|p| p.field("libraryItemId") == b.id.as_str())
                        }) {
                            b.position = if p.field("isFinished") == true {
                                0
                            } else {
                                (p.field("currentTime").as_f64().unwrap_or(0.) * 1000.) as u64
                            };
                            b.continuing =
                                b.position > 0 || (b.continuing && p.field("isFinished") != true);
                        }
                    }
                    self.index.save(&file, ui);
                    if online {
                        self.remote = Some(r.shelves);
                    }
                    ui.abs_status = if online {
                        String::new()
                    } else {
                        "Offline".into()
                    };
                }
                Err(e) => {
                    ui.abs_status = e.into();
                    if active {
                        ui.flash(e);
                    }
                }
            }
            self.index.show(ui, self.remote.as_ref());
            dirty.mark_render();
        }
    }
}
fn safe_base(base: &str) -> bool {
    base.strip_prefix("https://")
        .is_some_and(|s| !s.is_empty() && !s.starts_with('/'))
        && !base.contains(['@', '?', '#', '\\', '"'])
        && !base.contains(char::is_whitespace)
        && !base.contains(char::is_control)
}
fn request(base: &str, path: &str, header: &str, body: Option<Value>) -> Result<Value> {
    if !safe_base(base) || header.contains(['\r', '\n', '"', '\\']) {
        return Err("Invalid server or session");
    }
    // Keep credentials out of command arguments, crash reports and logs.
    let mut config = format!("header = \"{header}\"\n");
    if path.starts_with("/api/me/item/") && path.contains("/bookmark/") && body.is_none() {
        config.push_str("request = DELETE\n");
    }
    if path.starts_with("/api/me/progress/") {
        if body.is_none() {
            config.push_str("request = DELETE\n");
        } else {
            config.push_str("request = PATCH\n");
        }
    }
    if let Some(data) = body {
        config.push_str("header = \"Content-Type: application/json\"\n");
        config.push_str(&format!("data-raw = {}\n", json!(data.to_string())));
    }
    let replay_safe = !config.contains("data-raw = ") && !config.contains("request = ");
    let bytes = route::capture(base, replay_safe, config.as_bytes(), 4194304, |command| {
        command.args([
            "--max-time",
            "18",
            "--max-filesize",
            "4194304",
            "-K",
            "-",
            "--url",
            &format!("{base}{path}"),
        ]);
    })?;
    if bytes.is_empty() || bytes == b"OK" {
        return Ok(Value::Null);
    }
    serde_json::from_slice(&bytes).map_err(|_| "Check server URL")
}
#[cfg(test)]
fn load(file: &Path, login: Option<Login>) -> Result<Shelves> {
    let (url, token, _) = session(file, login)?;
    shelves(|p| request(&url, p, &format!("Authorization: Bearer {token}"), None))
}
fn session(file: &Path, login: Option<Login>) -> Result<(String, String, Value)> {
    let (url, response) = if let Some((url, user, pass)) = login {
        let r = request(
            &url,
            "/login",
            "x-return-tokens: true",
            Some(json!({"username":user,"password":pass})),
        )?;
        (url, r)
    } else {
        let session: Value =
            serde_json::from_slice(&fs::read(file).map_err(|_| "Open Server Setup")?)
                .map_err(|_| "Sign in again")?;
        let url = session.field("url").as_str().ok_or("Sign in again")?;
        let refresh = session.field("refresh").as_str().ok_or("Sign in again")?;
        (
            url.to_owned(),
            request(
                url,
                "/auth/refresh",
                &format!("x-refresh-token: {refresh}"),
                Some(json!({})),
            )?,
        )
    };
    let token = response
        .field("user")
        .field("accessToken")
        .as_str()
        .ok_or("Check login")?;
    let refresh = response
        .field("user")
        .field("refreshToken")
        .as_str()
        .ok_or("Check server version")?;
    let tmp = file.with_extension("tmp");
    let save = || -> std::io::Result<()> {
        let mut f = fs::OpenOptions::new()
            .mode(0o600)
            .create(true)
            .truncate(true)
            .write(true)
            .open(&tmp)?;
        let account = response
            .get("user")
            .and_then(|u| {
                u.get("id")
                    .and_then(Value::as_str)
                    .or_else(|| u.get("username").and_then(Value::as_str))
            })
            .unwrap_or("");
        let credentials = json!({"url":url,"refresh":refresh,"uid":account});
        f.write_all(credentials.to_string().as_bytes())?;
        f.sync_all()?;
        fs::rename(tmp, file)
    };
    save().map_err(|_| "Could not save login")?;
    stream::remember(&url, token, &account(file).unwrap_or_default());
    Ok((url, token.into(), response))
}
fn shelves(mut get: impl FnMut(&str) -> Result<Value>) -> Result<Shelves> {
    let progress = get("/api/me/items-in-progress?limit=100")?;
    let libs = get("/api/libraries")?;
    let mut recent = vec![];
    for lib in libs.field("libraries").as_array().ok_or("Library error")? {
        if lib.field("mediaType") != "book" {
            continue;
        }
        let id = lib.field("id").as_str().ok_or("Library error")?;
        if !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            return Err("Invalid library ID");
        }
        let items = get(&format!(
            "/api/libraries/{id}/items?limit=25&sort=addedAt&desc=1&minified=1"
        ))?;
        recent.extend(
            items
                .field("results")
                .as_array()
                .ok_or("Library error")?
                .iter()
                .cloned(),
        );
    }
    recent.sort_by_key(|x| std::cmp::Reverse(x.field("addedAt").as_u64().unwrap_or(0)));
    let rows = |items: &[Value], limit: usize| {
        items
            .iter()
            .filter_map(|v| {
                if v.field("mediaType") == "podcast"
                    || (v.field("media").field("numTracks") == 0
                        && !v
                            .field("media")
                            .field("ebookFormat")
                            .as_str()
                            .is_some_and(|s| s.eq_ignore_ascii_case("epub")))
                {
                    return None;
                }
                let id = v.field("id").as_str()?;
                let meta = v.field("media").field("metadata");
                Some(
                    Item::new(meta.field("title").as_str()?, format!("abs_book:{id}"))
                        .with_secondary(meta.field("authorName").as_str().unwrap_or("")),
                )
            })
            .take(limit)
            .collect()
    };
    Ok((
        rows(
            progress
                .field("libraryItems")
                .as_array()
                .ok_or("Progress error")?,
            100,
        ),
        rows(&recent, 25),
    ))
}
use reborn_core::{
    books::{Book, Listening},
    PlaybackState, Track,
};
struct Download {
    chapters: Vec<reborn_core::books::Span>,
    tracks: Vec<Track>,
    book: Book,
    position: u64,
}
fn ident(id: &str) -> bool {
    !id.is_empty()
        && id.len() < 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}
fn resume(tracks: &[Track], mut ms: u64) -> (usize, u64) {
    for (i, t) in tracks.iter().enumerate() {
        if ms < t.duration_ms {
            return (i, ms);
        }
        ms -= t.duration_ms;
    }
    (0, 0)
}
fn download(
    file: &Path,
    music: &Path,
    id: &str,
    meter: mpsc::Sender<String>,
    automatic: bool,
) -> Result<Download> {
    if !ident(id)
        || (music != Path::new("/media/internal/music") && music != Path::new(volumes::SD))
    {
        return Err("Check internal storage");
    }
    let (url, token, user) = session(file, None)?;
    fetch(
        music,
        id,
        &url,
        &token,
        &user,
        Some((meter, automatic)),
        false,
    )
}
fn fetch(
    music: &Path,
    id: &str,
    url: &str,
    token: &str,
    user: &Value,
    meter: Option<(mpsc::Sender<String>, bool)>,
    streaming: bool,
) -> Result<Download> {
    let auth = format!("Authorization: Bearer {token}");
    let item = request(url, &format!("/api/items/{id}?expanded=1"), &auth, None)?;
    let media = item.field("media");
    let title = media
        .field("metadata")
        .field("title")
        .as_str()
        .ok_or("Title missing")?
        .to_owned();
    let author = media
        .field("metadata")
        .field("authorName")
        .as_str()
        .unwrap_or("")
        .to_owned();
    let mut audio = media
        .field("audioFiles")
        .as_array()
        .ok_or("No audio")?
        .clone();
    if audio.is_empty() {
        return Err("No audio");
    }
    audio.sort_by_key(|a| a.field("index").as_u64().unwrap_or(0));
    let sd = music == Path::new(volumes::SD);
    let source = if sd {
        volumes::writable()?
    } else {
        "internal".into()
    };
    let dir = music.join("Audiobooks").join("Audiobookshelf").join(id);
    if !streaming {
        if meter.is_some() {
            volumes::folder(music, id)?;
        }
        if !dir.canonicalize().is_ok_and(|d| d == dir) {
            return Err("Check book folder");
        }
    }
    let mut total = audio
        .iter()
        .filter_map(|a| a.field("metadata").field("size").as_u64())
        .fold(0u64, u64::saturating_add)
        .max(1);
    let mut completed = 0u64;
    let owner = stream::scope(&format!(
        "{}\n{}",
        url,
        user.field("user")
            .field("id")
            .as_str()
            .or_else(|| user.field("user").field("username").as_str())
            .unwrap_or("")
    ));
    let mut tracks = vec![];
    for (n, a) in audio.iter().enumerate() {
        let ino = a
            .field("ino")
            .as_str()
            .filter(|v| ident(v))
            .ok_or("Missing file ID")?;
        let ext = a
            .field("metadata")
            .field("ext")
            .as_str()
            .unwrap_or("")
            .trim_start_matches('.')
            .to_ascii_lowercase();
        if !matches!(
            ext.as_str(),
            "m4b" | "m4a" | "mp3" | "ogg" | "opus" | "aac" | "flac"
        ) {
            return Err("Unsupported audio file");
        }
        let catalog_size = a
            .get("metadata")
            .and_then(|v| v.get("size"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let size = if meter.is_some() || streaming {
            transfer::served_size(url, &auth, id, ino).unwrap_or(catalog_size)
        } else {
            catalog_size
        };
        if size == 0 {
            return Err("Unknown size");
        }
        total = total.saturating_sub(catalog_size).saturating_add(size);
        if sd && volumes::writable()? != source {
            return Err("Card changed");
        }
        let duration_ms = (a.field("duration").as_f64().unwrap_or(0.) * 1000.).round() as u64;
        if duration_ms == 0 || duration_ms > 31536000000 {
            return Err("Invalid duration");
        }
        let filename = format!("{:04}-{ino}.{ext}", n + 1);
        let path = if streaming {
            std::path::PathBuf::from(format!("abs-stream/{owner}/{id}/{ino}"))
        } else {
            dir.join(&filename)
        };
        if !streaming
            && !path
                .symlink_metadata()
                .is_ok_and(|f| f.is_file() && f.len() == size)
        {
            let Some((progress, _)) = meter.as_ref() else {
                return Err("Download incomplete");
            };
            let revision = a.field("metadata").field("mtimeMs").to_string();
            transfer::Part {
                path: &path,
                url,
                auth: &auth,
                owner: &owner,
                item: id,
                ino,
                size,
                revision: &revision,
                completed,
                total,
                meter: progress,
            }
            .save()?;
        }
        completed = completed.saturating_add(size);
        tracks.push(Track {
            id: if streaming { 0 } else { (n + 1) as i64 },
            source_id: if streaming {
                stream::SOURCE.into()
            } else {
                source.clone()
            },
            path,
            filename,
            size,
            title: title.clone(),
            album: title.clone(),
            artist: author.clone(),
            album_artist: author.clone(),
            track: n as u32 + 1,
            duration_ms,
            codec: ext,
            online: true,
            book: true,
            ..Default::default()
        });
    }
    if sd && volumes::writable()? != source {
        return Err("Card changed");
    }
    let position = user
        .field("user")
        .field("mediaProgress")
        .as_array()
        .and_then(|p| {
            p.iter()
                .find(|v| v.field("libraryItemId") == id && v.field("isFinished") != true)
        })
        .and_then(|p| p.field("currentTime").as_f64())
        .unwrap_or(0.);
    let book = Book {
        key: format!("abs_book:{id}"),
        title,
        author,
        parts: (0..tracks.len()).collect(),
        duration_ms: tracks.iter().map(|t| t.duration_ms).sum(),
        art: None,
        series: None,
    };
    Ok(Download {
        chapters: chapters::parse(media, &tracks),
        tracks,
        book,
        position: (position * 1000.) as u64,
    })
}
impl super::Runtime {
    fn stop_matching(&mut self, key: &str) {
        if self.model.book.as_ref().is_some_and(|b| b.key == key) {
            let generation = self.model.invalidate();
            self.playback.stop(generation);
            self.model.queue.clear();
            self.model.queue_entry_ids.clear();
            self.model.queue_position = 0;
            self.model.position_ms = 0;
            self.model.book = None;
            self.model.playback = PlaybackState::Stopped;
            self.abs.linked = None;
            self.abs.last = None;
            self.abs.streaming = None;
            self.checkpoint();
        }
    }
    fn begin_reset(&mut self, file: &Path, key: String) {
        let Some(id) = key
            .strip_prefix("abs_book:")
            .filter(|s| ident(s))
            .map(str::to_owned)
        else {
            return;
        };
        if !self.abs.online {
            self.ui.flash("Wi-Fi required");
            return;
        }
        if self.abs.linked.as_ref() == Some(&key) && self.model.playback == PlaybackState::Playing {
            self.pause();
        }
        let file = file.to_owned();
        let (tx, rx) = mpsc::channel();
        self.abs.resetting = Some((key, rx));
        self.ui.abs_busy = true;
        std::thread::spawn(move || {
            let result = session(&file, None).and_then(|(url, token, user)| {
                let entries = user
                    .field("user")
                    .field("mediaProgress")
                    .as_array()
                    .ok_or("Cannot check progress")?;
                if let Some(p) = entries.iter().find(|p| {
                    p.field("libraryItemId") == id.as_str() && p.field("episodeId").is_null()
                }) {
                    let progress = p
                        .field("id")
                        .as_str()
                        .filter(|s| ident(s))
                        .ok_or("Cannot identify progress")?;
                    request(
                        &url,
                        &format!("/api/me/progress/{progress}"),
                        &format!("Authorization: Bearer {token}"),
                        None,
                    )?;
                }
                Ok(())
            });
            let _ = tx.send(result);
        });
    }
    fn finish_reset(&mut self, file: &Path) {
        let Some((key, rx)) = &self.abs.resetting else {
            return;
        };
        let result = match rx.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return,
            Ok(v) => v,
            _ => Err("Reset failed"),
        };
        let key = key.clone();
        self.abs.resetting = None;
        self.ui.abs_busy = false;
        self.dirty.mark_render();
        if let Err(e) = result {
            self.ui.flash(e);
            return;
        }
        self.stop_matching(&key);
        self.abs.reading.reset(&key, &mut self.ui);
        self.model.library.shelf.books.remove(&key);
        self.write_shelf();
        let id = key.trim_start_matches("abs_book:");
        if self.abs.stream_progress.as_ref().is_some_and(|v| v.0 == id) {
            self.abs.stream_progress = None;
        }
        self.abs.index.pending_progress.remove(id);
        self.abs.index.save(file, &mut self.ui);
        if let Some(remote) = &mut self.abs.remote {
            remote.0.retain(|i| i.key != key);
        }
        if let Some(b) = self.abs.index.books.iter_mut().find(|b| b.id == id) {
            b.position = 0;
            b.continuing = false;
            b.dirty = false;
            self.abs.index.save(file, &mut self.ui);
            if self.model.screen == Screen::AbsDetail && self.model.navigation.filter == key {
                self.ui.shelf.prompt = Some((key, true));
                self.model.navigation.focus = 0;
                self.model.navigation.scroll = 0;
            }
        }
        self.abs.index.show(&mut self.ui, self.abs.remote.as_ref());
        self.ui.flash("Playback reset");
    }
    fn remove_download(&mut self, file: &Path, key: &str) {
        let Some(i) = self
            .abs
            .index
            .books
            .iter()
            .position(|b| key.strip_prefix("abs_book:") == Some(&b.id))
        else {
            return;
        };
        let b = &self.abs.index.books[i];

        if !b.valid(&self.model.settings.music_directory)
            || !b.tracks.iter().enumerate().all(|(i, t)| {
                t.path.file_name().and_then(|f| f.to_str()) == Some(&t.filename)
                    && t.filename.starts_with(&format!("{:04}-", i + 1))
            })
        {
            self.ui.flash("Check download files");
            return;
        }
        let _window = if b.on_sd() {
            let Some(first) = b.tracks.first() else {
                return;
            };
            match window::Window::open(&first.source_id) {
                Ok(w) => Some(w),
                Err(msg) => {
                    self.ui.flash(msg);
                    return;
                }
            }
        } else {
            None
        };
        if self.model.book_part().is_some_and(|(b, _)| b.key == key) {
            if self.model.playback == PlaybackState::Playing {
                self.pause();
            }
            self.abs_checkpoint(file);
        }
        self.abs.index.detach_progress(i);
        if let Ok(bytes) = serde_json::to_vec(&self.abs.index) {
            if reborn_core::atomic_write(&file.with_extension("downloads"), &bytes).is_err() {
                self.ui.flash("Cannot preserve progress");
                return;
            }
        }
        self.stop_matching(key);
        let b = &self.abs.index.books[i];
        let mut failed = false;
        for t in &b.tracks {
            if fs::remove_file(&t.path).is_err() {
                failed = true;
                break;
            }
        }
        self.abs.index.books.remove(i);
        self.abs.index.save(file, &mut self.ui);
        self.abs.index.show(&mut self.ui, self.abs.remote.as_ref());
        self.ui.shelf.settings.excluded.insert(key.into());
        self.ui.shelf.changed = true;
        self.ui.flash(if failed {
            "Some files remain"
        } else {
            "Download removed"
        });
        self.dirty.mark_render();
    }

    fn prepare_detail(&mut self) {
        self.playback.expire_preload();
        // A Play request can leave the detail screen on the same tick.
        // Its load claims the matching open or discards it.
        if self.ui.abs_play.is_some() {
            self.abs.prepared_detail = None;
            return;
        }
        let key = &self.model.navigation.filter;
        let visible = self.abs.ready
            && self.model.screen == Screen::AbsDetail
            && !self.model.screen_off
            && self.model.output == reborn_core::AudioOutput::Wired
            && self.ui.shelf.remove.is_none()
            && self.ui.shelf.reset.is_none()
            && self.ui.shelf.prompt.is_none()
            && self.abs.resetting.is_none()
            && self.ui.shelf.stream.is_none();
        if visible && self.abs.prepared_detail.as_ref() == Some(key) {
            return;
        }
        self.playback.cancel_preload();
        self.abs.prepared_detail = None;
        if !visible || self.playback.has_pending_start() {
            return;
        }
        let Some(id) = key.strip_prefix("abs_book:") else {
            return;
        };
        if self.abs.linked.as_ref() == Some(key)
            && (self.model.playback == PlaybackState::Playing || self.playback.is_held())
        {
            return;
        }
        let Some(b) = self.abs.index.books.iter().find(|b| b.id == id) else {
            return;
        };
        let (part, _) = resume(&b.tracks, b.position);
        let Some(track) = b.tracks.get(part) else {
            return;
        };
        let settings = &self.model.settings;
        let eq = settings.active_eq();
        let dsp = reborn_media::DspConfig {
            volume: 100,
            replay_gain: settings.replay_gain,
            eq_enabled: eq.is_some(),
            preamp_db: eq.as_ref().map_or(0.0, |(preamp, _)| *preamp),
            eq_bands: eq.map(|(_, bands)| bands).unwrap_or_default(),
            crossfade_ms: 0,
            speed: self.ui.shelf.settings.speed_for(key),
        };
        if self
            .playback
            .prepare_book(track, &settings.music_directory, &dsp)
        {
            self.abs.prepared_detail = Some(key.clone());
        }
    }

    fn start_abs(&mut self, d: Download) {
        let (part, pos) = resume(&d.tracks, d.position);
        let speed = self.ui.shelf.settings.speed_for(&d.book.key);
        let mut listening = Listening::new(&d.book, &d.tracks, speed);
        self.install_abs_chapters(&mut listening, d.chapters);
        let load_start = Instant::now();
        // Like Effect::PlayBook, register the asynchronous sink open so
        // poll_pending_reconfiguration hands this job to the decoder.
        let result = self.with_model_action(|rt| {
            rt.save_book();
            rt.model.replace_queue(d.tracks, part)?;
            rt.model.set_source(d.book.title, None);
            rt.model.position_ms = pos;
            rt.model.book = Some(listening);
            rt.paused_at = None;
            rt.load()
        });
        if result.is_err() {
            self.ui.flash("Cannot play book");
            self.dirty.mark_render();
            return;
        }
        self.abs.previous_speed =
            Some((d.book.key.clone(), reborn_core::books::speed_percent(speed)));
        self.abs.next_for = None;
        self.abs.linked = Some(d.book.key);
        self.refresh_abs_chapters();
        self.abs.last = None;
        self.art_held = None;
        self.art = false;
        self.art_owner = None;
        self.art_square.clear();
        self.ui.accent = 0;
        self.dirty.mark_render();
        self.abs.cover_owner = crate::runtime::art_owner_of(&self.model);
        if let Some(track) = self.model.current() {
            self.abs
                .browser
                .queue_now_cover(&self.root, track, self.model.generation);
        }
        self.log.emit(
            reborn_observability::Level::Info,
            "audio",
            "book_queued",
            "InnioShelf playback queued",
            None,
            json!({
                "generation":self.model.generation,
                "load_ms":load_start.elapsed().as_millis() as u64,
                "cover_queued":self.abs.cover_owner.is_some()
            }),
        );
        Ui::show_abs_playback(&mut self.model);
    }
    pub(crate) fn abs_transport(&mut self) {
        self.prepare_detail();
        if !self.abs.ready {
            return;
        }
        if let Some(bytes) = self.abs.browser.poll_now_cover(self.model.generation) {
            let owner = crate::runtime::art_owner_of(&self.model);
            if !self.art && owner.is_some() && self.abs.cover_owner == owner {
                self.ui.accent = reborn_ui::art::accent_from_rgba(&bytes);
                self.show_art(bytes, owner);
            }
        }
        let file = self.root.join("state/audiobookshelf.json");
        self.refresh_abs_chapters();
        if self.abs.queue.tick(
            &file,
            &self.abs.index.account,
            &self.model.settings.music_directory,
            &mut self.ui,
        ) {
            self.abs.meter = None;
        }
        self.abs_reading(&file);
        self.abs.streaming = self
            .model
            .book_part()
            .filter(|_| {
                self.model
                    .current()
                    .is_some_and(|t| t.source_id == stream::SOURCE)
            })
            .map(|(b, _)| b.key.clone());
        if self.abs.streaming.is_some() && self.model.playback == PlaybackState::Stopped {
            self.abs.streaming = None;
        }
        if self.abs.resetting.is_some() {
            self.finish_reset(&file);
            return;
        }
        if self.ui.abs_play.is_some() {
            self.log.emit(
                reborn_observability::Level::Info,
                "audio",
                "book_selected",
                "InnioShelf play requested",
                None,
                json!({}),
            );
        }
        self.abs_checkpoint(&file);
        if self.volume_tick(&file) {
            return;
        }
        if let Some(key) = self.ui.shelf.remove.take() {
            self.remove_download(&file, &key);
            return;
        }
        if let Some(id) = self.ui.abs_play.as_ref() {
            if let Some(i) = self.abs.index.books.iter().position(|b| &b.id == id) {
                let key = format!("abs_book:{id}");
                self.ui.abs_play = None;
                let requested = self.take_abs_jump(&key);
                if requested.is_none() && self.ui.shelf.extra.conflicts.contains_key(&key) {
                    Ui::innio_choose(&mut self.model, &key);
                    self.dirty.mark_render();
                    return;
                }
                let same = requested.is_none()
                    && self.abs.linked.as_ref() == Some(&key)
                    && self
                        .model
                        .book_part()
                        .is_some_and(|(book, _)| book.key == key)
                    && self.model.current().is_some_and(|t| {
                        t.source_id == "internal" || t.source_id.starts_with("uuid:")
                    });
                if same && (self.model.playback == PlaybackState::Playing || self.resume_in_place())
                {
                    Ui::show_abs_playback(&mut self.model);
                    return;
                }
                let b = &self.abs.index.books[i];
                let position = requested.unwrap_or_else(|| {
                    self.model
                        .book_part()
                        .filter(|(book, _)| book.key == key)
                        .and_then(|(book, part)| book.progress(part, self.model.position_ms))
                        .map_or(b.position, |(ms, _)| ms)
                });
                let (part, _) = resume(&b.tracks, position);
                // Restore checks the whole manifest. Only stat the part about to play.
                if b.tracks.get(part).is_some_and(|t| {
                    b.valid_files(
                        &self.model.settings.music_directory,
                        std::slice::from_ref(t),
                    )
                }) {
                    let mut d = b.open();
                    d.position = position;
                    self.start_abs(d);
                } else {
                    if b.on_sd() {
                        self.abs.index.unavailable.insert(b.id.clone());
                    } else {
                        self.abs.index.detach_progress(i);
                        self.abs.index.books.remove(i);
                    }
                    self.abs.index.show(&mut self.ui, self.abs.remote.as_ref());
                    self.ui.flash("Download incomplete");
                }
                return;
            }
        }
        if self.poll_reading_sync(&file) {
            return;
        }
        if self.abs.pending.is_some() {
            return;
        }
        if let Some(rx) = &self.abs.meter {
            if let Some(msg) = rx.try_iter().last() {
                self.ui.abs_status = msg;
                self.dirty.mark_render();
            }
        }
        if let Some(rx) = &self.abs.download {
            let result = match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return,
                Ok(r) => r,
                _ => Err("Download failed"),
            };
            let streaming = std::mem::take(&mut self.abs.opening);
            let automatic = std::mem::take(&mut self.abs.auto_running)
                | std::mem::take(&mut self.abs.queued_download);
            if !streaming {
                self.abs.queue.finish_current(result.is_ok());
            }
            self.abs.download = None;
            self.abs.meter = None;
            self.ui.abs_status.clear();
            self.ui.abs_busy = false;
            self.dirty.mark_render();
            match result {
                Err(transfer::STOPPED) => {
                    self.abs.jump = None;
                }
                Err(e) => {
                    self.abs.jump = None;
                    self.ui.flash(e);
                }
                Ok(mut d) => {
                    if let Some(position) = self.take_abs_jump(&d.book.key) {
                        d.position = position;
                    }
                    if streaming {
                        if self.model.screen == Screen::AbsDetail
                            && self.model.navigation.filter == d.book.key
                        {
                            self.start_abs(d);
                        }
                        return;
                    }
                    self.ui.shelf.settings.excluded.remove(&d.book.key);
                    self.ui.shelf.changed = true;
                    self.abs.index.add(&d);
                    self.abs.index.save(&file, &mut self.ui);
                    self.abs.index.show(&mut self.ui, self.abs.remote.as_ref());
                    if !automatic
                        && self.model.screen == Screen::AbsDetail
                        && self.model.navigation.filter == d.book.key
                    {
                        self.start_abs(d);
                    } else {
                        self.ui.flash("Book downloaded");
                    }
                }
            }
            return;
        }
        if let Some(key) = self.ui.shelf.reset.take() {
            self.begin_reset(&file, key);
            return;
        }
        if let Some(key) = self.ui.shelf.stream.take() {
            if self.ui.shelf.extra.conflicts.contains_key(&key) && self.abs.jump.is_none() {
                Ui::innio_choose(&mut self.model, &key);
                self.dirty.mark_render();
                return;
            }
            if self.model.screen != Screen::AbsDetail || self.model.navigation.filter != key {
                return;
            }
            let Some(id) = key
                .strip_prefix("abs_book:")
                .filter(|s| ident(s))
                .map(str::to_string)
            else {
                return;
            };
            let music = self.model.settings.music_directory.clone();
            let (tx, rx) = mpsc::channel();
            self.abs.download = Some(rx);
            self.abs.opening = true;
            self.ui.abs_busy = true;
            self.ui.abs_status = "Buffering…".into();
            self.dirty.mark_render();
            std::thread::spawn(move || {
                let _ = tx.send(session(&file, None).and_then(|(url, token, user)| {
                    fetch(&music, &id, &url, &token, &user, None, true)
                }));
            });
            return;
        }
        let manual = self.ui.abs_play.take();
        if manual.is_some() && self.abs.queue.paused() {
            self.ui.flash("Resume the download queue first");
            return;
        }
        let may_run = self.abs.online && self.abs.streaming.is_none() && !self.abs.queue.paused();
        let queued = if manual.is_none() && may_run {
            self.abs.queue.next()
        } else {
            None
        };
        let auto = manual.is_none() && queued.is_none();
        self.abs.queued_download = queued.is_some();
        if let Some(id) = manual
            .or(queued)
            .or_else(|| may_run.then(|| self.abs.next_auto(&self.ui)).flatten())
        {
            if self.abs.index.unavailable.contains(&id) {
                self.ui.flash("Insert original microSD");
                self.abs.queue.block(&id);
                return;
            }
            self.abs.queue.begin(&id, auto);
            self.abs.auto_running = auto;
            if auto {
                self.abs.attempted.insert(id.clone());
            }
            let (tx, rx) = mpsc::channel();
            self.abs.download = Some(rx);
            let (meter, updates) = mpsc::channel();
            self.abs.meter = Some(updates);
            self.ui.abs_status = "Connecting…".into();
            self.ui.abs_busy = true;
            self.dirty.mark_render();
            let music = self.model.settings.music_directory.clone();
            let choice = self.ui.shelf.settings.extra.location;
            std::thread::spawn(move || {
                let _ = tx.send(
                    volumes::target(&music, choice)
                        .and_then(|(root, _window)| download(&file, &root, &id, meter, auto)),
                );
            });
            return;
        }
        if !self.abs.online || self.abs.retry.is_some_and(|t| t.elapsed().as_secs() < 60) {
            return;
        }
        self.begin_reading_sync(&file);
    }
    fn abs_checkpoint(&mut self, file: &Path) {
        let Some((book, part)) = self.model.book_part() else {
            return;
        };
        if self.abs.linked.as_ref() != Some(&book.key) {
            return;
        }
        let speed = reborn_core::books::speed_percent(book.speed);
        if let Some((key, old)) = &self.abs.previous_speed {
            if key == &book.key && *old != speed && self.ui.shelf.settings.remember {
                self.ui
                    .shelf
                    .settings
                    .speeds
                    .insert(book.key.clone(), speed);
                self.ui.shelf.changed = true;
            }
        }
        if self
            .abs
            .previous_speed
            .as_ref()
            .is_none_or(|(k, v)| k != &book.key || *v != speed)
        {
            self.abs.previous_speed = Some((book.key.clone(), speed));
        }
        let Some(id) = book.key.strip_prefix("abs_book:").map(str::to_owned) else {
            return;
        };
        let Some((ms, total)) = book.progress(part, self.model.position_ms) else {
            return;
        };
        let paused = self.model.playback == PlaybackState::Paused;
        if !paused && self.model.playback != PlaybackState::Playing {
            return;
        }
        let prev = self.abs.last.as_ref();
        let due = prev.is_some_and(|(_, old, was)| {
            ms.abs_diff(*old) >= 30000
                || (*old == 0 && ms >= 1000)
                || (paused && !*was && ms != *old)
        });
        if prev.is_none() || due || (!paused && prev.is_some_and(|v| v.2)) {
            self.abs.last = Some((id.clone(), ms, paused));
        }
        if !due || total == 0 || ms == 0 {
            return;
        }

        self.ui.shelf.set_progress(&book.key, ms, ms >= total);
        self.abs.reading.advanced(&book.key, ms, &mut self.ui);
        if self.abs.streaming.is_some() {
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as u64);
            self.abs
                .index
                .pending_progress
                .insert(id.clone(), (ms, total, stamp));
            self.abs.index.save(file, &mut self.ui);
            self.abs.stream_progress = Some((id, ms, total, stamp));
            return;
        }
        if let Some(i) = self.abs.index.books.iter().position(|b| b.id == id) {
            let mut b = self.abs.index.books.remove(i);
            b.position = ms;
            b.continuing = ms < total;
            b.dirty = true;
            b.stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as u64);
            self.abs.index.books.insert(0, b);
            self.abs.index.save(file, &mut self.ui);
            self.abs.index.show(&mut self.ui, self.abs.remote.as_ref());
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn merges_six_libraries() {
        let (a, b) = shelves(|p| {
            Ok(if p.starts_with("/api/me/") {
                json!({"libraryItems":[{"id":"a","media":{"metadata":{"title":"Resume"}}}]})
            } else if p == "/api/libraries" {
                let libs = (1..=6).map(|i| json!({"mediaType":"book","id":i.to_string()}));
                json!({"libraries":libs.collect::<Vec<_>>()})
            } else {
                let id = p.split('/').nth(3).unwrap();
                let when = id.parse::<u64>().unwrap();
                json!({"results":[{"id":id,"addedAt":when,"media":{"metadata":{"title":id}}}]})
            })
        })
        .unwrap();
        assert_eq!(a[0].label, "Resume");
        assert_eq!(b.len(), 6);
        assert_eq!(b[0].label, "6");
        assert!(!safe_base("http://example.org"));
        assert!(!safe_base("https://user@example.org"));
    }

    #[test]
    fn multipart_resume() {
        let ts = [
            Track {
                duration_ms: 5000,
                ..Default::default()
            },
            Track {
                duration_ms: 3000,
                ..Default::default()
            },
        ];
        assert_eq!(resume(&ts, 5000), (1, 0));
        assert_eq!(resume(&ts, 6200), (1, 1200));
        assert_eq!(resume(&ts, 8000), (0, 0));
        assert!(!ident("../path"));
    }

    #[test]
    #[ignore = "requires the isolated HTTPS fixture"]
    fn fixture_round_trip() {
        let file = Path::new("/tmp/abs-session.json");
        let result = load(
            file,
            Some((
                "https://localhost:9443".into(),
                "reader".into(),
                "demo-secret".into(),
            )),
        )
        .unwrap();
        assert_eq!(result.0[0].label, "Sample");
        assert_eq!(result.1.len(), 6);
        let (meter, _updates) = mpsc::channel();
        let d = download(
            file,
            Path::new("/media/internal/music"),
            "123",
            meter,
            false,
        )
        .unwrap();
        assert!(d.tracks.iter().all(|t| t.size == 4));
        assert_eq!(d.position, 6200);
        assert_eq!(resume(&d.tracks, d.position), (1, 1200));
        assert_eq!(fs::read(&d.tracks[1].path).unwrap(), b"test");
        let music = Path::new("/media/internal/music");
        let mut ui = Ui::default();
        let mut index = Index::restore(file, music);
        index.add(&d);
        index.save(file, &mut ui);
        let root = Path::new("/tmp/abs-boot");
        fs::create_dir_all(root.join("state")).unwrap();
        let login = root.join("state/audiobookshelf.json");
        fs::copy(file, &login).unwrap();
        let mut later = d.tracks[0].clone();
        let folder = music.join("Audiobooks/Audiobookshelf/456");
        fs::create_dir_all(&folder).unwrap();
        later.path = folder.join("0001-1.mp3");
        later.title = "Later download".into();
        fs::write(&later.path, b"test").unwrap();
        index.books.insert(
            0,
            Saved {
                chapters: vec![],
                id: "456".into(),
                tracks: vec![later],
                position: 0,
                continuing: false,
                dirty: false,
                stamp: 0,
            },
        );
        index.save(&login, &mut ui);
        let mut m = AppModel::default();
        m.settings.music_directory = music.to_owned();
        m.replace_queue(d.tracks.clone(), 1).unwrap();
        m.book = Some(Listening::new(&d.book, &d.tracks, 1.));
        m.position_ms = 1200;
        m.playback = PlaybackState::Playing;
        let state = root.join("state/session.json");
        m.checkpoint(&state).unwrap();
        let mut restored = AppModel::restore(&state).unwrap();
        let mut client = Client::default();
        client.tick(root, &mut ui, &mut restored, &mut DirtyState::default());
        assert_eq!(restored.screen, Screen::Home);
        assert_eq!(restored.playback, PlaybackState::Paused);
        assert_eq!(restored.current().unwrap().path, d.tracks[1].path);
        assert_eq!(restored.position_ms, 1200);
        assert_eq!(client.linked.as_deref(), Some("abs_book:123"));
        assert!(client.pending.is_none());
        assert_eq!(ui.abs_downloads[0].key, "abs_book:456");
        assert_eq!(ui.abs_continue[0].key, "abs_book:123");
        let mut cached = Index::restore(file, music);
        cached.show(
            &mut ui,
            Some(&(vec![Item::new("Cloud", "abs_book:456")], vec![])),
        );
        assert_eq!(ui.abs_continue.len(), 2);
        ui.shelf.set_progress("abs_book:456", 0, true);
        cached.show(
            &mut ui,
            Some(&(vec![Item::new("Cloud", "abs_book:456")], vec![])),
        );
        assert_eq!(ui.abs_continue.len(), 1);
        assert_eq!(ui.abs_continue[0].key, "abs_book:123");
        cached.show(&mut ui, None);
        assert_eq!(ui.abs_continue, ui.abs_downloads);
        assert_eq!(ui.abs_continue.len(), 1);
        let local = cached.books[0].open();
        assert_eq!(resume(&local.tracks, local.position), (1, 1200));
        cached.books[0].continuing = false;
        cached.show(&mut ui, None);
        assert!(ui.abs_continue.is_empty());
        assert_eq!(ui.abs_downloads.len(), 1);
        cached.books[0].dirty = true;
        cached.detach_progress(0);
        cached.save(file, &mut ui);
        assert!(cached.books[0].valid_files(music, &local.tracks[1..]));
        fs::remove_file(&local.tracks[1].path).unwrap();
        assert!(!cached.books[0].valid_files(music, &local.tracks[1..]));
        assert!(cached.books[0].valid_files(music, &local.tracks[..1]));
        assert_eq!(Index::restore(file, music).pending_progress["123"].0, 6200);
        assert!(Index::restore(file, music).books.is_empty());
        let (url, token, _) = session(file, None).unwrap();
        request(
            &url,
            "/api/me/progress/123",
            &format!("Authorization: Bearer {token}"),
            Some(json!({"currentTime":7.5})),
        )
        .unwrap();
        assert!(!fs::read_to_string(file).unwrap().contains("demo-secret"));
    }

    #[test]
    fn auto_download_only_queues_missing_audio_after_refresh() {
        let mut ui = Ui::default();
        let mut client = Client::default();
        for (id, audio) in [("saved", true), ("ebook", false), ("new", true)] {
            let key = format!("abs_book:{id}");
            ui.abs_continue.push(Item::new(id, &key));
            ui.shelf.books.insert(
                key,
                reborn_ui::shelf::Entry {
                    audio,
                    ..Default::default()
                },
            );
        }
        client.index.books.push(Saved {
            chapters: vec![],
            id: "saved".into(),
            tracks: vec![],
            position: 100,
            continuing: true,
            dirty: false,
            stamp: 0,
        });
        client.remote = Some((ui.abs_continue.clone(), vec![]));
        ui.shelf.settings.auto_download = true;
        assert!(client.next_auto(&ui).is_none());
        client.online = true;
        assert_eq!(client.next_auto(&ui).as_deref(), Some("new"));
        client.streaming = Some("abs_book:new".into());
        assert!(client.next_auto(&ui).is_none());
        client.streaming = None;
        ui.shelf.settings.excluded.insert("abs_book:new".into());
        assert!(client.next_auto(&ui).is_none());
        ui.shelf.settings.excluded.clear();
        client.attempted.insert("new".into());
        assert!(client.next_auto(&ui).is_none());
        assert!(ui.abs_play.is_none());
    }
}
