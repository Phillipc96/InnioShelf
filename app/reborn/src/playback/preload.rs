//! A speculative open must never drive a sink or write playback state.
//! FFmpeg stays on the thread that opened it. Only after the sink is ready
//! and the old job has ended does that thread take over the decode loop.
use super::*;
use std::path::Path;

pub(super) type Handoff = SyncSender<(Box<DecodeWorker>, Box<Job>)>;

#[derive(Default)]
pub(super) struct Slot {
    pending: Option<Prepared>,
    // A dropped request can still be unwinding inside FFmpeg.
    opening: std::sync::Weak<()>,
}

struct Prepared {
    track: Track,
    root: PathBuf,
    output: OutputSpec,
    dsp: DspConfig,
    cancel: Cancel,
    handoff: Option<Handoff>,
    started: Instant,
}

impl Drop for Prepared {
    fn drop(&mut self) {
        if self.handoff.is_some() {
            self.cancel.cancel();
        }
    }
}

pub(super) fn eligible(track: &Track, root: &Path) -> bool {
    let root = if track.source_id.starts_with("uuid:") {
        Path::new("/media/sd")
    } else if track.source_id == "internal" {
        root
    } else {
        return false;
    };
    track.book
        && track
            .path
            .parent()
            .and_then(Path::parent)
            .is_some_and(|p| p == root.join("Audiobooks/Audiobookshelf"))
}

impl Prepared {
    fn matches(&self, track: &Track, root: &Path, output: OutputSpec, dsp: &DspConfig) -> bool {
        self.root == root
            && self.track.path == track.path
            && self.track.id == track.id
            && self.track.size == track.size
            && self.track.mtime == track.mtime
            && self.output.format == output.format
            && self.output.rate == output.rate
            && self.dsp.speed == dsp.speed
            && self.dsp.volume == dsp.volume
            && self.dsp.replay_gain == dsp.replay_gain
            && self.dsp.crossfade_ms == dsp.crossfade_ms
            && self.dsp.preamp_db == dsp.preamp_db
            && self.dsp.eq_enabled == dsp.eq_enabled
            && self.dsp.eq_bands == dsp.eq_bands
    }
}

// Leave room for the playing book, graphics, and the OS on a busy player.
fn room_to_prepare() -> bool {
    reborn_platform::available_memory_kib().is_some_and(|kb| kb >= 128 * 1024)
}

impl Slot {
    fn start(&mut self, track: &Track, root: &Path, output: OutputSpec, dsp: &DspConfig) {
        if !eligible(track, root) || self.opening.upgrade().is_some() {
            return;
        }
        let Ok(cancel) = Cancel::new() else { return };
        let (tx, rx) = sync_channel::<(Box<DecodeWorker>, Box<Job>)>(1);
        let pending = Prepared {
            track: track.clone(),
            root: root.to_owned(),
            output,
            dsp: dsp.clone(),
            cancel: cancel.clone(),
            handoff: Some(tx),
            started: Instant::now(),
        };
        let (track, root, dsp) = (track.clone(), root.to_owned(), dsp.clone());
        let lease = Arc::new(());
        self.opening = Arc::downgrade(&lease);
        let spawned = thread::Builder::new()
            .name("playback".into())
            .spawn(move || {
                let decoder = if !cancel.is_cancelled() && room_to_prepare() {
                    BoundDecoder::open(&track, &root, output, dsp, cancel).ok()
                } else {
                    None
                };
                // Once received, the command queue must survive even a cancelled
                // generation, a changed file, or a failed speculative open.
                if let Ok((worker, job)) = rx.recv() {
                    drop(lease);
                    let decoder = decoder.filter(|d| {
                        d._source
                            .downcast_ref::<reborn_platform::storage::PinnedTrack>()
                            .is_some_and(|f| f.is_current())
                    });
                    worker.run_from(Some((job, decoder)));
                }
            });
        if spawned.is_ok() {
            self.pending = Some(pending);
        }
    }

    pub(super) fn claim(
        &mut self,
        track: &Track,
        root: &Path,
        spec: &SinkSpec,
        dsp: &DspConfig,
    ) -> Result<(Cancel, Option<Handoff>), String> {
        if eligible(track, root) && dsp.crossfade_ms == 0 {
            let output = OutputSpec {
                rate: spec.rate,
                format: spec.format,
            };
            if !self
                .pending
                .as_ref()
                .is_some_and(|p| p.matches(track, root, output, dsp))
            {
                self.pending = None;
                // Immediate Play can still overlap FFmpeg open with sink startup.
                self.start(track, root, output, dsp);
            }
            if let Some(mut pending) = self.pending.take() {
                return Ok((pending.cancel.clone(), pending.handoff.take()));
            }
        } else {
            self.pending = None;
        }
        Ok((Cancel::new()?, None))
    }
}

impl Playback {
    pub(crate) fn prepare_book(&mut self, track: &Track, root: &Path, dsp: &DspConfig) -> bool {
        if self.preload.opening.upgrade().is_some() {
            return false;
        }
        let output = OutputSpec {
            rate: reborn_audio::WIRED_RATE,
            format: PcmFormat::S32LE,
        };
        self.preload.start(track, root, output, dsp);
        true
    }

    pub(crate) fn cancel_preload(&mut self) {
        self.preload.pending = None;
    }

    pub(crate) fn expire_preload(&mut self) {
        if self
            .preload
            .pending
            .as_ref()
            .is_some_and(|p| p.started.elapsed() >= Duration::from_secs(45))
        {
            self.cancel_preload();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example() -> Prepared {
        Prepared {
            track: Track {
                book: true,
                path: "/music/Audiobooks/Audiobookshelf/one/01.m4b".into(),
                source_id: "internal".into(),
                ..Default::default()
            },
            root: "/music".into(),
            output: OutputSpec {
                rate: 44100,
                format: PcmFormat::S32LE,
            },
            dsp: DspConfig::with_volume(100),
            cancel: Cancel::new().unwrap(),
            handoff: Some(sync_channel(1).0),
            started: Instant::now(),
        }
    }

    #[test]
    fn only_local_innioshelf_book_parts_are_prepared() {
        let p = example();
        let mut track = p.track.clone();
        assert!(eligible(&track, &p.root));
        track.source_id = crate::audiobookshelf::stream::SOURCE.into();
        assert!(!eligible(&track, &p.root));
        track.source_id = "internal".into();
        track.book = false;
        assert!(!eligible(&track, &p.root));
        track.book = true;
        track.path = "/music/Audiobooks/another/01.m4b".into();
        assert!(!eligible(&track, &p.root));
    }

    #[test]
    fn never_reuse_a_different_part_revision_output_or_speed() {
        let p = example();
        let matches = |t: &Track, spec, dsp: &DspConfig| p.matches(t, &p.root, spec, dsp);
        assert!(matches(&p.track, p.output, &p.dsp));
        let mut changed = p.track.clone();
        changed.size += 1;
        assert!(!matches(&changed, p.output, &p.dsp));
        changed = p.track.clone();
        changed.path.set_file_name("02.m4b");
        assert!(!matches(&changed, p.output, &p.dsp));
        let mut spec = p.output;
        spec.rate = 48000;
        assert!(!matches(&p.track, spec, &p.dsp));
        spec = p.output;
        spec.format = PcmFormat::S16LE;
        assert!(!matches(&p.track, spec, &p.dsp));
        let mut dsp = p.dsp.clone();
        dsp.speed = 1.75;
        assert!(!matches(&p.track, p.output, &dsp));
        dsp = p.dsp.clone();
        dsp.eq_enabled = !dsp.eq_enabled;
        assert!(!matches(&p.track, p.output, &dsp));
    }

    #[test]
    fn backing_out_cancels_only_the_unclaimed_decoder() {
        let mut claimed = example();
        let playing = claimed.cancel.clone();
        let _sender = claimed.handoff.take();
        drop(claimed);
        let abandoned = example();
        let cancelled = abandoned.cancel.clone();
        drop(abandoned);
        assert!(cancelled.is_cancelled());
        assert!(!playing.is_cancelled());
    }
}
