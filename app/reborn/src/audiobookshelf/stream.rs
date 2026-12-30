use super::*;
use std::time::Duration;
use std::{io::Read, os::unix::net::UnixStream, sync::Mutex};
pub const SOURCE: &str = "abs-stream";
// Keep credentials in RAM. A queue entry holds only the item and file IDs.
pub(super) fn scope(account: &str) -> String {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    account.hash(&mut h);
    format!("{:016x}", h.finish())
}
static ACCESS: Mutex<Option<(String, String, String)>> = Mutex::new(None);
pub(super) fn remember(url: &str, token: &str, owner: &str) {
    if let Ok(mut access) = ACCESS.lock() {
        *access = Some((url.into(), token.into(), scope(owner)));
    }
}
pub(super) fn block(
    url: &str,
    token: &str,
    item: &str,
    file: &str,
    start: u64,
    end: u64,
    total: u64,
) -> Option<Vec<u8>> {
    if !safe_base(url) || token.contains(['\r', '\n']) || !ident(item) || !ident(file) {
        return None;
    }
    if end < start || end >= total || end - start >= BLOCK {
        return None;
    }
    let out = route::capture(
        url,
        true,
        format!("Authorization: Bearer {token}\n").as_bytes(),
        end - start + 1 + 32768,
        |command| {
            command.args([
                "--max-time",
                "2.2",
                "--max-filesize",
                &(end - start + 1).to_string(),
                "--range",
                &format!("{start}-{end}"),
                "-D",
                "-",
                "-H",
                "@-",
                "--url",
                &format!("{url}/api/items/{item}/file/{file}"),
            ]);
        },
    )
    .ok()?;
    payload(out, start, end, total)
}

fn payload(mut out: Vec<u8>, start: u64, end: u64, total: u64) -> Option<Vec<u8>> {
    let n = out.windows(4).position(|w| w == b"\r\n\r\n")? + 4;
    let h = std::str::from_utf8(&out[..n]).ok()?;
    let status = h.split_whitespace().nth(1)?;
    if !(status == "206"
        && h.lines().any(|l| {
            l.eq_ignore_ascii_case(&format!("content-range: bytes {start}-{end}/{total}"))
        })
        || status == "200" && start == 0 && end + 1 == total)
    {
        return None;
    }
    (out.len() == n + (end - start + 1) as usize).then(|| out.split_off(n))
}

const BLOCK: u64 = 256 * 1024;

#[derive(Clone)]
struct Source {
    owner: String,
    item: String,
    file: String,
    size: u64,
}

impl Source {
    fn read(&self, base: u64) -> Option<Vec<u8>> {
        let (url, token, scope) = ACCESS.lock().ok()?.clone()?;
        if scope != self.owner {
            return None;
        }
        let end = (base + BLOCK - 1).min(self.size - 1);
        block(&url, &token, &self.item, &self.file, base, end, self.size)
    }

    // Native reads have a ten-second deadline. Retry here, with a fresh
    // connection and the latest token, without resetting the decoder cursor.
    fn retry(&self, base: u64, prefetched: bool) -> Option<Vec<u8>> {
        for attempt in usize::from(prefetched)..3 {
            if attempt > 0 {
                std::thread::sleep(Duration::from_millis(150 * attempt as u64));
            }
            if let Some(block) = self.read(base) {
                return Some(block);
            }
        }
        None
    }
}

// One active block, plus at most one look-ahead request per decoder. Seek
// probes don't displace buffered audio or spawn an unbounded sequence of jobs.
struct Ahead {
    base: u64,
    result: mpsc::Receiver<Option<Vec<u8>>>,
}
impl Ahead {
    fn start(source: &Source, base: u64) -> Option<Self> {
        let source = source.clone();
        let (tx, result) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("innio-buffer".into())
            .spawn(move || {
                let _ = tx.send(source.read(base));
            })
            .ok()?;
        Some(Self { base, result })
    }
}

pub fn open(track: &Track) -> std::result::Result<UnixStream, String> {
    let (owner, rest) = track
        .path
        .to_str()
        .and_then(|p| p.strip_prefix("abs-stream/"))
        .and_then(|p| p.split_once('/'))
        .filter(|(i, _)| ident(i))
        .ok_or("Invalid stream")?;
    let owner = owner.to_owned();
    let (item, file) = rest
        .split_once('/')
        .filter(|(i, f)| ident(i) && ident(f))
        .ok_or("Invalid stream")?;
    let (item, file, size) = (item.to_owned(), file.to_owned(), track.size);
    if size == 0 || size > i64::MAX as u64 {
        return Err("Invalid stream length".into());
    }
    let (decoder, mut socket) = UnixStream::pair().map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        let source = Source {
            owner,
            item,
            file,
            size,
        };
        let mut ahead: Option<Ahead> = None;
        let mut request = [0u8; 16];
        let mut buf: Vec<u8> = vec![];
        let mut base = 0u64;
        while socket.read_exact(&mut request).is_ok() {
            let [offset, len] = request.as_chunks::<8>().0 else {
                break;
            };
            let offset = u64::from_ne_bytes(*offset);
            let len = u64::from_ne_bytes(*len);
            if len == 0 || len > 32768 || offset >= size || len > size - offset {
                break;
            }
            let mut pos = offset;
            while pos < offset + len {
                if pos < base || pos >= base + buf.len() as u64 {
                    let prefetched = ahead
                        .as_ref()
                        .is_some_and(|a| pos >= a.base && pos < a.base + BLOCK);
                    let warm = if prefetched {
                        ahead.take().and_then(|a| {
                            base = a.base;
                            a.result.recv().ok().flatten()
                        })
                    } else {
                        None
                    };
                    let Some(data) = warm.or_else(|| {
                        base = pos;
                        source.retry(base, prefetched)
                    }) else {
                        return;
                    };
                    buf = data;
                }
                let n = (offset + len - pos).min(base + buf.len() as u64 - pos);
                let i = (pos - base) as usize;
                if socket.write_all(&buf[i..i + n as usize]).is_err() {
                    return;
                }
                let next = base + buf.len() as u64;
                if next < size && pos.saturating_sub(base) >= BLOCK / 2 {
                    if ahead.as_ref().is_some_and(|a| {
                        a.base != next
                            && !matches!(a.result.try_recv(), Err(mpsc::TryRecvError::Empty))
                    }) {
                        ahead = None;
                    }
                    if ahead.is_none() {
                        ahead = Ahead::start(&source, next);
                    }
                }
                pos += n;
            }
        }
    });
    Ok(decoder)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "local range fixture"]
    fn fixture_round_trip_stream() {
        use reborn_media::{Cancel, Decoder, DspConfig, OutputSpec};
        remember(
            "https://localhost:9443",
            "demo-access",
            "https://localhost:9443\n",
        );
        for fmt in ["mp3", "m4b"] {
            let size = fs::metadata(format!("/src/assets/fixtures/book-chapters.{fmt}"))
                .unwrap()
                .len()
                * if fmt == "mp3" { 200 } else { 1 };
            let t = Track {
                path: format!(
                    "abs-stream/{}/sample/{fmt}",
                    scope("https://localhost:9443\n")
                )
                .into(),
                source_id: SOURCE.into(),
                size,
                ..Default::default()
            };
            let socket = open(&t).unwrap();
            let mut dec = Decoder::open_range(
                &socket,
                size,
                OutputSpec {
                    rate: 48000,
                    format: reborn_core::PcmFormat::S16LE,
                },
                DspConfig::with_volume(100),
                Cancel::new().unwrap(),
            )
            .unwrap();
            assert!(dec.read().unwrap().unwrap().frames > 0);
            if fmt == "mp3" {
                let bytes: u64 = fs::read_to_string("/tmp/ranges-mp3")
                    .unwrap()
                    .lines()
                    .map(|s| s.parse::<u64>().unwrap())
                    .sum();
                eprintln!("decoded after {bytes} of {size} bytes");
                assert!(bytes < size);
            } else {
                dec.seek(500).unwrap();
                assert!(dec.read().unwrap().unwrap().frames > 0);
            }
        }
        request(
            "https://localhost:9443",
            "/api/me/progress/progress123",
            "Authorization: Bearer demo-access",
            None,
        )
        .unwrap();
    }

    #[cfg(test)]
    mod range_checks {
        use super::*;

        #[test]
        fn never_accept_a_wrong_or_truncated_stream_range() {
            let response = b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 1-3/6\r\n\r\nabc";
            assert_eq!(payload(response.to_vec(), 1, 3, 6), Some(b"abc".to_vec()));
            assert!(payload(response.to_vec(), 2, 4, 6).is_none());
            assert!(payload(response.to_vec(), 1, 3, 7).is_none());
            assert!(payload(response[..response.len() - 1].to_vec(), 1, 3, 6).is_none());
        }
    }
}
