//! A song's cover: which picture it is and where it lies. One rule for every screen: the cover
//! worker (`artwork`) asks it for list thumbnails, Cover Flow's centre and Now Playing alike.
use reborn_core::Track;
use reborn_media::{external_artwork, folder_artwork_candidates, Cancel, MediaFile};
use reborn_platform::storage::{pin_track, PinnedTrack};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Key {
    pub source: String,
    pub id: i64,
    path: PathBuf,
    size: u64,
    mtime: i64,
    mount: Option<u64>,
    embedded: bool,
    /// Its own picture before the folder's, which is not this album's (`Track::shared_folder`).
    own_first: bool,
    music: PathBuf,
}
impl Key {
    pub fn new(track: &Track, mount: Option<u64>, music: &Path) -> Self {
        Self {
            source: track.source_id.clone(),
            id: track.id,
            path: track.path.clone(),
            size: track.size,
            mtime: track.mtime,
            mount,
            embedded: track.artwork,
            own_first: track.artwork && track.shared_folder,
            music: music.into(),
        }
    }
    /// Size and modification time of the file, part of a cache file's name.
    pub(crate) fn revision(&self) -> (u64, i64) {
        (self.size, self.mtime)
    }
    /// The folder's cover images as they are now (names, sizes, modification
    /// times; 0 for none), part of a cache file's name: a `cover.jpg` deleted,
    /// added or replaced changes it while the song files stay the same, and the
    /// old thumbnail stayed in Cover Flow (Y2Reborn #105). One folder listing per
    /// thumbnail, on the worker thread.
    pub(crate) fn folder_revision(&self) -> u64 {
        let path = if self.path.is_absolute() {
            self.path.clone()
        } else {
            self.music.join(&self.path)
        };
        let Some(folder) = path.parent() else {
            return 0;
        };
        let names = folder_artwork_candidates(folder).unwrap_or_default();
        if names.is_empty() {
            return 0;
        }
        // FNV-1a: the same value on every run and every Rust version.
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        let mut add = |bytes: &[u8]| {
            for byte in bytes {
                hash = (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3);
            }
        };
        for name in names {
            let (size, modified) = std::fs::metadata(folder.join(&name))
                .map(|m| {
                    let modified = m
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .map_or(0, |d| d.as_nanos());
                    (m.len(), modified)
                })
                .unwrap_or((0, 0));
            add(name.as_bytes());
            add(&size.to_le_bytes());
            add(&modified.to_le_bytes());
        }
        // Another order of the two gives another picture from the same files.
        if self.own_first { !hash } else { hash }.max(1)
    }
    /// The cover as `side` x `side` RGBA, if the file is still the one this key names.
    pub fn load_cover(&self, side: usize, cancel: &Cancel) -> Option<Vec<u8>> {
        let source = self.pin()?;
        let (pixels, _) = load(self, &source, side, cancel);
        let pixels = pixels.filter(|v| v.len() == side * side * 4)?;
        source.is_current().then_some(pixels)
    }
    pub(crate) fn pin(&self) -> Option<Arc<PinnedTrack>> {
        let track = Track {
            source_id: self.source.clone(),
            path: self.path.clone(),
            ..Default::default()
        };
        let pin = pin_track(&track, &self.music).ok()?;
        (pin.mount_id() == self.mount
            && pin.matches_revision(self.size, self.mtime)
            && pin.is_current())
        .then(|| Arc::new(pin))
    }
}
pub(crate) fn load(
    key: &Key,
    source: &PinnedTrack,
    side: usize,
    cancel: &Cancel,
) -> (Option<Vec<u8>>, bool) {
    let _cpu_hint = reborn_platform::workload::CpuWorkloadLease::acquire_workload_hint(
        reborn_platform::workload::Class::ArtworkDecode,
    );
    // The folder's cover first (one image for the whole album, chosen by the
    // owner), the file's embedded picture only when the folder has none. In a
    // folder of several albums the other way round (Y2Reborn #323).
    let own = || {
        let mut media = MediaFile::open(source.path(), cancel.clone()).ok()?;
        media.artwork(side as u32).ok()
    };
    if key.own_first {
        if let Some(pixels) = own() {
            return (Some(pixels), true);
        }
    }
    for name in folder_artwork_candidates(&source.sidecar_directory()).unwrap_or_default() {
        if cancel.is_cancelled() {
            break;
        }
        if let Ok(file) = source.open_sidecar(&name) {
            if let Ok(pixels) = external_artwork(file.path(), side as u32) {
                return (Some(pixels), false);
            }
        }
    }
    if key.embedded && !key.own_first && !cancel.is_cancelled() {
        if let Some(pixels) = own() {
            return (Some(pixels), true);
        }
    }
    (None, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use reborn_graphics::ART_SIZE;
    /// The folder's cover of a pinned song without a picture of its own.
    fn folder(pinned: &PinnedTrack) -> Option<Vec<u8>> {
        let key = Key::new(&Track::default(), None, Path::new("/"));
        load(&key, pinned, ART_SIZE, &Cancel::new().unwrap()).0
    }
    #[test]
    fn pinned_sidecars_keep_case_fallback_and_parent_identity_without_following_links() {
        use std::os::unix::fs::symlink;
        let root = std::env::temp_dir().join(format!("reborn-pinned-art-{}", std::process::id()));
        let moved = root.with_extension("moved");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&moved);
        std::fs::create_dir(&root).unwrap();
        let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/fixtures");
        std::fs::copy(fixtures.join("tone.flac"), root.join("song.flac")).unwrap();
        std::fs::write(root.join("CoVeR.jpg"), b"corrupt cover").unwrap();
        std::fs::copy(
            fixtures.join("artwork-external.png"),
            root.join("FoLdEr.PNG"),
        )
        .unwrap();
        symlink(
            fixtures.join("artwork-external.jpg"),
            root.join("album.jpg"),
        )
        .unwrap();
        let track = Track {
            source_id: "internal".into(),
            path: root.join("song.flac"),
            ..Default::default()
        };
        let pinned = reborn_platform::storage::pin_track(&track, &root).unwrap();
        let expected = external_artwork(&root.join("FoLdEr.PNG"), ART_SIZE as u32).unwrap();
        assert_eq!(folder(&pinned).unwrap(), expected);
        assert!(pinned.open_sidecar("album.jpg").is_err());
        std::fs::rename(&root, &moved).unwrap();
        std::fs::create_dir(&root).unwrap();
        std::fs::copy(
            fixtures.join("artwork-external.jpg"),
            root.join("cover.jpg"),
        )
        .unwrap();
        assert_eq!(folder(&pinned).unwrap(), expected);
        std::fs::remove_file(moved.join("FoLdEr.PNG")).unwrap();
        assert!(folder(&pinned).is_none());
        std::fs::remove_dir_all(root).unwrap();
        std::fs::remove_dir_all(moved).unwrap();
    }
}
