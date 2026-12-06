//! The PNG image of a drawn screen.
//!
//! Every cell is drawn with the vector font of the `font` module, 8 by 16 pixels to a cell. The
//! encoder needs no library: truecolour pixels, one deflate block of fixed Huffman codes with the
//! matches a hash table finds, and the checksums of the format.

use std::collections::HashMap;

use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier};

use super::font;
use super::rgb;
use crate::theme::Theme;

/// Pixels to a unit of the font in a saved image
pub const SCALE: u8 = 2;

/// The signature every PNG begins with
const SIGNATURE: [u8; 8] = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];

/// Length codes of deflate: the code, the length it begins with, the extra bits it takes
const LENGTHS: [(u32, u32, u32); 29] = [
    (257, 3, 0),
    (258, 4, 0),
    (259, 5, 0),
    (260, 6, 0),
    (261, 7, 0),
    (262, 8, 0),
    (263, 9, 0),
    (264, 10, 0),
    (265, 11, 1),
    (266, 13, 1),
    (267, 15, 1),
    (268, 17, 1),
    (269, 19, 2),
    (270, 23, 2),
    (271, 27, 2),
    (272, 31, 2),
    (273, 35, 3),
    (274, 43, 3),
    (275, 51, 3),
    (276, 59, 3),
    (277, 67, 4),
    (278, 83, 4),
    (279, 99, 4),
    (280, 115, 4),
    (281, 131, 5),
    (282, 163, 5),
    (283, 195, 5),
    (284, 227, 5),
    (285, 258, 0),
];

/// Distance codes of deflate: the distance each begins with (a code takes two more extra bits
/// every two codes, from the fifth on)
const DISTANCES: [u32; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];

/// How many earlier places with the same start of bytes a match is looked for at
const CHAIN: usize = 16;

/// The CRC of PNG over the bytes, from where an earlier one stopped.
fn crc32(bytes: &[u8], mut crc: u32) -> u32 {
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 == 0 {
                crc >> 1
            } else {
                0xedb8_8320 ^ (crc >> 1)
            };
        }
    }
    crc
}

/// The checksum of zlib over the bytes.
fn adler32(bytes: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    // 5552 bytes are the longest run that cannot overflow
    for chunk in bytes.chunks(5552) {
        for &x in chunk {
            a += u32::from(x);
            b += a;
        }
        a %= 65_521;
        b %= 65_521;
    }
    (b << 16) | a
}

/// Collects bits, the least significant one first, into bytes.
#[derive(Default)]
struct Bits {
    out: Vec<u8>,
    held: u32,
    count: u32,
}

impl Bits {
    /// Writes the low `count` bits of `value`.
    fn push(&mut self, value: u32, count: u32) {
        self.held |= value << self.count;
        self.count += count;
        while self.count >= 8 {
            self.out.push(self.held as u8);
            self.held >>= 8;
            self.count -= 8;
        }
    }
}

impl Bits {
    /// The bytes so far, the bits of the last one padded with zeros.
    fn finish(mut self) -> Vec<u8> {
        if self.count > 0 {
            self.out.push(self.held as u8);
        }
        self.out
    }
}

/// The bits of a Huffman code the other way round: a code is written from its first bit, the
/// stream takes the last bit of a byte first.
fn reversed(mut value: u32, count: u32) -> u32 {
    let mut out = 0;
    for i in 0..count {
        out |= (value & 1) << (count - 1 - i);
        value >>= 1;
    }
    out
}

/// Writes a literal, or a length code (257 and up), in the fixed Huffman codes of deflate.
fn code(bits: &mut Bits, symbol: u32) {
    match symbol {
        0..=143 => bits.push(reversed(0x30 + symbol, 8), 8),
        144..=255 => bits.push(reversed(0x190 + symbol - 144, 9), 9),
        256..=279 => bits.push(reversed(symbol - 256, 7), 7),
        _ => bits.push(reversed(0xc0 + symbol - 280, 8), 8),
    }
}

/// Writes a match of `length` bytes that lies `distance` back.
fn matched(bits: &mut Bits, length: u32, distance: u32) {
    let Some(&(symbol, from, extra)) = LENGTHS.iter().rev().find(|e| e.1 <= length) else {
        return;
    };
    let Some((k, &back)) = DISTANCES
        .iter()
        .enumerate()
        .rev()
        .find(|(_, d)| **d <= distance)
    else {
        return;
    };
    code(bits, symbol);
    bits.push(length - from, extra);
    bits.push(reversed(k as u32, 5), 5);
    bits.push(distance - back, if k < 4 { 0 } else { k as u32 / 2 - 1 });
}

/// Compresses the bytes as one deflate block of fixed Huffman codes.
fn deflate(data: &[u8]) -> Vec<u8> {
    let mut bits = Bits::default();
    // The block is the last one and uses the fixed codes
    bits.push(1, 1);
    bits.push(1, 2);
    // For every start of three bytes, the newest place it was seen (counted from one, none is
    // zero), and for every place the one before it with the same start
    let mut newest = vec![0usize; 1 << 16];
    let mut earlier = vec![0usize; data.len()];
    let hash = |at: usize| {
        let start =
            (u32::from(data[at]) << 16) | (u32::from(data[at + 1]) << 8) | u32::from(data[at + 2]);
        (start.wrapping_mul(0x9e37_79b1) >> 16) as usize
    };
    let mut i = 0;
    while i < data.len() {
        let (mut length, mut distance) = (0usize, 0usize);
        if i + 3 <= data.len() {
            let h = hash(i);
            let mut candidate = newest[h];
            let limit = (data.len() - i).min(258);
            // Of equal lengths the nearest wins
            for _ in 0..CHAIN {
                if candidate == 0 || i - (candidate - 1) > 32_768 {
                    break;
                }
                let back = i - (candidate - 1);
                let mut same = 0;
                while same < limit && data[i + same] == data[i - back + same] {
                    same += 1;
                }
                if same > length {
                    (length, distance) = (same, back);
                }
                if same == limit {
                    break;
                }
                candidate = earlier[candidate - 1];
            }
            earlier[i] = newest[h];
            newest[h] = i + 1;
        }
        if length >= 3 {
            matched(&mut bits, length as u32, distance as u32);
            // The places inside the match are entered too, up to the last that starts three bytes
            let end = (i + length).min(data.len().saturating_sub(2));
            for (at, slot) in earlier.iter_mut().enumerate().take(end).skip(i + 1) {
                let h = hash(at);
                *slot = newest[h];
                newest[h] = at + 1;
            }
            i += length;
        } else {
            code(&mut bits, u32::from(data[i]));
            i += 1;
        }
    }
    // End of block
    code(&mut bits, 256);
    bits.finish()
}

/// The bytes as the zlib stream PNG holds: the deflate data between a header and its checksum.
fn zlib(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    out.extend(deflate(data));
    out.extend(adler32(data).to_be_bytes());
    out
}

/// Appends a chunk: the length of its data, its kind and data, and their CRC.
fn chunk(out: &mut Vec<u8>, kind: [u8; 4], data: &[u8]) {
    let length = u32::try_from(data.len()).unwrap_or(u32::MAX);
    out.extend_from_slice(&length.to_be_bytes());
    let mut body = Vec::with_capacity(kind.len() + data.len());
    body.extend_from_slice(&kind);
    body.extend_from_slice(data);
    let crc = crc32(&body, 0xffff_ffff) ^ 0xffff_ffff;
    out.extend_from_slice(&body);
    out.extend_from_slice(&crc.to_be_bytes());
}

/// The image as a PNG: `w` by `h` pixels of three bytes each, row by row.
fn encode(img: &[u8], w: usize, h: usize) -> Vec<u8> {
    let stride = (w * 3).max(1);
    // Every row begins with its filter: none
    let mut raw = Vec::with_capacity(h * (stride + 1));
    for row in img.chunks_exact(stride) {
        raw.push(0);
        raw.extend_from_slice(row);
    }
    let mut header = Vec::new();
    header.extend_from_slice(&u32::try_from(w).unwrap_or(u32::MAX).to_be_bytes());
    header.extend_from_slice(&u32::try_from(h).unwrap_or(u32::MAX).to_be_bytes());
    // Eight bits to a sample, truecolour, the plain filter, no interlace
    header.extend_from_slice(&[8, 2, 0, 0, 0]);
    let mut out = SIGNATURE.to_vec();
    chunk(&mut out, *b"IHDR", &header);
    chunk(&mut out, *b"IDAT", &zlib(&raw));
    chunk(&mut out, *b"IEND", &[]);
    out
}

/// Whether the font has a glyph for the character; the others are drawn as an empty frame.
#[must_use]
pub fn has_glyph(c: char) -> bool {
    font::has_glyph(c)
}

/// The colour of the canvas of the theme, as its text form gives it (`#0B0E11`).
fn canvas(theme: &Theme) -> [u8; 3] {
    let hex = theme.canvas_hex.trim_start_matches('#');
    let byte = |at: usize| u8::from_str_radix(hex.get(at..at + 2).unwrap_or("00"), 16).unwrap_or(0);
    [byte(0), byte(2), byte(4)]
}

/// The RGB of a colour of the screen, `fallback` when it is the default one.
fn colour(c: Color, fallback: [u8; 3]) -> [u8; 3] {
    rgb(c).map_or(fallback, |(r, g, b)| [r, g, b])
}

/// Fills a rectangle of the image with a colour.
fn fill(img: &mut [u8], stride: usize, x: usize, y: usize, w: usize, h: usize, with: [u8; 3]) {
    for line in img[y * stride + x * 3..].chunks_mut(stride).take(h) {
        for px in line.as_chunks_mut::<3>().0.iter_mut().take(w) {
            px.copy_from_slice(&with);
        }
    }
}

/// Draws a cell: the colour `bg` everywhere, and `fg` where the coverage of its glyph is.
#[allow(clippy::too_many_arguments)]
fn blit(
    img: &mut [u8],
    stride: usize,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    mask: &[u8],
    fg: [u8; 3],
    bg: [u8; 3],
) {
    for (row, line) in img[y * stride + x * 3..]
        .chunks_mut(stride)
        .take(h)
        .enumerate()
    {
        let coverage = &mask[row * w..row * w + w];
        for (px, &a) in line.as_chunks_mut::<3>().0.iter_mut().zip(coverage) {
            let a = u32::from(a);
            for k in 0..3 {
                px[k] = ((u32::from(fg[k]) * a + u32::from(bg[k]) * (255 - a)) / 255) as u8;
            }
        }
    }
}

/// The drawn screen as a PNG image: every cell is 8 by 16 pixels, `scale` times. An empty
/// screen gives an image of one pixel in the colour of the canvas.
#[must_use]
pub fn buffer_to_png(buf: &Buffer, theme: &Theme, scale: u8) -> Vec<u8> {
    let scale = u32::from(scale.clamp(1, 8));
    let unit = scale as usize;
    let (cw, ch) = (font::CW as usize * unit, font::CH as usize * unit);
    let cols = usize::from(buf.area.width);
    let rows = usize::from(buf.area.height);
    let (w, h) = ((cols * cw).max(1), (rows * ch).max(1));
    let stride = w * 3;
    let canvas = canvas(theme);
    let ink = colour(theme.fg, [255, 255, 255]);
    let mut img = vec![0; h * stride];
    for px in img.as_chunks_mut::<3>().0 {
        px.copy_from_slice(&canvas);
    }
    // Every glyph is rasterized once, for each weight and slant
    let mut masks: HashMap<(char, bool, bool), Vec<u8>> = HashMap::new();
    // The second half of a wide character keeps the colour of the first
    let mut carried = canvas;
    for row in 0..rows {
        for col in 0..cols {
            let cell = &buf[(col as u16, row as u16)];
            let mut fg = colour(cell.fg, ink);
            let mut bg = if cell.skip {
                carried
            } else {
                colour(cell.bg, canvas)
            };
            carried = bg;
            let modifiers = cell.modifier;
            if modifiers.contains(Modifier::REVERSED) {
                std::mem::swap(&mut fg, &mut bg);
            }
            if modifiers.contains(Modifier::DIM) {
                fg = std::array::from_fn(|k| {
                    u32::midpoint(u32::from(fg[k]), u32::from(bg[k])) as u8
                });
            }
            let bold = modifiers.contains(Modifier::BOLD);
            let italic = modifiers.contains(Modifier::ITALIC);
            let c = cell.symbol().chars().next().unwrap_or(' ');
            let (x, y) = (col * cw, row * ch);
            if c == ' ' || cell.skip {
                fill(&mut img, stride, x, y, cw, ch, bg);
            } else {
                let mask = masks
                    .entry((c, bold, italic))
                    .or_insert_with(|| font::mask(c, bold, italic, scale));
                blit(&mut img, stride, x, y, cw, ch, mask, fg, bg);
            }
            let line = if cell.underline_color == Color::Reset {
                fg
            } else {
                colour(cell.underline_color, fg)
            };
            if modifiers.contains(Modifier::UNDERLINED) {
                fill(&mut img, stride, x, y + ch - unit, cw, unit, line);
            }
            if modifiers.contains(Modifier::CROSSED_OUT) {
                fill(&mut img, stride, x, y + 9 * unit, cw, unit, line);
            }
        }
    }
    encode(&img, w, h)
}
