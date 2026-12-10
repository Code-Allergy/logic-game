//! A memory's contents on the wire ([`MemWords`]): the words as raw
//! little-endian bytes of the narrowest width that holds them all, rather
//! than serde's sequence of varints. A screen is 61,440 words (the NES's
//! 256×240) of a few bits each, sent with most frames: as a sequence,
//! postcard writes and reads it a word at a time through serde's visitor;
//! as bytes it is one narrowing loop on the worker, one `memcpy` into the
//! message, and one widening loop on the page into the `Arc` the app keeps.
//!
//! The form is `(len, width, bytes)`: `len` words, each `width` bytes (0,
//! 1, 2, 4 or 8; 0 when every word is 0), `bytes.len() == len * width`.

use std::fmt;
use std::mem::MaybeUninit;
use std::sync::Arc;

use serde::de::{self, DeserializeSeed, SeqAccess, Visitor};
use serde::ser::SerializeTuple;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A probed memory's contents, as sent in a frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemWords(pub Arc<[u64]>);

impl From<Vec<u64>> for MemWords {
    fn from(v: Vec<u64>) -> Self {
        MemWords(v.into())
    }
}

/// Bytes per word that hold every word of `words`.
pub fn width_of(words: &[u64]) -> usize {
    // An OR over the whole slice (vectorized), then its width.
    let all = words.iter().fold(0u64, |a, &w| a | w);
    match all {
        0 => 0,
        1..=0xff => 1,
        0x100..=0xffff => 2,
        0x1_0000..=0xffff_ffff => 4,
        _ => 8,
    }
}

/// `words` as `width`-byte little-endian integers, appended to `out`.
/// Every word must fit (`width >= width_of(words)`).
pub fn pack(words: &[u64], width: usize, out: &mut Vec<u8>) {
    let start = out.len();
    out.resize(start + words.len() * width, 0);
    let out = &mut out[start..];
    match width {
        0 => {}
        1 => {
            // These loops narrow lanes of a vector at a time.
            for (o, &w) in out.iter_mut().zip(words) {
                *o = w as u8;
            }
        }
        2 => {
            for (o, &w) in out.as_chunks_mut::<2>().0.iter_mut().zip(words) {
                *o = (w as u16).to_le_bytes();
            }
        }
        4 => {
            for (o, &w) in out.as_chunks_mut::<4>().0.iter_mut().zip(words) {
                *o = (w as u32).to_le_bytes();
            }
        }
        8 => {
            for (o, &w) in out.as_chunks_mut::<8>().0.iter_mut().zip(words) {
                *o = w.to_le_bytes();
            }
        }
        _ => unreachable!("width {width}"),
    }
}

/// The words of `bytes` ([`pack`]ed at `width`), `len` of them: `None` when
/// the sizes do not agree or the width is not one of 0, 1, 2, 4 and 8.
pub fn unpack(bytes: &[u8], width: usize, len: usize) -> Option<Arc<[u64]>> {
    if !matches!(width, 0 | 1 | 2 | 4 | 8) || len.checked_mul(width)? != bytes.len() {
        return None;
    }
    let mut a = Arc::<[u64]>::new_uninit_slice(len);
    let dst = Arc::get_mut(&mut a).expect("just made");
    match width {
        0 => dst.iter_mut().for_each(|d| {
            d.write(0);
        }),
        1 => widen(dst, bytes.iter().map(|&b| u64::from(b))),
        2 => widen(
            dst,
            bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&c| u64::from(u16::from_le_bytes(c))),
        ),
        4 => widen(
            dst,
            bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|&c| u64::from(u32::from_le_bytes(c))),
        ),
        _ => widen(
            dst,
            bytes
                .as_chunks::<8>()
                .0
                .iter()
                .map(|&c| u64::from_le_bytes(c)),
        ),
    }
    // SAFETY: `widen` wrote every element: `dst` and the iterator both have
    // `len` items (checked above).
    Some(unsafe { a.assume_init() })
}

#[inline(always)]
fn widen(dst: &mut [MaybeUninit<u64>], src: impl Iterator<Item = u64>) {
    for (d, w) in dst.iter_mut().zip(src) {
        d.write(w);
    }
}

/// The bytes of a [`MemWords`], serialized as a byte string (postcard: a
/// length and a copy).
struct Bytes<'a>(&'a [u8]);

impl Serialize for Bytes<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_bytes(self.0)
    }
}

impl Serialize for MemWords {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let width = width_of(&self.0);
        let mut bytes = Vec::with_capacity(self.0.len() * width);
        pack(&self.0, width, &mut bytes);
        let mut t = s.serialize_tuple(3)?;
        t.serialize_element(&self.0.len())?;
        t.serialize_element(&(width as u8))?;
        t.serialize_element(&Bytes(&bytes))?;
        t.end()
    }
}

/// Reads the byte string straight into the words (no copy of the bytes
/// when the deserializer lends them).
struct Unpack {
    len: usize,
    width: usize,
}

impl<'de> DeserializeSeed<'de> for Unpack {
    type Value = Arc<[u64]>;

    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<Self::Value, D::Error> {
        d.deserialize_bytes(self)
    }
}

impl<'de> Visitor<'de> for Unpack {
    type Value = Arc<[u64]>;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{} words of {} bytes", self.len, self.width)
    }

    fn visit_bytes<E: de::Error>(self, v: &[u8]) -> Result<Self::Value, E> {
        unpack(v, self.width, self.len).ok_or_else(|| E::invalid_length(v.len(), &self))
    }
}

struct WordsVisitor;

impl<'de> Visitor<'de> for WordsVisitor {
    type Value = MemWords;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a memory's words (length, width, bytes)")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<MemWords, A::Error> {
        let len: usize = seq
            .next_element()?
            .ok_or_else(|| de::Error::invalid_length(0, &self))?;
        let width: u8 = seq
            .next_element()?
            .ok_or_else(|| de::Error::invalid_length(1, &self))?;
        let words = seq
            .next_element_seed(Unpack {
                len,
                width: width.into(),
            })?
            .ok_or_else(|| de::Error::invalid_length(2, &self))?;
        Ok(MemWords(words))
    }
}

impl<'de> Deserialize<'de> for MemWords {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_tuple(3, WordsVisitor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(words: &[u64]) -> (usize, MemWords) {
        let m = MemWords(words.into());
        let bytes = postcard::to_allocvec(&m).unwrap();
        let back: MemWords = postcard::from_bytes(&bytes).unwrap();
        (bytes.len(), back)
    }

    #[test]
    fn words_round_trip_at_every_width() {
        let cases: [(&[u64], usize); 7] = [
            (&[], 0),
            (&[0, 0, 0], 0),
            (&[1, 0xff, 7], 1),
            (&[0x100, 3], 2),
            (&[0xffff_ffff, 0], 4),
            (&[u64::MAX, 1, 0x1234_5678_9abc_def0], 8),
            (&[0x8000_0000_0000_0000], 8),
        ];
        for (words, width) in cases {
            assert_eq!(width_of(words), width, "{words:?}");
            let (size, back) = round_trip(words);
            assert_eq!(&*back.0, words);
            // Length, width, byte count, and the bytes.
            assert!(size <= 3 + 2 + words.len() * width, "{words:?}: {size}");
        }
    }

    #[test]
    fn a_screen_round_trips_as_one_byte_a_word() {
        let screen: Vec<u64> = (0..256 * 240).map(|i| (i * 7 % 64) as u64).collect();
        let (size, back) = round_trip(&screen);
        assert_eq!(&*back.0, &screen[..]);
        assert!(size < screen.len() + 16);
    }

    #[test]
    fn sizes_that_do_not_agree_do_not_decode() {
        assert!(unpack(&[1, 2, 3], 2, 2).is_none());
        assert!(unpack(&[1, 2, 3], 3, 1).is_none());
        assert!(unpack(&[], 1, usize::MAX).is_none());
        assert_eq!(unpack(&[1, 0, 2, 0], 2, 2).as_deref(), Some(&[1, 2][..]));
        // A message whose length and bytes disagree is an error, not a panic.
        let mut bytes = postcard::to_allocvec(&MemWords(vec![1u64, 2, 3].into())).unwrap();
        bytes[0] = 4;
        assert!(postcard::from_bytes::<MemWords>(&bytes).is_err());
    }
}
