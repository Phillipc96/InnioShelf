//! The copy of the history for an app with the permission `listening`: which songs there are and
//! what was played, nothing else. Hearts, Less Like This, playlists, the wishlist, where a song was
//! played from and plays taken from Last.fm stay here. Its lines are described in Y2Linux
//! docs/developer/PROGRAMS.md; the platform opens the file for the app, the SDK reads it.
use super::{err, History};
use reborn_core::{
    listening::{learns_from, Began, Ended, Song},
    recommend::keys,
    Track,
};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{self, BufWriter, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

/// Where an app finds the storages, and where they are.
const STORAGES: [(&str, &str); 2] = [("internal", "/media/internal/music"), ("sd", "/media/sd")];

/// What the copy says about the player.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shared {
    /// Seconds ahead of UTC.
    pub zone: i32,
    /// Learn from What I Play is on.
    pub recording: bool,
}

impl History {
    /// Writes the copy to `to`. There is a whole one or none: an old one goes first.
    pub fn share(&self, tracks: &[Track], about: Shared, to: &Path) -> Result<(), String> {
        unshare(to);
        let written = self.write_share(tracks, about, &beside(to));
        let done = written.and_then(|()| fs::rename(beside(to), to).map_err(|e| e.to_string()));
        if done.is_err() {
            unshare(to);
        }
        done
    }

    fn write_share(&self, tracks: &[Track], about: Shared, to: &Path) -> Result<(), String> {
        let file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(to)
            .map_err(|e| e.to_string())?;
        let mut out = BufWriter::with_capacity(1 << 16, file);
        let Shared { zone, recording } = about;
        let said = |e: io::Error| e.to_string();
        writeln!(out, "y2-listening\t1\t{zone}\t{}", u8::from(recording)).map_err(said)?;
        let places = self.share_songs(tracks, &mut out)?;
        self.share_plays(&places, &mut out)?;
        out.write_all(b"end\n").map_err(said)?;
        out.flush().map_err(said)
    }

    /// The songs on the player with their tags as they are now, then those played before that are
    /// gone. Returns where each of the history's songs stands.
    fn share_songs(
        &self,
        tracks: &[Track],
        out: &mut impl Write,
    ) -> Result<HashMap<i64, usize>, String> {
        let mut count = 0;
        let mut by_path = HashMap::new();
        let here: Vec<Song> = tracks
            .iter()
            .filter(|t| learns_from(t))
            .map(Song::of)
            .collect();
        for song in &here {
            write_song(out, song, &path_for_apps(&song.path)).map_err(|e| e.to_string())?;
            by_path.insert(song.path.as_str(), count);
            count += 1;
        }
        let (mut places, mut moved) = (HashMap::new(), Vec::new());
        let played = self.played()?;
        for (id, song) in self.songs()? {
            if !played.contains(&id) {
                continue;
            }
            match by_path.get(song.path.as_str()) {
                Some(&place) => {
                    places.insert(id, place);
                }
                None => moved.push((id, song)),
            }
        }
        // Its file may have another name now: the same song of the same album, as `song_row` finds it.
        let by_work: HashMap<(u64, &str), usize> = if moved.is_empty() {
            HashMap::new()
        } else {
            let works = here.iter().enumerate().rev();
            works
                .map(|(i, s)| ((keys::work(&s.artist, &s.title), s.album.as_str()), i))
                .collect()
        };
        for (id, song) in moved {
            let work = keys::work(&song.artist, &song.title);
            let place = by_work.get(&(work, song.album.as_str())).copied();
            if place.is_none() {
                write_song(out, &song, "").map_err(|e| e.to_string())?;
            }
            places.insert(id, place.unwrap_or(count));
            count += usize::from(place.is_none());
        }
        Ok(places)
    }

    /// The songs that were played on this player.
    fn played(&self) -> Result<HashSet<i64>, String> {
        let mut query = self
            .c
            .prepare("SELECT DISTINCT song FROM plays WHERE began<>?1")
            .map_err(err)?;
        let songs = query
            .query_map([Began::Imported.code()], |r| r.get(0))
            .map_err(err)?;
        songs.collect::<Result<_, _>>().map_err(err)
    }

    /// Oldest first; those without a time come before the others.
    fn share_plays(
        &self,
        places: &HashMap<i64, usize>,
        out: &mut impl Write,
    ) -> Result<(), String> {
        let mut query = self
            .c
            .prepare(
                "SELECT song,at,zone_min,heard_ms,ended FROM plays WHERE began<>?1 ORDER BY at,id",
            )
            .map_err(err)?;
        let mut rows = query.query([Began::Imported.code()]).map_err(err)?;
        while let Some(row) = rows.next().map_err(err)? {
            let line = (|| {
                let (song, at, zone): (i64, i64, i32) = (row.get(0)?, row.get(1)?, row.get(2)?);
                let (heard, ended): (i64, u8) = (row.get(3)?, row.get(4)?);
                Ok((song, at, zone * 60, heard / 1000, Ended::from_code(ended)))
            })();
            let (song, at, zone, heard, ended) = line.map_err(err)?;
            if let Some(place) = places.get(&song) {
                let end = end_for_apps(ended);
                writeln!(out, "play\t{place}\t{}\t{zone}\t{heard}\t{end}", at.max(0))
                    .map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }
}

/// No copy is left for an app, nor a part of one.
pub fn unshare(at: &Path) {
    for path in [at, &beside(at)] {
        let _ = fs::remove_file(path);
    }
}

fn beside(path: &Path) -> PathBuf {
    path.with_extension("new")
}

/// 0 says nothing about the song, 1 it was finished, 2 another one was wanted. Previous goes back
/// to hear something again, this song too.
fn end_for_apps(ended: Ended) -> u8 {
    match ended {
        Ended::Stopped | Ended::Previous => 0,
        Ended::Finished => 1,
        Ended::Next | Ended::Chosen => 2,
    }
}

/// The file as an app with `files` asks for it, or "" for one it couldn't name.
fn path_for_apps(path: &str) -> String {
    let named = STORAGES.iter().find_map(|(name, folder)| {
        let rest = path.strip_prefix(folder)?.strip_prefix('/')?;
        Some(format!("{name}/{rest}"))
    });
    named
        .filter(|path| !path.contains(char::is_control))
        .unwrap_or_default()
}

fn write_song(out: &mut impl Write, song: &Song, path: &str) -> io::Result<()> {
    out.write_all(b"song")?;
    for tag in [
        &song.artist,
        &song.title,
        &song.album,
        &song.album_artist,
        &song.genre,
    ] {
        out.write_all(b"\t")?;
        // A tab or a new line would begin another field.
        if tag.contains(char::is_control) {
            out.write_all(tag.replace(char::is_control, " ").as_bytes())?;
        } else {
            out.write_all(tag.as_bytes())?;
        }
    }
    let year = if song.year <= 9999 { song.year } else { 0 };
    writeln!(out, "\t{path}\t{year}\t{}", song.duration_ms / 1000)
}

#[cfg(test)]
#[path = "share_tests.rs"]
mod tests;
