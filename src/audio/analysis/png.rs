//! A minimal PNG encoder for the sound report's images: 8-bit indexed
//! colour, compressed with fixed Huffman codes and run-length matches
//! (rows are filtered against the row above, so flat areas and repeated
//! rows become runs of zeros). No dependency; the output is the same on
//! every run.

/// CRC-32 (IEEE), as PNG chunks use.
pub fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for b in bytes {
        crc ^= u32::from(*b);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & (!(crc & 1)).wrapping_add(1));
        }
    }
    !crc
}

/// Adler-32, as the zlib stream ends with.
pub fn adler32(bytes: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for chunk in bytes.chunks(5552) {
        for byte in chunk {
            a += u32::from(*byte);
            b += a;
        }
        a %= 65_521;
        b %= 65_521;
    }
    (b << 16) | a
}

struct BitWriter {
    out: Vec<u8>,
    acc: u32,
    bits: u32,
}

impl BitWriter {
    /// `count` bits of `value`, least significant first.
    fn put(&mut self, value: u32, count: u32) {
        self.acc |= value << self.bits;
        self.bits += count;
        while self.bits >= 8 {
            self.out.push(self.acc as u8);
            self.acc >>= 8;
            self.bits -= 8;
        }
    }

    /// A Huffman code: `count` bits, most significant first.
    fn code(&mut self, code: u32, count: u32) {
        self.put(code.reverse_bits() >> (32 - count), count);
    }

    /// A literal or length symbol in the fixed code.
    fn symbol(&mut self, sym: u32) {
        match sym {
            0..=143 => self.code(0x30 + sym, 8),
            144..=255 => self.code(0x190 + sym - 144, 9),
            256..=279 => self.code(sym - 256, 7),
            _ => self.code(0xC0 + sym - 280, 8),
        }
    }

    fn finish(mut self) -> Vec<u8> {
        if self.bits > 0 {
            self.out.push(self.acc as u8);
        }
        self.out
    }
}

/// (first length, extra bits) of the length symbols 257..=285.
const LENGTHS: [(u32, u32); 29] = [
    (3, 0),
    (4, 0),
    (5, 0),
    (6, 0),
    (7, 0),
    (8, 0),
    (9, 0),
    (10, 0),
    (11, 1),
    (13, 1),
    (15, 1),
    (17, 1),
    (19, 2),
    (23, 2),
    (27, 2),
    (31, 2),
    (35, 3),
    (43, 3),
    (51, 3),
    (59, 3),
    (67, 4),
    (83, 4),
    (99, 4),
    (115, 4),
    (131, 5),
    (163, 5),
    (195, 5),
    (227, 5),
    (258, 0),
];

/// A zlib stream of `data`: one deflate block, fixed Huffman codes, a run
/// of a repeated byte as a match at distance 1.
pub fn zlib_compress(data: &[u8]) -> Vec<u8> {
    let mut w = BitWriter {
        out: vec![0x78, 0x01],
        acc: 0,
        bits: 0,
    };
    w.put(1, 1); // the last block
    w.put(1, 2); // fixed Huffman codes
    let mut i = 0;
    while i < data.len() {
        let mut run = 0;
        if i > 0 {
            while run < 258 && i + run < data.len() && data[i + run] == data[i - 1] {
                run += 1;
            }
        }
        if run >= 3 {
            let index = LENGTHS
                .iter()
                .rposition(|(first, _)| *first as usize <= run)
                .unwrap_or(0);
            let (first, extra) = LENGTHS[index];
            w.symbol(257 + index as u32);
            w.put(run as u32 - first, extra);
            w.code(0, 5); // distance 1
            i += run;
        } else {
            w.symbol(u32::from(data[i]));
            i += 1;
        }
    }
    w.symbol(256);
    let mut out = w.finish();
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], body: &[u8]) {
    out.extend_from_slice(&(body.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(kind);
    out.extend_from_slice(body);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

/// The PNG signature.
pub const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// A PNG of `width` x `height` pixels, each an index into `palette` (at
/// most 256 colours, red green blue).
pub fn encode_indexed(width: u32, height: u32, palette: &[[u8; 3]], pixels: &[u8]) -> Vec<u8> {
    assert_eq!(pixels.len(), (width * height) as usize, "one byte a pixel");
    assert!(!palette.is_empty() && palette.len() <= 256);
    let mut out = SIGNATURE.to_vec();
    let mut header = Vec::with_capacity(13);
    header.extend_from_slice(&width.to_be_bytes());
    header.extend_from_slice(&height.to_be_bytes());
    // 8 bits, colour type 3 (palette), deflate, adaptive filters, no
    // interlace.
    header.extend_from_slice(&[8, 3, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &header);
    chunk(&mut out, b"PLTE", &palette.concat());
    // Each row: filter type 2 (Up), then the row less the row above.
    let w = width as usize;
    let mut raw = Vec::with_capacity(pixels.len() + height as usize);
    for y in 0..height as usize {
        raw.push(2);
        let row = &pixels[y * w..(y + 1) * w];
        if y == 0 {
            raw.extend_from_slice(row);
        } else {
            let above = &pixels[(y - 1) * w..y * w];
            raw.extend(row.iter().zip(above).map(|(a, b)| a.wrapping_sub(*b)));
        }
    }
    chunk(&mut out, b"IDAT", &zlib_compress(&raw));
    chunk(&mut out, b"IEND", &[]);
    out
}

/// A PNG of `width` x `height` pixels of red, green, blue and alpha, one
/// byte each, row 0 at the top (a screen part's texels,
/// `sim::screen::rasterize`).
pub fn encode_rgba(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    assert_eq!(
        rgba.len(),
        (width * height * 4) as usize,
        "four bytes a pixel"
    );
    let mut out = SIGNATURE.to_vec();
    let mut header = Vec::with_capacity(13);
    header.extend_from_slice(&width.to_be_bytes());
    header.extend_from_slice(&height.to_be_bytes());
    // 8 bits, colour type 6 (RGBA), deflate, adaptive filters, no
    // interlace.
    header.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &header);
    // Each row: filter type 2 (Up), then the row less the row above.
    let w = width as usize * 4;
    let mut raw = Vec::with_capacity(rgba.len() + height as usize);
    for y in 0..height as usize {
        raw.push(2);
        let row = &rgba[y * w..(y + 1) * w];
        if y == 0 {
            raw.extend_from_slice(row);
        } else {
            let above = &rgba[(y - 1) * w..y * w];
            raw.extend(row.iter().zip(above).map(|(a, b)| a.wrapping_sub(*b)));
        }
    }
    chunk(&mut out, b"IDAT", &zlib_compress(&raw));
    chunk(&mut out, b"IEND", &[]);
    out
}

/// What a PNG file says it is: read back by the tests and the report's
/// own checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PngInfo {
    pub width: u32,
    pub height: u32,
    pub bit_depth: u8,
    pub color_type: u8,
    /// The chunk types, in order.
    pub chunks: Vec<String>,
    /// The compressed image data (every IDAT joined).
    pub idat: Vec<u8>,
}

/// Walk a PNG's chunks, checking the signature and every CRC.
pub fn inspect(bytes: &[u8]) -> Result<PngInfo, String> {
    if bytes.len() < 8 || bytes[..8] != SIGNATURE {
        return Err("not a PNG signature".into());
    }
    let mut info = PngInfo {
        width: 0,
        height: 0,
        bit_depth: 0,
        color_type: 0,
        chunks: Vec::new(),
        idat: Vec::new(),
    };
    let mut at = 8;
    while at < bytes.len() {
        let head = bytes.get(at..at + 8).ok_or("a truncated chunk header")?;
        let len = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        let kind = String::from_utf8_lossy(&head[4..8]).into_owned();
        let body = bytes
            .get(at + 8..at + 8 + len)
            .ok_or("a truncated chunk body")?;
        let crc = bytes
            .get(at + 8 + len..at + 12 + len)
            .ok_or("a missing chunk CRC")?;
        if crc32(&bytes[at + 4..at + 8 + len]).to_be_bytes() != crc {
            return Err(format!("the CRC of {kind} is wrong"));
        }
        match kind.as_str() {
            "IHDR" => {
                if len != 13 {
                    return Err("IHDR is not 13 bytes".into());
                }
                info.width = u32::from_be_bytes([body[0], body[1], body[2], body[3]]);
                info.height = u32::from_be_bytes([body[4], body[5], body[6], body[7]]);
                info.bit_depth = body[8];
                info.color_type = body[9];
            }
            "IDAT" => info.idat.extend_from_slice(body),
            _ => {}
        }
        info.chunks.push(kind);
        at += 12 + len;
    }
    if info.chunks.first().map(String::as_str) != Some("IHDR")
        || info.chunks.last().map(String::as_str) != Some("IEND")
    {
        return Err("a PNG starts with IHDR and ends with IEND".into());
    }
    Ok(info)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A decoder for what [`zlib_compress`] writes (fixed codes), to
    /// check the stream says what went in.
    fn inflate_fixed(stream: &[u8]) -> Vec<u8> {
        assert_eq!(stream[0], 0x78);
        assert_eq!((u32::from(stream[0]) * 256 + u32::from(stream[1])) % 31, 0);
        let body = &stream[2..stream.len() - 4];
        let mut pos = 0usize;
        let bit = |pos: &mut usize| {
            let b = (body[*pos / 8] >> (*pos % 8)) & 1;
            *pos += 1;
            u32::from(b)
        };
        assert_eq!(bit(&mut pos), 1, "final block");
        assert_eq!(bit(&mut pos) | (bit(&mut pos) << 1), 1, "fixed codes");
        let mut out = Vec::new();
        loop {
            let mut code = 0;
            for _ in 0..7 {
                code = (code << 1) | bit(&mut pos);
            }
            let sym = if code <= 0b001_0111 {
                256 + code
            } else {
                code = (code << 1) | bit(&mut pos);
                if (0x30..=0xBF).contains(&code) {
                    code - 0x30
                } else if (0xC0..=0xC7).contains(&code) {
                    280 + code - 0xC0
                } else {
                    code = (code << 1) | bit(&mut pos);
                    144 + code - 0x190
                }
            };
            match sym {
                0..=255 => out.push(sym as u8),
                256 => break,
                _ => {
                    let (first, extra) = LENGTHS[(sym - 257) as usize];
                    let mut len = first;
                    for i in 0..extra {
                        len += bit(&mut pos) << i;
                    }
                    let mut dist_code = 0;
                    for _ in 0..5 {
                        dist_code = (dist_code << 1) | bit(&mut pos);
                    }
                    assert_eq!(dist_code, 0, "only distance 1 is written");
                    let last = *out.last().unwrap();
                    out.extend(std::iter::repeat_n(last, len as usize));
                }
            }
        }
        let adler = &stream[stream.len() - 4..];
        assert_eq!(adler, adler32(&out).to_be_bytes());
        out
    }

    #[test]
    fn checksums_match_their_known_values() {
        assert_eq!(crc32(b""), 0);
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b"IEND"), 0xAE42_6082);
        assert_eq!(adler32(b""), 1);
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
        // Long input: the sums are reduced before they overflow.
        assert_eq!(adler32(&vec![0xFF; 100_000]), {
            let (mut a, mut b) = (1u64, 0u64);
            for _ in 0..100_000 {
                a = (a + 255) % 65_521;
                b = (b + a) % 65_521;
            }
            ((b << 16) | a) as u32
        });
    }

    #[test]
    fn compressed_data_inflates_to_what_went_in() {
        let mut cases: Vec<Vec<u8>> = vec![
            vec![],
            vec![7],
            vec![1, 2, 3, 4, 5],
            vec![9; 2],
            vec![9; 3],
            vec![9; 4],
            vec![0; 258],
            vec![0; 259],
            vec![0; 260],
            vec![200; 1000],
            (0..=255).collect(),
        ];
        // Every run length around the table's edges, after a literal.
        for run in 1..300 {
            let mut v = vec![1, 2];
            v.extend(std::iter::repeat_n(143, run));
            v.push(144);
            cases.push(v);
        }
        // Mixed runs and noise.
        let mut noise = crate::audio::synth::Noise::new(1);
        let mut mixed = Vec::new();
        for _ in 0..500 {
            let byte = (noise.next_u32() >> 24) as u8;
            let run = 1 + (noise.next_u32() % 40) as usize;
            mixed.extend(std::iter::repeat_n(byte, run));
        }
        cases.push(mixed);
        for case in &cases {
            assert_eq!(
                &inflate_fixed(&zlib_compress(case)),
                case,
                "{} bytes",
                case.len()
            );
        }
        // Runs compress: a thousand equal bytes take a few.
        assert!(zlib_compress(&[5; 1000]).len() < 20);
    }

    #[test]
    fn an_rgba_png_undoes_to_its_pixels() {
        let (w, h) = (13u32, 7u32);
        let rgba: Vec<u8> = (0..w * h * 4).map(|i| (i * 7 % 251) as u8).collect();
        let png = encode_rgba(w, h, &rgba);
        let info = inspect(&png).unwrap();
        assert_eq!((info.width, info.height), (w, h));
        assert_eq!((info.bit_depth, info.color_type), (8, 6));
        assert_eq!(info.chunks, ["IHDR", "IDAT", "IEND"]);
        let raw = inflate_fixed(&info.idat);
        let stride = (w * 4) as usize;
        assert_eq!(raw.len(), (stride + 1) * h as usize);
        let mut decoded: Vec<u8> = Vec::new();
        for y in 0..h as usize {
            let row = &raw[y * (stride + 1)..(y + 1) * (stride + 1)];
            assert_eq!(row[0], 2, "the Up filter");
            for x in 0..stride {
                let above = if y == 0 {
                    0
                } else {
                    decoded[(y - 1) * stride + x]
                };
                decoded.push(row[1 + x].wrapping_add(above));
            }
        }
        assert_eq!(decoded, rgba);
    }

    #[test]
    fn a_png_has_its_signature_chunks_and_pixels() {
        let (w, h) = (37u32, 11u32);
        let palette = [[0, 0, 0], [255, 0, 0], [0, 255, 0], [10, 20, 30]];
        let pixels: Vec<u8> = (0..w * h).map(|i| ((i / 5 + i / w) % 4) as u8).collect();
        let png = encode_indexed(w, h, &palette, &pixels);
        assert_eq!(png[..8], [137, 80, 78, 71, 13, 10, 26, 10]);
        let info = inspect(&png).unwrap();
        assert_eq!((info.width, info.height), (w, h));
        assert_eq!((info.bit_depth, info.color_type), (8, 3));
        assert_eq!(info.chunks, ["IHDR", "PLTE", "IDAT", "IEND"]);
        // The image data inflates to the filtered rows, which undo to
        // the pixels.
        let raw = inflate_fixed(&info.idat);
        assert_eq!(raw.len(), ((w + 1) * h) as usize);
        let mut decoded = Vec::new();
        for y in 0..h as usize {
            let row = &raw[y * (w as usize + 1)..(y + 1) * (w as usize + 1)];
            assert_eq!(row[0], 2, "the Up filter");
            for x in 0..w as usize {
                let above = if y == 0 {
                    0
                } else {
                    decoded[(y - 1) * w as usize + x]
                };
                decoded.push(row[1 + x].wrapping_add(above));
            }
        }
        assert_eq!(decoded, pixels);
        // The same input gives the same file.
        assert_eq!(png, encode_indexed(w, h, &palette, &pixels));
        // Damage is noticed.
        let mut bad = png.clone();
        bad[20] ^= 1;
        assert!(inspect(&bad).unwrap_err().contains("CRC"));
        assert!(inspect(&png[..png.len() - 3]).is_err());
        assert!(inspect(b"not a png at all").is_err());
    }
}
