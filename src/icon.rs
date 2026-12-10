//! The game's icon, drawn in code: a NAND gate on a navy tile, its
//! output bubble and wire lit marigold (the theme's "on" colour).
//!
//! The game loads no image files (Bevy is built without image codecs, see
//! `Cargo.toml`), so the icon is drawn at whatever size is wanted, and
//! encoded here when a file is needed:
//!
//! - the window icon at run time (`main.rs`, native only);
//! - the Windows executable's icon: `build.rs` includes this file and
//!   writes an `.ico` for the resource compiler;
//! - the macOS `.app` bundle's `.icns` and the store's PNGs:
//!   `cargo run --example icons -- <dir>` writes PNGs at the usual sizes
//!   and an `.iconset` folder for `iconutil` (see the release workflow and
//!   `docs/store/`).
//!
//! Only `std`: `build.rs` compiles this file on its own.

/// The tile behind the gate (the day theme's ink).
const TILE: [u8; 3] = [0x26, 0x30, 0x46];
/// The gate's body (the day theme's raised surface).
const BODY: [u8; 3] = [0xFF, 0xFF, 0xFF];
/// The input wires (the day theme's bench).
const WIRE: [u8; 3] = [0xD9, 0xE1, 0xEA];
/// The output bubble and wire (the theme's "on" marigold).
const ON: [u8; 3] = [0xFF, 0xB6, 0x27];

/// Subsamples per pixel side (antialiasing).
const SAMPLES: u32 = 4;

/// The colour at a point of the unit square (`x` right, `y` down), or
/// `None` outside the tile.
fn shade(x: f32, y: f32) -> Option<[u8; 3]> {
    let inside_rounded = |x0: f32, y0: f32, x1: f32, y1: f32, r: f32| {
        let cx = x.clamp(x0 + r, x1 - r);
        let cy = y.clamp(y0 + r, y1 - r);
        (x0..=x1).contains(&x)
            && (y0..=y1).contains(&y)
            && (x - cx).powi(2) + (y - cy).powi(2) <= r * r
    };
    let circle = |cx: f32, cy: f32, r: f32| (x - cx).powi(2) + (y - cy).powi(2) <= r * r;
    let hline =
        |x0: f32, x1: f32, cy: f32, half: f32| (x0..=x1).contains(&x) && (y - cy).abs() <= half;

    if !inside_rounded(0.03, 0.03, 0.97, 0.97, 0.22) {
        return None;
    }
    // The output: bubble and wire.
    if circle(0.795, 0.5, 0.065) || hline(0.79, 0.93, 0.5, 0.032) {
        return Some(ON);
    }
    // The body: a D (a square half and a half disc).
    let half_height = 0.25;
    if ((0.27..=0.49).contains(&x) && (y - 0.5).abs() <= half_height)
        || (x >= 0.49 && circle(0.49, 0.5, half_height))
    {
        return Some(BODY);
    }
    // The two inputs.
    if hline(0.08, 0.28, 0.38, 0.032) || hline(0.08, 0.28, 0.62, 0.032) {
        return Some(WIRE);
    }
    Some(TILE)
}

/// The icon as `size` x `size` RGBA pixels, rows top to bottom
/// (transparent outside the rounded tile).
pub fn rgba(size: u32) -> Vec<u8> {
    let size = size.max(1);
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    let n = SAMPLES * SAMPLES;
    for py in 0..size {
        for px in 0..size {
            let mut sum = [0u32; 4];
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let x = (px as f32 + (sx as f32 + 0.5) / SAMPLES as f32) / size as f32;
                    let y = (py as f32 + (sy as f32 + 0.5) / SAMPLES as f32) / size as f32;
                    if let Some(c) = shade(x, y) {
                        // Premultiplied while summing: the edge of the
                        // tile does not darken.
                        for i in 0..3 {
                            sum[i] += u32::from(c[i]);
                        }
                        sum[3] += 1;
                    }
                }
            }
            if sum[3] == 0 {
                out.extend_from_slice(&[0, 0, 0, 0]);
            } else {
                let covered = sum[3];
                out.extend_from_slice(&[
                    (sum[0] / covered) as u8,
                    (sum[1] / covered) as u8,
                    (sum[2] / covered) as u8,
                    ((covered * 255 + n / 2) / n) as u8,
                ]);
            }
        }
    }
    out
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn adler32(bytes: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &x in bytes {
        a = (a + u32::from(x)) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

/// A zlib stream of `data` in stored (uncompressed) blocks.
fn zlib_stored(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    let mut blocks = data.chunks(65535).peekable();
    if blocks.peek().is_none() {
        out.extend_from_slice(&[1, 0, 0, 0xFF, 0xFF]);
    }
    while let Some(block) = blocks.next() {
        out.push(u8::from(blocks.peek().is_none()));
        let len = block.len() as u16;
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(block);
    }
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

/// `rgba` (`width` x `height`, rows top to bottom) as a PNG file
/// (uncompressed: icons are small, and this needs no codec).
pub fn png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    assert_eq!(rgba.len(), (width * height * 4) as usize, "RGBA size");
    let mut raw = Vec::with_capacity(rgba.len() + height as usize);
    for row in rgba.chunks((width * 4) as usize) {
        raw.push(0); // filter: none
        raw.extend_from_slice(row);
    }
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |kind: &[u8; 4], data: &[u8]| {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let start = out.len();
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        let crc = crc32(&out[start..]);
        out.extend_from_slice(&crc.to_be_bytes());
    };
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    // 8 bits per channel, RGBA, deflate, no filter method, no interlace.
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(b"IHDR", &ihdr);
    chunk(b"IDAT", &zlib_stored(&raw));
    chunk(b"IEND", &[]);
    out
}

/// The icon at `size` pixels as a PNG file.
pub fn icon_png(size: u32) -> Vec<u8> {
    png(size, size, &rgba(size))
}

/// The sizes in the Windows `.ico`.
pub const ICO_SIZES: [u32; 6] = [16, 24, 32, 48, 64, 256];

/// A Windows `.ico` holding the icon at [`ICO_SIZES`], each image a PNG
/// (read by Windows Vista and later).
pub fn ico() -> Vec<u8> {
    let images: Vec<(u32, Vec<u8>)> = ICO_SIZES.iter().map(|&s| (s, icon_png(s))).collect();
    let mut out = Vec::new();
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // an icon
    out.extend_from_slice(&(images.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * images.len();
    for (size, data) in &images {
        // 0 stands for 256.
        let side = if *size >= 256 { 0 } else { *size as u8 };
        out.extend_from_slice(&[side, side, 0, 0]);
        out.extend_from_slice(&1u16.to_le_bytes()); // planes
        out.extend_from_slice(&32u16.to_le_bytes()); // bits per pixel
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(offset as u32).to_le_bytes());
        offset += data.len();
    }
    for (_, data) in &images {
        out.extend_from_slice(data);
    }
    out
}

/// The files of a macOS `.iconset` folder (name, PNG), for `iconutil -c
/// icns`.
pub fn iconset() -> Vec<(String, Vec<u8>)> {
    let mut files = Vec::new();
    for base in [16u32, 32, 128, 256, 512] {
        files.push((format!("icon_{base}x{base}.png"), icon_png(base)));
        files.push((format!("icon_{base}x{base}@2x.png"), icon_png(base * 2)));
    }
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc_and_adler_match_known_values() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
    }

    #[test]
    fn the_icon_is_opaque_inside_and_clear_in_the_corners() {
        let size = 32;
        let px = rgba(size);
        assert_eq!(px.len(), (size * size * 4) as usize);
        let at = |x: u32, y: u32| {
            let i = ((y * size + x) * 4) as usize;
            [px[i], px[i + 1], px[i + 2], px[i + 3]]
        };
        assert_eq!(at(0, 0)[3], 0, "the rounded corner is clear");
        assert_eq!(at(16, 16), [BODY[0], BODY[1], BODY[2], 255], "the gate");
        assert_eq!(at(4, 28)[3], 255);
        assert_eq!(&at(4, 28)[..3], &TILE, "the tile");
    }

    #[test]
    fn png_and_ico_have_their_headers() {
        let png = icon_png(16);
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&png[12..16], b"IHDR");
        assert_eq!(&png[png.len() - 8..png.len() - 4], b"IEND");
        // A stored zlib stream spanning several blocks.
        let big = zlib_stored(&vec![7u8; 200_000]);
        assert_eq!(big.len(), 2 + 4 * 5 + 200_000 + 4);

        let ico = ico();
        assert_eq!(&ico[..6], &[0, 0, 1, 0, ICO_SIZES.len() as u8, 0]);
        // The last entry is the 256 px image (side written as 0).
        let last = 6 + 16 * (ICO_SIZES.len() - 1);
        assert_eq!(ico[last], 0);
        let offset = u32::from_le_bytes(ico[last + 12..last + 16].try_into().unwrap()) as usize;
        assert_eq!(&ico[offset..offset + 4], b"\x89PNG");
        assert_eq!(iconset().len(), 10);
    }
}
