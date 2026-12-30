use super::*;
use reborn_platform::storage;
use std::{io::Read, path::PathBuf, time::Duration};
pub(super) const SD: &str = "/media/sd";
const INTERNAL: &str = "/media/internal/music";
const CARD_ERR: &str = "Check microSD card";
const FOLDER: &str = "Audiobooks/Audiobookshelf";

pub(super) fn card(music: &Path, write: bool) -> Option<String> {
    let src = storage::sources(music)
        .into_iter()
        .find(|s| s.online && s.root == Path::new(SD) && s.id.starts_with("uuid:"))?;
    if write
        && !storage::mounts().iter().any(|m| {
            m.path == src.root && m.device == src.mount && m.options.split(',').any(|v| v == "rw")
        })
    {
        return None;
    }
    Some(src.id)
}
pub(super) fn writable() -> Result<String> {
    card(Path::new(INTERNAL), true).ok_or(CARD_ERR)
}
fn choose(music: &Path, pref: u8, ready: bool) -> Result<PathBuf> {
    match pref {
        1 => Ok(music.into()),
        _ if ready => Ok(SD.into()),
        2 => Err(CARD_ERR),
        _ => Ok(music.into()),
    }
}
pub(super) fn target(music: &Path, pref: u8) -> Result<(PathBuf, Option<window::Window>)> {
    let id = card(music, false);
    let root = choose(music, pref, id.is_some())?;
    if root != Path::new(SD) {
        return Ok((root, None));
    }
    match window::Window::open(&id.ok_or(CARD_ERR)?) {
        Ok(w) => Ok((root, Some(w))),
        Err("Card write denied") if pref == 0 => Ok((music.into(), None)),
        Err(e) => Err(e),
    }
}
pub(super) fn folder(root: &Path, id: &str) -> Result<PathBuf> {
    if !ident(id) || !root.canonicalize().is_ok_and(|v| v == root) {
        return Err("Check storage");
    }
    let mut dir = root.to_owned();
    for part in ["Audiobooks", "Audiobookshelf", id] {
        dir.push(part);
        if let Err(e) = fs::create_dir(&dir) {
            if e.kind() != std::io::ErrorKind::AlreadyExists {
                return Err("Cannot create folder");
            }
        }
        if !dir.symlink_metadata().is_ok_and(|s| s.is_dir()) {
            return Err("Check folder");
        }
    }
    Ok(dir)
}
impl Saved {
    pub(super) fn on_sd(&self) -> bool {
        self.tracks
            .first()
            .is_some_and(|t| t.source_id.starts_with("uuid:"))
    }
}
impl Index {
    pub(super) fn check_card(&mut self, music: &Path) {
        self.unavailable = self
            .books
            .iter()
            .filter(|b| b.on_sd() && !b.valid(music))
            .map(|b| b.id.clone())
            .collect();
    }
}
fn identical(a: &Path, b: &Path, size: u64) -> Result<()> {
    let mut first = fs::File::open(a).map_err(|_| "Source unavailable")?;
    let mut second = fs::File::open(b).map_err(|_| CARD_ERR)?;
    let mut left = size;
    let mut x = vec![0; 65536];
    let mut y = vec![0; 65536];
    while left > 0 {
        let n = left.min(x.len() as u64) as usize;
        first
            .read_exact(&mut x[..n])
            .map_err(|_| "Source changed")?;
        second.read_exact(&mut y[..n]).map_err(|_| CARD_ERR)?;
        if x[..n] != y[..n] {
            return Err("Copy differs");
        }
        left -= n as u64;
    }
    if first.read(&mut x).ok() != Some(0) || second.read(&mut y).ok() != Some(0) {
        return Err("Length changed");
    }
    Ok(())
}
fn copy_part(old: &Track, to: &Path) -> Result<()> {
    if let Ok(m) = to.symlink_metadata() {
        if !m.is_file() || m.len() != old.size {
            return Err("File conflict");
        }
        return identical(&old.path, to, old.size);
    }
    if !reborn_platform::free_bytes(to.parent().ok_or(CARD_ERR)?)
        .is_ok_and(|n| n >= old.size.saturating_add(256 * 1024 * 1024))
    {
        return Err("Card full");
    }
    let temp = to.with_file_name(format!(
        ".move-{}-{}.part",
        std::process::id(),
        old.filename
    ));
    let mut input = fs::File::open(&old.path).map_err(|_| "Check source file")?;
    let mut output = fs::File::create_new(&temp).map_err(|_| CARD_ERR)?;
    let result = (|| {
        if std::io::copy(&mut input, &mut output).map_err(|_| CARD_ERR)? != old.size {
            return Err("Source changed");
        }
        output.sync_all().map_err(|_| CARD_ERR)?;
        drop(output);
        identical(&old.path, &temp, old.size)?;
        if to.symlink_metadata().is_ok() {
            return Err("File conflict");
        }
        fs::rename(&temp, to).map_err(|_| CARD_ERR)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

struct Copied {
    id: String,
    tracks: Vec<Track>,
}
fn move_worker(
    expected: String,
    jobs: Vec<(String, Vec<Track>)>,
    tx: mpsc::Sender<Result<Copied>>,
) -> Result<()> {
    let _window = window::Window::open(&expected)?;
    let source = writable()?;
    if source != expected {
        return Err("Card changed");
    }
    for (id, mut tracks) in jobs {
        if writable()? != source {
            return Err(CARD_ERR);
        }
        let dir = folder(Path::new(SD), &id)?;
        for (i, t) in tracks.iter_mut().enumerate() {
            if t.source_id != "internal"
                || t.path.file_name() != Some(std::ffi::OsStr::new(&t.filename))
                || !t.filename.starts_with(&format!("{:04}-", i + 1))
                || t.path.parent() != Some(Path::new(INTERNAL).join(FOLDER).join(&id).as_path())
                || !t.path.canonicalize().is_ok_and(|v| v == t.path)
                || writable()? != source
            {
                return Err("Check source or card");
            }
            let dest = dir.join(&t.filename);
            copy_part(t, &dest)?;
            t.path = dest;
            t.source_id = source.clone();
        }
        fs::File::open(dir)
            .and_then(|f| f.sync_all())
            .map_err(|_| CARD_ERR)?;
        tx.send(Ok(Copied { id, tracks }))
            .map_err(|_| "Move stopped")?;
    }
    Ok(())
}

#[derive(Default)]
pub(super) struct Manager {
    last: Option<Instant>,
    card: Option<String>,
    worker: Option<mpsc::Receiver<Result<Copied>>>,
    total: usize,
    done: usize,
    kept: bool,
}
impl Manager {
    pub(super) fn busy(&self) -> bool {
        self.worker.is_some()
    }
}
impl crate::Runtime {
    fn finish_copy(&mut self, file: &Path, copy: Copied) -> Result<()> {
        let idx = &mut self.abs.index;
        let i = idx
            .books
            .iter()
            .position(|b| b.id == copy.id && !b.on_sd())
            .ok_or("Library changed")?;
        let music = &self.model.settings.music_directory;
        let saved = &idx.books[i];
        if !saved.valid(music) || saved.tracks.len() != copy.tracks.len() {
            return Err("Source changed");
        }
        let old = std::mem::replace(&mut idx.books[i].tracks, copy.tracks);
        let commit = (|| {
            if !idx.books[i].valid(music) {
                return Err(CARD_ERR);
            }
            let data = serde_json::to_vec(&idx).map_err(|_| "Cannot save index")?;
            reborn_core::atomic_write(&file.with_extension("downloads"), &data)
                .map_err(|_| "Cannot save index")
        })();
        if let Err(e) = commit {
            idx.books[i].tracks = old;
            return Err(e);
        }
        let target = &idx.books[i].tracks;
        let mut changed = false;
        for t in &mut self.model.queue {
            if let Some(i) = old.iter().position(|p| p.path == t.path) {
                *t = target[i].clone();
                changed = true;
            }
        }
        if let Some(b) = self.model.book.as_mut() {
            for p in &mut b.parts {
                if let Some(i) = old.iter().position(|t| t.path == *p) {
                    *p = target[i].path.clone();
                }
            }
        }
        self.abs.volumes.done += 1;
        self.abs.volumes.last = None;
        if changed {
            self.checkpoint();
        }
        if card(&self.model.settings.music_directory, false).as_ref()
            != self.abs.index.books[i].tracks.first().map(|t| &t.source_id)
        {
            self.abs.volumes.kept = true;
            return Err(CARD_ERR);
        }
        for t in old {
            if fs::remove_file(t.path).is_err() {
                self.abs.volumes.kept = true;
            }
        }
        Ok(())
    }
    pub(super) fn volume_tick(&mut self, file: &Path) -> bool {
        let manager = &mut self.abs.volumes;
        let music = &self.model.settings.music_directory;
        if manager
            .last
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(5))
        {
            manager.last = Some(Instant::now());
            let current = card(music, false);
            let free = if current.is_none() {
                "No card".into()
            } else if writable().is_err() && !storage::sd_protected() {
                "Read only".into()
            } else {
                reborn_platform::free_bytes(Path::new(SD))
                    .map(|b| format!("{:.1} GB free", b as f64 / 1073741824.))
                    .unwrap_or_else(|_| "Unavailable".into())
            };
            let x = &mut self.ui.shelf.extra;
            if current != manager.card || free != x.card_free {
                manager.card = current;
                x.card_free = free;
                self.abs.index.check_card(music);
                self.abs.index.show(&mut self.ui, self.abs.remote.as_ref());
                self.dirty.mark_render();
            }
        }
        if let Some(rx) = &manager.worker {
            let status = match rx.try_recv() {
                Ok(Ok(c)) => self.finish_copy(file, c),
                Ok(Err(e)) => Err(e),
                Err(mpsc::TryRecvError::Empty) => return true,
                Err(_) => Err(if manager.kept {
                    "Check original files"
                } else if manager.done == manager.total {
                    "Move complete"
                } else {
                    "Move interrupted"
                }),
            };
            let m = &mut self.abs.volumes;
            if let Err(msg) = status {
                m.worker = None;
                self.ui.abs_busy = false;
                self.ui.shelf.extra.moving = String::new();
                self.ui.flash(msg);
            } else {
                self.ui.shelf.extra.moving = format!("{}/{}", m.done, m.total);
            }
            self.dirty.mark_render();
            return true;
        }
        if !std::mem::take(&mut self.ui.shelf.extra.move_requested) {
            return false;
        }
        if self.abs.download.is_some()
            || self.abs.pending.is_some()
            || self.abs.resetting.is_some()
            || self.abs.sync.is_some()
            || self.ui.abs_busy
        {
            self.ui.flash("Wait for current task");
            return false;
        }
        let Some(expected) = card(music, false) else {
            self.ui.flash(CARD_ERR);
            return true;
        };
        let jobs: Vec<_> = self
            .abs
            .index
            .books
            .iter()
            .filter(|b| !b.on_sd())
            .map(|b| (b.id.clone(), b.tracks.clone()))
            .collect();
        if jobs.is_empty() {
            self.ui.flash("No internal books");
            return true;
        }
        if self.model.playback == PlaybackState::Playing {
            self.pause();
            self.abs_checkpoint(file);
        }
        self.playback.cancel_preload();
        self.abs.prepared_detail = None;
        let (tx, rx) = mpsc::channel();
        self.abs.volumes = Manager {
            worker: Some(rx),
            total: jobs.len(),
            ..Default::default()
        };
        self.ui.shelf.extra.moving = format!("0/{}", jobs.len());
        self.ui.abs_busy = true;
        self.dirty.mark_render();
        std::thread::spawn(move || {
            if let Err(e) = move_worker(expected, jobs, tx.clone()) {
                let _ = tx.send(Err(e));
            }
        });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn default_card_fallback_and_manual() {
        let m = Path::new(INTERNAL);
        let settings: reborn_ui::innio::Options =
            serde_json::from_str(r#"{"skip_forward":45}"#).unwrap();
        assert_eq!(settings.skip_forward, 45);
        assert_eq!(choose(m, settings.location, true).unwrap(), Path::new(SD));
        assert_eq!(choose(m, settings.location, false).unwrap(), m);
        assert_eq!(choose(m, 1, true).unwrap(), m);
        assert!(choose(m, 2, false).is_err());
    }
    #[test]
    fn interrupted_move_can_resume_without_overwriting_different_audio() {
        let root = std::env::temp_dir().join(format!("move-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let track = Track {
            path: root.join("original"),
            size: 100000,
            filename: "0001-test.mp3".into(),
            ..Default::default()
        };
        let to = folder(&root, "abc").unwrap().join(&track.filename);
        fs::write(&track.path, vec![7; 100000]).unwrap();
        copy_part(&track, &to).unwrap();
        copy_part(&track, &to).unwrap();
        fs::write(&to, vec![8; 100000]).unwrap();
        assert!(copy_part(&track, &to).is_err());
        assert_eq!(fs::read(&to).unwrap()[0], 8);
        assert_eq!(fs::read(&track.path).unwrap()[0], 7);
        fs::remove_file(&to).unwrap();
        fs::write(&track.path, b"truncated").unwrap();
        assert!(copy_part(&track, &to).is_err());
        assert!(!to.exists());
        assert!(track.path.exists());
        assert!(folder(&root, "../bad").is_err());
        std::os::unix::fs::symlink(&root, root.join(FOLDER).join("link")).unwrap();
        assert!(folder(&root, "link").is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
