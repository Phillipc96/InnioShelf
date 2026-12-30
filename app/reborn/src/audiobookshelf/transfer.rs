//! One persistent queue per server/account. A partial stays hidden from the
//! music scanner and from the download index until the whole response checks.
use super::{ident, route, safe_base, stream, Result, Ui};
use reborn_ui::WifiStatus;
use std::{
    fs,
    io::{BufRead, BufReader, Read, Seek, SeekFrom, Write},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

pub(super) const STOPPED: &str = "Transfer stopped";
const LIMIT: usize = 250;
const RESERVE: u64 = 256 * 1024 * 1024;

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Saved {
    owner: String,
    ids: Vec<String>,
    paused: bool,
}

#[derive(Default)]
pub(super) struct Queue {
    account: String,
    saved: Saved,
    path: PathBuf,
    music: PathBuf,
    current: Option<String>,
    cancel: bool,
    suspended: bool,
    changed: bool,
    space_checked: Option<Instant>,
}

impl Queue {
    fn restore(file: &Path, account: &str, music: &Path) -> Self {
        let owner = stream::scope(account);
        let path = file.with_extension(format!("{owner}.queue"));
        let mut saved: Saved = fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .filter(|s: &Saved| s.owner == owner)
            .unwrap_or_else(|| Saved {
                owner,
                ..Default::default()
            });
        let mut seen = std::collections::HashSet::new();
        saved.ids.retain(|id| ident(id) && seen.insert(id.clone()));
        saved.ids.truncate(LIMIT);
        Self {
            account: account.to_owned(),
            saved,
            path,
            music: music.to_path_buf(),
            changed: true,
            ..Default::default()
        }
    }

    // All writes are infrequent user/queue changes. The per-file byte position
    // is recovered directly from the .part file; no per-chunk metadata writes.
    fn save(&mut self) {
        self.changed = true;
        if let Ok(data) = serde_json::to_vec(&self.saved) {
            if reborn_core::atomic_write(&self.path, &data).is_ok() {
                return;
            }
        }
        self.save_failed();
    }

    fn save_failed(&mut self) {
        self.saved.paused = true;
        self.suspended = true;
    }

    pub(super) fn enqueue(&mut self, id: &str) -> bool {
        let id = id.strip_prefix("abs_book:").unwrap_or(id);
        if self.saved.ids.len() >= LIMIT || !ident(id) || self.saved.ids.iter().any(|q| q == id) {
            return false;
        }
        self.saved.ids.push(id.to_owned());
        self.save();
        true
    }

    pub(super) fn paused(&self) -> bool {
        self.saved.paused
    }

    pub(super) fn next(&self) -> Option<String> {
        if self.paused() || self.current.is_some() {
            return None;
        }
        self.saved.ids.first().cloned()
    }

    pub(super) fn begin(&mut self, id: &str, automatic: bool) {
        self.cancel = false;
        self.suspended = false;
        self.current = Some(id.to_owned());
        if !automatic {
            self.enqueue(id);
        }
        self.changed = true;
    }

    pub(super) fn finish_current(&mut self, success: bool) {
        let Some(id) = self.current.take() else {
            return;
        };
        if self.cancel {
            self.discard_partial(&id);
        }
        if success || self.cancel {
            self.saved.ids.retain(|q| q != &id);
        } else if !self.suspended && self.saved.ids.contains(&id) {
            // Retries ran out. Keep the user's place in the queue until Resume.
            self.saved.paused = true;
        }
        self.cancel = false;
        self.suspended = false;
        self.space_checked = None;
        self.save();
    }

    pub(super) fn block(&mut self, id: &str) {
        if self.saved.ids.iter().any(|s| s == id) {
            self.saved.paused = true;
            self.save();
        }
    }
    fn discard_partial(&self, id: &str) {
        self.clear_partial(id, &self.music);
        if !ident(id)
            || !Path::new(super::volumes::SD)
                .join("Audiobooks/Audiobookshelf")
                .join(id)
                .is_dir()
        {
            return;
        }
        if let Some(_window) = super::volumes::card(&self.music, false)
            .and_then(|id| super::window::Window::open(&id).ok())
        {
            self.clear_partial(id, Path::new(super::volumes::SD));
        }
    }
    fn clear_partial(&self, id: &str, root: &Path) {
        if !ident(id) || self.music != Path::new("/media/internal/music") {
            return;
        }
        let dir = root.join("Audiobooks/Audiobookshelf").join(id);
        if !dir.canonicalize().is_ok_and(|p| p == dir) {
            return;
        }
        let prefix = format!(".innio-{}-", self.saved.owner);
        for e in fs::read_dir(&dir).into_iter().flatten().flatten() {
            let name = e.file_name();
            let name = name.to_string_lossy();
            if name.starts_with(&prefix)
                && name.ends_with(".part")
                && e.file_type().is_ok_and(|t| t.is_file())
            {
                let _ = fs::remove_file(e.path());
            }
        }
    }

    fn action(&mut self, action: &str, key: &str, ui: &mut Ui) {
        match action {
            "pause" | "resume" => {
                self.saved.paused = action == "pause";
                self.save();
                return;
            }
            _ => {}
        }
        let Some(id) = key.strip_prefix("abs_book:").filter(|v| ident(v)) else {
            return;
        };
        match action {
            "add" if !ui.abs_downloads.iter().any(|item| item.key == key) => {
                if self.enqueue(id) {
                    ui.flash("Download queued");
                } else if self.saved.ids.len() >= LIMIT {
                    ui.flash("Download queue full");
                } else {
                    ui.flash("Already queued");
                }
            }
            "cancel" => {
                self.saved.ids.retain(|q| q != id);
                if self.current.as_deref() == Some(id) {
                    self.cancel = true;
                } else {
                    self.discard_partial(id);
                }
                ui.shelf.settings.excluded.insert(key.to_owned());
                ui.shelf.changed = true;
                self.save();
                ui.flash("Download cancelled");
            }
            _ => {}
        }
    }

    /// Returns true when the caller must drop the progress receiver to stop
    /// the current network worker. Reconnection resumes only non-paused jobs.
    pub(super) fn tick(&mut self, file: &Path, account: &str, music: &Path, ui: &mut Ui) -> bool {
        let mut stop = false;
        if self.path.as_os_str().is_empty() || self.account != account || self.music != music {
            stop = self.current.is_some();
            *self = Self::restore(file, account, music);
            if stop {
                ui.shelf.extra.transfer_action = None;
            }
        }
        if let Some((action, key)) = ui.shelf.extra.transfer_action.take() {
            self.action(&action, &key, ui);
        }
        let offline = !matches!(
            ui.wifi.status,
            WifiStatus::Connected(_) | WifiStatus::NoInternet(_)
        );
        if self.current.is_some() && (offline || self.cancel || self.paused()) {
            self.suspended = true;
            stop = true;
        }
        if self
            .space_checked
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(30))
        {
            self.space_checked = Some(Instant::now());
            ui.shelf.extra.internal_free = reborn_platform::free_bytes(music)
                .ok()
                .map(|bytes| format!("{:.1} GB free", bytes as f64 / 1073741824.))
                .unwrap_or_default();
        }
        let x = &mut ui.shelf.extra;
        x.free_space = match ui.shelf.settings.extra.location {
            1 => &x.internal_free,
            2 => &x.card_free,
            _ if x.card_free.ends_with("free") => &x.card_free,
            _ => &x.internal_free,
        }
        .clone();
        if self.changed {
            let before = self.saved.ids.len();
            self.saved.ids.retain(|q| {
                !ui.abs_downloads
                    .iter()
                    .any(|row| row.key.strip_prefix("abs_book:") == Some(q.as_str()))
            });
            if self.saved.ids.len() != before {
                self.save();
            }
            if self.suspended && self.paused() && !self.cancel && self.current.is_none() {
                ui.flash("Cannot save download queue");
            }
            ui.shelf.extra.queue_paused = self.paused();
            ui.shelf.extra.queued = self
                .saved
                .ids
                .iter()
                .map(|id| format!("abs_book:{id}"))
                .collect();
            ui.shelf.extra.active_download =
                self.current.as_ref().map(|id| format!("abs_book:{id}"));
            ui.shelf.invalidate();
            self.changed = false;
        }
        stop
    }
}

/// The trusted fields of one download. Never put access credentials in a
/// filename, URL, subprocess argument, saved queue or status message.
pub(super) struct Part<'a> {
    pub(super) path: &'a Path,
    pub(super) url: &'a str,
    pub(super) auth: &'a str,
    pub(super) owner: &'a str,
    pub(super) item: &'a str,
    pub(super) ino: &'a str,
    pub(super) size: u64,
    pub(super) revision: &'a str,
    pub(super) completed: u64,
    pub(super) total: u64,
    pub(super) meter: &'a mpsc::Sender<String>,
}

const RETRY: &str = "Transfer interrupted";
const SPACE: &str = "Check free space";
const RANGE: &str = "Invalid server range";
const CONFLICT: &str = "File conflict";
const CHANGED: &str = "Book changed on server";

impl Part<'_> {
    fn temporary(&self) -> Result<PathBuf> {
        let dir = self.path.parent().ok_or(CONFLICT)?;
        let key = stream::scope(&format!(
            "{}\n{}\n{}\n{}",
            self.item, self.ino, self.size, self.revision
        ));
        Ok(dir.join(format!(".innio-{}-{key}.part", self.owner)))
    }

    pub(super) fn save(&self) -> Result<()> {
        if !safe_base(self.url)
            || !ident(self.item)
            || !ident(self.ino)
            || !ident(self.owner)
            || self.auth.contains(['\r', '\n'])
            || self.size == 0
        {
            return Err("Invalid book request");
        }
        let dir = self.path.parent().ok_or(CONFLICT)?;
        let tmp = self.temporary()?;
        if self.path.symlink_metadata().is_ok() {
            return Err(CONFLICT);
        }
        let mut out = resume_file(&tmp)?;
        for attempt in 0..4 {
            let existing = out.metadata().map_err(|_| SPACE)?.len();
            if existing > self.size {
                return Err(CONFLICT);
            }
            let remaining = self
                .total
                .saturating_sub(self.completed)
                .saturating_sub(existing);
            self.update(format!(
                "{}%  {:.1} MB",
                self.completed.saturating_add(existing).saturating_mul(100) / self.total.max(1),
                self.total as f64 / 1048576.
            ))?;
            if !reborn_platform::free_bytes(dir)
                .is_ok_and(|n| n >= remaining.saturating_add(RESERVE))
            {
                return Err("Not enough free space");
            }

            if attempt > 0 {
                self.update(format!("Retry {attempt}/3"))?;
                std::thread::sleep(Duration::from_millis(300 * attempt));
            }
            match self.attempt(&mut out, existing) {
                Ok(()) => {
                    if out.metadata().map_err(|_| SPACE)?.len() != self.size {
                        return Err(RETRY);
                    }
                    out.sync_all().map_err(|_| SPACE)?;
                    self.update(format!(
                        "{}%  Saving…",
                        self.completed.saturating_add(self.size).saturating_mul(100)
                            / self.total.max(1)
                    ))?;
                    if self.path.symlink_metadata().is_ok() {
                        return Err(CONFLICT);
                    }
                    return fs::rename(&tmp, self.path).map_err(|_| "Cannot save book");
                }
                Err(CHANGED) if attempt == 0 => {
                    out.set_len(0).map_err(|_| SPACE)?;
                }
                Err(RETRY) if attempt < 3 => {}
                Err(e) => return Err(e),
            }
        }
        Err(RETRY)
    }

    fn update(&self, text: String) -> Result<()> {
        self.meter.send(text).map_err(|_| STOPPED)
    }

    fn attempt(&self, out: &mut fs::File, existing: u64) -> Result<()> {
        // Check a short overlap before appending. This also handles servers
        // without a strong validator. Metadata changes get a fresh filename.
        let from = existing.saturating_sub(16 * 1024);
        let (mut cmd, home) = route::command(self.url);
        if existing > 0 {
            cmd.args(["--range", &format!("{from}-{}", self.size - 1)]);
        }
        let mut child = cmd
            .args([
                "--speed-limit",
                "1024",
                "--speed-time",
                "15",
                "--max-time",
                "3600",
                "--max-filesize",
                &self.size.to_string(),
                "--suppress-connect-headers",
                "-D",
                "-",
                "-H",
                "@-",
                "--url",
                &format!("{}/api/items/{}/file/{}", self.url, self.item, self.ino),
            ])
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|_| "Download failed")?;
        let _ = child.stdin.take().map(|mut s| writeln!(s, "{}", self.auth));
        let pipe = child.stdout.take().ok_or(RETRY)?;
        let bytes = AtomicU64::new(existing);
        let start = Instant::now();
        let result = std::thread::scope(|s| {
            let read = s.spawn(|| receive(pipe, out, existing, from, self.size, &bytes));
            let mut update = Instant::now();
            while !read.is_finished() {
                std::thread::sleep(Duration::from_millis(50));
                if update.elapsed() >= Duration::from_millis(350) {
                    let now = bytes.load(Ordering::Relaxed);
                    let status =
                        progress(self.completed, now, self.total, existing, start.elapsed());
                    if self.update(status).is_err() {
                        let _ = child.kill();
                        let _ = read.join();
                        return Err(STOPPED);
                    }
                    update = Instant::now();
                }
            }
            read.join().unwrap_or(Err(RETRY))
        });
        if result.is_err() {
            let _ = child.kill();
        }
        let status = child.wait().map_err(|_| RETRY)?;
        if result == Err(STOPPED) {
            return result;
        }
        if !status.success() || result == Err(RETRY) {
            if home && matches!(status.code(), Some(5 | 6 | 7 | 28 | 35 | 51 | 60)) {
                route::failed(self.url);
            }
            match status.code() {
                Some(22) if result != Err(RETRY) => return Err("Server rejected file"),
                Some(63) => return Err("File larger than expected"),
                _ => {}
            }
        }
        result?;
        if !status.success() {
            return Err(RETRY);
        }
        Ok(())
    }
}

fn resume_file(path: &Path) -> Result<fs::File> {
    match path.symlink_metadata() {
        Ok(meta) => {
            if !meta.is_file() || meta.nlink() != 1 {
                return Err(CONFLICT);
            }
            let file = fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(path)
                .map_err(|_| SPACE)?;
            let opened = file.metadata().map_err(|_| SPACE)?;
            if meta.dev() != opened.dev() || meta.ino() != opened.ino() || opened.nlink() != 1 {
                return Err(CONFLICT);
            }
            Ok(file)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|_| SPACE),
        _ => Err(CONFLICT),
    }
}

fn progress(completed: u64, count: u64, total: u64, initial: u64, elapsed: Duration) -> String {
    let done = completed.saturating_add(count);
    let pct = done.saturating_mul(100) / total.max(1);
    let rate = count.saturating_sub(initial) as f64 / elapsed.as_secs_f64().max(0.1);
    if rate < 1.0 {
        return format!("{pct}%  Connecting…");
    }
    let minutes = (total.saturating_sub(done) as f64 / rate / 60.).ceil() as u64;
    format!("{pct}%  {:.2} MB/s  {minutes}m", rate / 1048576.)
}

// Headers share a pipe with the body. Cap all header parsing before trusting
// the range, and never write an error page to a partially downloaded file.
fn response_start(input: &mut impl BufRead, from: u64, total: u64) -> Result<u64> {
    let mut head = Vec::new();
    loop {
        let n = (&mut *input)
            .take(32768 - head.len() as u64)
            .read_until(b'\n', &mut head)
            .map_err(|_| RETRY)?;
        if n == 0 {
            return Err(RETRY);
        }
        if head.ends_with(b"\r\n\r\n") {
            break;
        }
        if head.len() >= 32768 {
            return Err(RANGE);
        }
    }
    let headers = String::from_utf8_lossy(&head);
    let mut lines = headers.lines();
    let status = lines
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .ok_or(RETRY)?;
    let mut length = None;
    let mut range = None;
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        if name.eq_ignore_ascii_case("content-range") {
            if range.replace(value).is_some() {
                return Err(RANGE);
            }
        } else if name.eq_ignore_ascii_case("content-length") {
            let n = value.parse::<u64>().map_err(|_| RANGE)?;
            if length.replace(n).is_some() {
                return Err(RANGE);
            }
        } else if name.eq_ignore_ascii_case("content-type") {
            let mime = value.to_ascii_lowercase();
            if mime.starts_with("text/") || mime.starts_with("application/json") {
                return Err("Server sent no audio");
            }
        }
    }
    let start = match status {
        "200" if range.is_none() => 0,
        "206"
            if range.is_some_and(|r| {
                r.eq_ignore_ascii_case(&format!("bytes {from}-{}/{total}", total - 1))
            }) =>
        {
            from
        }
        "429" | "500" | "502" | "503" | "504" => return Err(RETRY),
        _ => return Err(RANGE),
    };
    if length.is_some_and(|n| n != total - start) {
        return Err("File size mismatch");
    }
    Ok(start)
}

fn receive(
    reader: impl Read,
    file: &mut fs::File,
    existing: u64,
    from: u64,
    size: u64,
    count: &AtomicU64,
) -> Result<()> {
    let mut input = BufReader::new(reader);
    let start = response_start(&mut input, from, size)?;
    let mut buf = [0u8; 32768];
    // If Range was ignored, compare the complete prefix while streaming it
    // from the server. A changed file is never spliced into the old audio.
    file.seek(SeekFrom::Start(start)).map_err(|_| SPACE)?;
    let mut pos = start;
    let mut check = [0u8; 16384];
    while pos < existing {
        let n = (existing - pos).min(check.len() as u64) as usize;
        file.read_exact(&mut check[..n]).map_err(|_| SPACE)?;
        input.read_exact(&mut buf[..n]).map_err(|_| RETRY)?;
        if check[..n] != buf[..n] {
            return Err(CHANGED);
        }
        pos += n as u64;
    }
    while pos < size {
        let n = (size - pos).min(buf.len() as u64) as usize;
        let n = input.read(&mut buf[..n]).map_err(|_| RETRY)?;
        if n == 0 {
            return Err(RETRY);
        }
        file.write_all(&buf[..n]).map_err(|_| SPACE)?;
        pos += n as u64;
        count.store(pos, Ordering::Relaxed);
    }
    if input.read(&mut buf[..1]).map_err(|_| RETRY)? != 0 {
        return Err(RANGE);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("innio-{name}-{}", std::process::id()));
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn partial_integrity_and_ignored_ranges() {
        let dir = temp("resume");
        let p = dir.join("part");
        fs::write(&p, b"abcde").unwrap();
        let mut f = resume_file(&p).unwrap();
        let count = AtomicU64::new(5);
        let wrong = b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 3-7/10\r\n\r\ndefgh";
        assert_eq!(receive(&wrong[..], &mut f, 5, 3, 8, &count), Err(RANGE));
        let new = b"HTTP/2 206\r\nContent-Range: bytes 3-7/8\r\n\r\nxxfgh";
        assert_eq!(receive(&new[..], &mut f, 5, 3, 8, &count), Err(CHANGED));
        assert_eq!(fs::read(&p).unwrap(), b"abcde");
        let short = b"HTTP/2 206\r\nContent-Range: bytes 3-7/8\r\n\r\ndef";
        assert_eq!(receive(&short[..], &mut f, 5, 3, 8, &count), Err(RETRY));
        assert_eq!(count.load(Ordering::Relaxed), 6);
        let full = b"HTTP/1.1 200 OK\r\nContent-Length: 8\r\n\r\nabcdefgh";
        receive(&full[..], &mut f, 6, 3, 8, &count).unwrap();
        assert_eq!(fs::read(&p).unwrap(), b"abcdefgh");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn never_append_into_symlinks_or_shared_files() {
        let dir = temp("links");
        let p = dir.join("part");
        let other = dir.join("unrelated");
        fs::write(&other, b"abc").unwrap();
        std::os::unix::fs::symlink(&other, &p).unwrap();
        assert!(resume_file(&p).is_err());
        fs::remove_file(&p).unwrap();
        fs::hard_link(&other, &p).unwrap();
        assert!(resume_file(&p).is_err());
        assert_eq!(fs::read(&other).unwrap(), b"abc");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn queue_pause_cancel_and_reboot_stay_in_their_account() {
        let dir = temp("queue");
        let file = dir.join("session.json");
        let mut ui = Ui::default();
        ui.wifi.status = WifiStatus::Connected("Home".to_owned());
        let owner = "https://books.example\nreader";
        let mut q = Queue::default();
        q.tick(&file, owner, &dir, &mut ui);
        assert!(q.enqueue("a"));
        assert!(!q.enqueue("a"));
        assert!(!q.enqueue("../a"));
        assert!(q.enqueue("abs_book:b"));
        q.begin("a", false);
        ui.shelf.extra.transfer_action = Some(("pause".into(), "".into()));
        assert!(q.tick(&file, owner, &dir, &mut ui));
        assert_eq!(
            ui.shelf.extra.active_download.as_deref(),
            Some("abs_book:a")
        );
        q.finish_current(false);
        let mut q = Queue::restore(&file, owner, &dir);
        assert!(q.paused());
        assert!(q.next().is_none());
        assert!(Queue::restore(&file, "different", &dir).next().is_none());
        ui.shelf.extra.transfer_action = Some(("resume".into(), "".into()));
        assert!(!q.tick(&file, owner, &dir, &mut ui));
        assert_eq!(q.next().as_deref(), Some("a"));
        q.begin("a", false);
        ui.wifi.status = WifiStatus::Disconnected;
        assert!(q.tick(&file, owner, &dir, &mut ui));
        q.finish_current(false);
        assert!(!q.paused());
        assert_eq!(q.next().as_deref(), Some("a"));
        ui.wifi.status = WifiStatus::Connected("Home".into());
        q.begin("a", false);
        ui.shelf.extra.transfer_action = Some(("cancel".into(), "abs_book:a".into()));
        assert!(q.tick(&file, owner, &dir, &mut ui));
        q.finish_current(false);
        assert_eq!(q.next().as_deref(), Some("b"));
        q.begin("b", false);
        q.finish_current(true);
        assert!(Queue::restore(&file, owner, &dir).next().is_none());
        assert!(ui.shelf.settings.excluded.contains("abs_book:a"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    #[ignore = "requires isolated HTTPS transfer fixture"]
    fn fixture_resume_interruption() {
        let dir = temp("network");
        let p = dir.join("sample.m4b");
        let (meter, _rx) = mpsc::channel();
        let test = Part {
            path: &p,
            url: "https://localhost:9446",
            auth: "Authorization: Bearer dummy",
            owner: "reader",
            item: "range",
            ino: "sample",
            size: 320 * 1024,
            revision: "0",
            completed: 0,
            total: 320 * 1024,
            meter: &meter,
        };
        let wifi = WifiStatus::Connected("Home".to_owned());
        // Port 9446 does not exist. The LAN override must work without
        // changing the identity of the original server in the HTTPS request.
        assert!(route::update(
            "https://localhost:9446\nreader",
            &wifi,
            "Home",
            "https://127.0.0.1:9444"
        ));
        test.save().unwrap();
        let bytes: Vec<u8> = (0..320 * 1024).map(|v| (v % 251) as u8).collect();
        assert_eq!(fs::read(&p).unwrap(), bytes);
        assert!(!test.temporary().unwrap().exists());
        // A failed home address still permits a public fallback on the
        // requested origin. No credential or authentication fixture required.
        assert!(route::update(
            "https://localhost:9444\nreader",
            &wifi,
            "Home",
            "https://127.0.0.1:9446"
        ));
        let data = route::capture("https://localhost:9444", true, b"", 100, |command| {
            command.args(["--max-time", "2", "--url", "https://localhost:9444/health"]);
        })
        .unwrap();
        assert_eq!(data, b"ok");
        // A dead LAN listener can accept TCP then time out during TLS.
        // The POST has not left the player, and can safely fall back.
        assert!(route::update(
            "https://localhost:9444\nreader",
            &wifi,
            "Home",
            "https://127.0.0.1:9445"
        ));
        let data = route::capture("https://localhost:9444", false, b"", 100, |command| {
            command.args([
                "--max-time",
                "2.5",
                "--request",
                "POST",
                "--url",
                "https://localhost:9444/health",
            ]);
        })
        .unwrap();
        assert_eq!(data, b"ok");
        route::update("", &WifiStatus::Disconnected, "", "");
        fs::remove_dir_all(dir).unwrap();
    }
}

// Probe the same authenticated endpoint as the download. A range response
// reports the entire file size after the slash, not the length of the probe.
pub(super) fn served_size(url: &str, auth: &str, id: &str, ino: &str) -> Option<u64> {
    if !safe_base(url) || !ident(id) || !ident(ino) || auth.contains(['\r', '\n']) {
        return None;
    }
    let path = format!("{url}/api/items/{id}/file/{ino}");
    let headers = route::capture(url, true, format!("{auth}\n").as_bytes(), 32768, |c| {
        c.args([
            "--max-time",
            "6",
            "--head",
            "--suppress-connect-headers",
            "-H",
            "@-",
            "--url",
            &path,
        ]);
    })
    .ok();
    if let Some(size) = headers.as_deref().and_then(length_of) {
        return Some(size);
    }
    let headers = route::capture(url, true, format!("{auth}\n").as_bytes(), 32768, |c| {
        c.args([
            "--max-time",
            "6",
            "--range",
            "0-0",
            "--max-filesize",
            "1",
            "--suppress-connect-headers",
            "-D",
            "-",
            "-H",
            "@-",
            "--url",
            &path,
        ]);
    })
    .ok()?;
    let end = headers.windows(4).position(|v| v == b"\r\n\r\n")?;
    length_of(&headers[..end])
}
fn length_of(bytes: &[u8]) -> Option<u64> {
    let mut lines = std::str::from_utf8(bytes).ok()?.lines();
    let status = lines.next()?.split_whitespace().nth(1)?;
    let mut length = None;
    let mut range = None;
    for line in lines.take_while(|s| !s.is_empty()) {
        let (k, v) = line.split_once(':')?;
        let v = v.trim();
        match k.to_ascii_lowercase().as_str() {
            "content-type"
                if !v.to_ascii_lowercase().starts_with("audio/")
                    && !v
                        .to_ascii_lowercase()
                        .starts_with("application/octet-stream")
                    && !v.to_ascii_lowercase().starts_with("video/mp4") =>
            {
                return None
            }
            "transfer-encoding" => return None,
            "content-encoding" if !v.eq_ignore_ascii_case("identity") => return None,
            "content-length" => {
                if length.replace(v.parse::<u64>().ok()?).is_some() {
                    return None;
                }
            }
            "content-range" if range.replace(v).is_some() => return None,
            _ => {}
        }
    }
    match (status, range, length) {
        ("200", None, Some(n)) if n > 0 => Some(n),
        ("206", Some(v), Some(1)) => v
            .strip_prefix("bytes 0-0/")?
            .parse()
            .ok()
            .filter(|n| *n > 0),
        _ => None,
    }
}
#[cfg(test)]
mod length_tests {
    use super::*;
    #[test]
    fn strict_file_size() {
        assert_eq!(
            length_of(
                b"HTTP/2 200\r\nContent-Length: 34274505\r\nContent-Type: audio/mpeg\r\n\r\n"
            ),
            Some(34274505)
        );
        for h in [
            "Content-Length: 0",
            "Content-Length: 4\r\nContent-Length: 5",
            "Content-Length: 12\r\nContent-Type: text/html",
            "Content-Encoding: gzip\r\nContent-Length: 12",
            "Transfer-Encoding: chunked",
        ] {
            assert_eq!(
                length_of(format!("HTTP/1.1 200 OK\r\n{h}\r\n\r\n").as_bytes()),
                None
            );
        }
    }
}
