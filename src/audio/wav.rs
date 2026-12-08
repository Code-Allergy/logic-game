//! WAV files: what the game's sounds are stored as
//! (`assets/audio/<class>/<name>.wav`).
//!
//! [`encode_pcm16`] writes the one format the baked files use (16-bit
//! PCM). [`decode`] reads that and the other plain formats a recorded
//! file may come in (8, 16, 24 and 32-bit PCM and 32-bit float, any
//! channel count and rate). A Git LFS pointer in place of a file is told
//! apart from a damaged file ([`WavError::LfsPointer`]).

use std::fmt;

/// Decoded audio: interleaved samples in -1..=1.
#[derive(Debug, Clone, PartialEq)]
pub struct Pcm {
    pub channels: u16,
    pub sample_rate: u32,
    pub samples: Vec<f32>,
}

impl Pcm {
    pub fn mono(samples: Vec<f32>, sample_rate: u32) -> Self {
        Self {
            channels: 1,
            sample_rate,
            samples,
        }
    }

    /// The number of frames (samples per channel).
    pub fn frames(&self) -> usize {
        self.samples.len() / usize::from(self.channels.max(1))
    }

    pub fn seconds(&self) -> f32 {
        self.frames() as f32 / self.sample_rate.max(1) as f32
    }

    /// The channels averaged into one.
    pub fn to_mono(&self) -> Vec<f32> {
        let n = usize::from(self.channels.max(1));
        self.samples
            .chunks_exact(n)
            .map(|frame| frame.iter().sum::<f32>() / n as f32)
            .collect()
    }
}

/// Why a file could not be read as a WAV.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WavError {
    /// The file is a Git LFS pointer: the checkout did not fetch LFS
    /// files (`git lfs pull`).
    LfsPointer,
    NotWav,
    Truncated,
    Unsupported(String),
}

impl fmt::Display for WavError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WavError::LfsPointer => write!(
                f,
                "a Git LFS pointer, not the audio file (run `git lfs pull`)"
            ),
            WavError::NotWav => write!(f, "not a WAV file"),
            WavError::Truncated => write!(f, "a truncated WAV file"),
            WavError::Unsupported(what) => write!(f, "an unsupported WAV file ({what})"),
        }
    }
}

impl std::error::Error for WavError {}

/// The first bytes of a Git LFS pointer file.
pub const LFS_POINTER_PREFIX: &[u8] = b"version https://git-lfs.github.com/spec/";

/// Whether `bytes` is a Git LFS pointer rather than the file it stands
/// for.
pub fn is_lfs_pointer(bytes: &[u8]) -> bool {
    bytes.starts_with(LFS_POINTER_PREFIX)
}

/// Whether `bytes` starts like a WAV file (`RIFF....WAVE`).
pub fn looks_like_wav(bytes: &[u8]) -> bool {
    bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WAVE"
}

/// One sample as 16-bit PCM: rounded, and clamped to the 16-bit range.
pub fn to_i16(sample: f32) -> i16 {
    (sample.clamp(-1.0, 1.0) * 32767.0).round() as i16
}

/// The value a 16-bit sample plays as.
pub fn from_i16(sample: i16) -> f32 {
    f32::from(sample) / 32767.0
}

/// `samples` as the game plays them from a 16-bit file.
pub fn quantize16(samples: &[f32]) -> Vec<f32> {
    samples.iter().map(|s| from_i16(to_i16(*s))).collect()
}

/// A 16-bit PCM WAV file of interleaved `samples`: the 44-byte canonical
/// header and the data.
pub fn encode_pcm16(samples: &[f32], channels: u16, sample_rate: u32) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let block_align = channels * 2;
    let mut out = Vec::with_capacity(44 + samples.len() * 2);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * u32::from(block_align)).to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        out.extend_from_slice(&to_i16(*s).to_le_bytes());
    }
    out
}

fn u16_at(bytes: &[u8], at: usize) -> Result<u16, WavError> {
    bytes
        .get(at..at + 2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .ok_or(WavError::Truncated)
}

fn u32_at(bytes: &[u8], at: usize) -> Result<u32, WavError> {
    bytes
        .get(at..at + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .ok_or(WavError::Truncated)
}

/// Read a WAV file.
pub fn decode(bytes: &[u8]) -> Result<Pcm, WavError> {
    if is_lfs_pointer(bytes) {
        return Err(WavError::LfsPointer);
    }
    if !looks_like_wav(bytes) {
        return Err(WavError::NotWav);
    }
    // (format tag, channels, rate, bits)
    let mut format = None;
    let mut at = 12;
    while bytes.len().saturating_sub(at) >= 8 {
        let id = &bytes[at..at + 4];
        let len = u32_at(bytes, at + 4)? as usize;
        let body = at + 8;
        if id == b"fmt " {
            if len < 16 {
                return Err(WavError::Truncated);
            }
            let mut tag = u16_at(bytes, body)?;
            let bits = u16_at(bytes, body + 14)?;
            // WAVE_FORMAT_EXTENSIBLE: the real tag starts the sub-format.
            if tag == 0xFFFE && len >= 26 {
                tag = u16_at(bytes, body + 24)?;
            }
            format = Some((
                tag,
                u16_at(bytes, body + 2)?,
                u32_at(bytes, body + 4)?,
                bits,
            ));
        } else if id == b"data" {
            let (tag, channels, sample_rate, bits) = format.ok_or(WavError::NotWav)?;
            if channels == 0 || sample_rate == 0 {
                return Err(WavError::Unsupported("no channels or rate".into()));
            }
            // A streamed file may leave the length too large or zero.
            let end = body.saturating_add(len).min(bytes.len());
            let data = &bytes[body..end];
            let samples: Vec<f32> = match (tag, bits) {
                (1, 8) => data
                    .iter()
                    .map(|b| (f32::from(*b) - 128.0) / 127.0)
                    .collect(),
                (1, 16) => data
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|b| from_i16(i16::from_le_bytes([b[0], b[1]])))
                    .collect(),
                (1, 24) => data
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .map(|b| (i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8) as f32 / 8_388_607.0)
                    .collect(),
                (1, 32) => data
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32 / 2_147_483_647.0)
                    .collect(),
                (3, 32) => data
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                    .collect(),
                _ => {
                    return Err(WavError::Unsupported(format!("format {tag}, {bits} bits")));
                }
            };
            let mut samples: Vec<f32> = samples
                .into_iter()
                .map(|s| {
                    if s.is_finite() {
                        s.clamp(-1.0, 1.0)
                    } else {
                        0.0
                    }
                })
                .collect();
            samples.truncate(samples.len() - samples.len() % usize::from(channels));
            return Ok(Pcm {
                channels,
                sample_rate,
                samples,
            });
        }
        // Chunks are padded to an even length.
        at = body.saturating_add(len).saturating_add(len & 1);
    }
    Err(WavError::Truncated)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_header_is_the_canonical_44_bytes() {
        let samples = [0.0, 0.5, -0.5, 1.0, -1.0, 2.0];
        let bytes = encode_pcm16(&samples, 1, 44_100);
        assert_eq!(bytes.len(), 44 + 12);
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(u32_at(&bytes, 4).unwrap(), 36 + 12, "file length less 8");
        assert_eq!(&bytes[8..16], b"WAVEfmt ");
        assert_eq!(u32_at(&bytes, 16).unwrap(), 16, "fmt length");
        assert_eq!(u16_at(&bytes, 20).unwrap(), 1, "PCM");
        assert_eq!(u16_at(&bytes, 22).unwrap(), 1, "channels");
        assert_eq!(u32_at(&bytes, 24).unwrap(), 44_100, "rate");
        assert_eq!(u32_at(&bytes, 28).unwrap(), 88_200, "bytes per second");
        assert_eq!(u16_at(&bytes, 32).unwrap(), 2, "block align");
        assert_eq!(u16_at(&bytes, 34).unwrap(), 16, "bits");
        assert_eq!(&bytes[36..40], b"data");
        assert_eq!(u32_at(&bytes, 40).unwrap(), 12, "data length");
        let data: Vec<i16> = bytes[44..]
            .chunks(2)
            .map(|b| i16::from_le_bytes([b[0], b[1]]))
            .collect();
        assert_eq!(data, [0, 16384, -16384, 32767, -32767, 32767]);
        // Stereo.
        let stereo = encode_pcm16(&samples, 2, 48_000);
        assert_eq!(u16_at(&stereo, 22).unwrap(), 2);
        assert_eq!(u32_at(&stereo, 28).unwrap(), 192_000);
        assert_eq!(u16_at(&stereo, 32).unwrap(), 4);
    }

    #[test]
    fn a_file_round_trips() {
        let samples: Vec<f32> = (0..1000).map(|i| (i as f32 * 0.05).sin() * 0.8).collect();
        let pcm = decode(&encode_pcm16(&samples, 1, 44_100)).unwrap();
        assert_eq!((pcm.channels, pcm.sample_rate), (1, 44_100));
        assert_eq!(pcm.frames(), 1000);
        assert_eq!(pcm.samples, quantize16(&samples));
        for (a, b) in pcm.samples.iter().zip(&samples) {
            assert!((a - b).abs() <= 0.5 / 32767.0 + 1e-7);
        }
        // Writing what was read gives the same file.
        let again = encode_pcm16(&pcm.samples, 1, 44_100);
        assert_eq!(again, encode_pcm16(&samples, 1, 44_100));
        let stereo = decode(&encode_pcm16(&[0.5, -0.5, 0.25, 0.75], 2, 22_050)).unwrap();
        assert_eq!(stereo.frames(), 2);
        let mono = stereo.to_mono();
        assert!(mono[0].abs() < 1e-4 && (mono[1] - 0.5).abs() < 1e-4);
        assert!((stereo.seconds() - 2.0 / 22_050.0).abs() < 1e-9);
    }

    /// A WAV file with the given format and an extra chunk before the
    /// data, as recorders write.
    fn wav_with(tag: u16, bits: u16, data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"RIFF\0\0\0\0WAVE");
        out.extend_from_slice(b"LIST\x03\0\0\0abc\0"); // odd length, padded
        out.extend_from_slice(b"fmt \x10\0\0\0");
        out.extend_from_slice(&tag.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&48_000u32.to_le_bytes());
        out.extend_from_slice(&[0; 6]);
        out.extend_from_slice(&bits.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
        out
    }

    #[test]
    fn other_plain_formats_are_read() {
        let pcm = decode(&wav_with(1, 8, &[128, 255, 1])).unwrap();
        assert_eq!(pcm.sample_rate, 48_000);
        assert_eq!(pcm.samples, [0.0, 1.0, -1.0]);
        let pcm = decode(&wav_with(
            1,
            24,
            &[0, 0, 0, 0xFF, 0xFF, 0x7F, 0x01, 0, 0x80],
        ))
        .unwrap();
        assert_eq!(pcm.samples, [0.0, 1.0, -1.0]);
        let pcm = decode(&wav_with(1, 32, &i32::MAX.to_le_bytes())).unwrap();
        assert_eq!(pcm.samples, [1.0]);
        let mut float = 0.25f32.to_le_bytes().to_vec();
        float.extend_from_slice(&f32::NAN.to_le_bytes());
        float.extend_from_slice(&3.0f32.to_le_bytes());
        let pcm = decode(&wav_with(3, 32, &float)).unwrap();
        assert_eq!(pcm.samples, [0.25, 0.0, 1.0], "NaN silenced, clamped");
        assert!(matches!(
            decode(&wav_with(2, 4, &[0; 8])),
            Err(WavError::Unsupported(_))
        ));
    }

    #[test]
    fn what_is_not_a_wav_is_refused_not_played() {
        let pointer = b"version https://git-lfs.github.com/spec/v1\n\
            oid sha256:4d7a214614ab2935c943f9e0ff69d22eadbb8f32b1258daaa5e2ca24d17e2393\n\
            size 12345\n";
        assert!(is_lfs_pointer(pointer));
        assert_eq!(decode(pointer), Err(WavError::LfsPointer));
        assert!(
            decode(pointer)
                .unwrap_err()
                .to_string()
                .contains("git lfs pull")
        );
        assert_eq!(decode(b""), Err(WavError::NotWav));
        assert_eq!(decode(b"OggS and so on, not a wav"), Err(WavError::NotWav));
        let good = encode_pcm16(&[0.1, 0.2], 1, 44_100);
        assert!(looks_like_wav(&good) && !is_lfs_pointer(&good));
        // Cut off in the header: an error. Cut off in the data: what is
        // there.
        assert_eq!(decode(&good[..30]), Err(WavError::Truncated));
        assert_eq!(decode(&good[..46]).unwrap().frames(), 1);
        // No data chunk.
        assert_eq!(decode(&good[..36]), Err(WavError::Truncated));
    }
}
