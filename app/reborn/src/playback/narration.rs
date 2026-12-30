//! Optional processing for InnioShelf only. Keep source timestamps for
//! chapters, bookmarks and sync. No native FFmpeg filter changes are needed.
use super::*;

const BOOST: u8 = 1;
const SHORTEN: u8 = 2;

impl Playback {
    pub(crate) fn set_narration(&self, boost: bool, shorten: bool) {
        let bits = (u8::from(boost) * BOOST) | (u8::from(shorten) * SHORTEN);
        self.narration.store(bits, Ordering::Relaxed);
    }
}

#[derive(Default)]
pub(super) struct Speech {
    quiet_frames: u64,
    skipped: u8,
}

impl Speech {
    /// Preserve the first half-second of a pause. In a longer silent run,
    /// keep every fourth block. Even a completely silent file continues to
    /// deliver audio and position events, and the next voiced block is kept.
    pub(super) fn keep(&mut self, pcm: &mut Pcm, flags: u8) -> bool {
        if flags == 0 {
            *self = Self::default();
            return true;
        }
        let boost = flags & BOOST != 0;
        let quiet = match pcm.format {
            PcmFormat::S16LE => {
                let mut silent = true;
                for sample in pcm.data.as_chunks_mut::<2>().0 {
                    let value = i16::from_le_bytes(*sample);
                    silent &= value.unsigned_abs() <= 32;
                    if boost {
                        let out = lift(i32::from(value), 32_768.).clamp(-32_768, 32_767);
                        *sample = (out as i16).to_le_bytes();
                    }
                }
                silent
            }
            PcmFormat::S24LE | PcmFormat::S32LE => {
                let low = pcm.format == PcmFormat::S24LE;
                let shift = if low { 8 } else { 0 };
                let mut silent = true;
                for sample in pcm.data.as_chunks_mut::<4>().0 {
                    let value = (i32::from_le_bytes(*sample) << shift) >> shift;
                    silent &= value.unsigned_abs() <= 2_097_152 >> shift;
                    if boost {
                        let full = if low { 8_388_608. } else { 2_147_483_648. };
                        let out = lift(value, full);
                        *sample = if low {
                            out.clamp(-8_388_608, 8_388_607).to_le_bytes()
                        } else {
                            out.to_le_bytes()
                        };
                    }
                }
                silent
            }
        };
        if !quiet || flags & SHORTEN == 0 {
            *self = Self::default();
            return true;
        }
        self.quiet_frames = self.quiet_frames.saturating_add(pcm.frames);
        if self.quiet_frames <= u64::from(pcm.rate) / 2 || self.skipped == 3 {
            self.skipped = 0;
            true
        } else {
            self.skipped += 1;
            false
        }
    }
}

// A soft knee gives quiet samples up to 6 dB of gain and smoothly
// approaches unity at full scale. The user's volume still applies last.
fn lift(value: i32, peak: f32) -> i32 {
    let x = value as f32;
    (x * (2. - x.abs() / peak)).round() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(value: i16) -> Pcm {
        Pcm {
            data: value.to_le_bytes().repeat(200),
            rate: 1000,
            frames: 100,
            position_ms: 5000,
            packets: 1,
            format: PcmFormat::S16LE,
        }
    }

    #[test]
    fn silence_is_shortened_without_retiming_the_next_words() {
        let mut speech = Speech::default();
        let mut silent = block(0);
        let kept: Vec<_> = (0..9).map(|_| speech.keep(&mut silent, SHORTEN)).collect();
        assert_eq!(
            kept,
            [true, true, true, true, true, false, false, false, true]
        );
        let mut words = block(1200);
        assert!(speech.keep(&mut words, SHORTEN));
        assert_eq!(words.position_ms, 5000);
        assert_eq!(words.data, block(1200).data);
        assert!(speech.keep(&mut silent, SHORTEN));
        for _ in 0..25 {
            assert!(speech.keep(&mut silent, 0));
        }
    }

    #[test]
    fn boost_preserves_silence_and_polarity_without_wrapping_at_full_scale() {
        for value in [0, -32768, -100, 100, 32767] {
            let mut pcm = block(value);
            assert!(Speech::default().keep(&mut pcm, BOOST));
            let out = i16::from_le_bytes([pcm.data[0], pcm.data[1]]);
            assert_eq!(out.signum(), value.signum());
            assert!(out.unsigned_abs() >= value.unsigned_abs());
            if value == 100 {
                assert_eq!(out, 200);
            }
        }
        for (format, max) in [
            (PcmFormat::S24LE, 8_388_607i32),
            (PcmFormat::S32LE, i32::MAX),
        ] {
            let mut pcm = Pcm {
                format,
                data: max.to_le_bytes().repeat(200),
                ..block(0)
            };
            assert!(Speech::default().keep(&mut pcm, BOOST));
            assert_eq!(&pcm.data[..4], &max.to_le_bytes());
        }
    }
}
