//! Integration tests exercising the behavior through the public API of the `export` module.

use chartui::app::{App, Candle, TF_1M};
use chartui::export::*;
use chartui::theme::Theme;
use std::fs;

#[test]
fn exports_csv_and_html() {
    let mut app = App::new();
    app.series_mut(0, TF_1M).candles = vec![
        Candle {
            open_time: 1_700_000_000_000,
            open: 100.0,
            high: 105.0,
            low: 99.0,
            close: 104.0,
            volume: 10.0,
            buy_volume: 7.0,
            quote_volume: 1040.0,
            trades: 5,
        },
        Candle {
            open_time: 1_700_000_060_000,
            open: 104.0,
            high: 106.0,
            low: 101.0,
            close: 102.0,
            volume: 8.0,
            buy_volume: 2.0,
            quote_volume: 816.0,
            trades: 4,
        },
    ];
    app.series_mut(0, TF_1M).loaded = true;
    let dir = std::env::temp_dir().join(format!("chartui-exp-{}", std::process::id()));
    let _ = fs::create_dir_all(&dir);
    let csv_p = dir.join("out.csv");
    export_csv_to(&app, &csv_p).unwrap();
    let csv = fs::read_to_string(&csv_p).unwrap();
    assert!(csv.starts_with("open_time_ms,time_local,open,"));
    assert_eq!(csv.lines().count(), 3);

    let html_p = dir.join("out.html");
    export_html_to(&app, &Theme::truecolor(), (120, 32), &html_p).unwrap();
    let html = fs::read_to_string(&html_p).unwrap();
    assert!(html.contains("chartui snapshot:"));
    let _ = fs::remove_dir_all(&dir);
}

// ---- PNG ---------------------------------------------------------------------------------

/// CRC of PNG, by the table of its polynomial.
fn crc32(bytes: &[u8]) -> u32 {
    let table: Vec<u32> = (0..256u32)
        .map(|n| {
            (0..8).fold(n, |c, _| {
                if c & 1 == 0 {
                    c >> 1
                } else {
                    0xedb8_8320 ^ (c >> 1)
                }
            })
        })
        .collect();
    let mut crc = 0xffff_ffff;
    for &b in bytes {
        crc = table[((crc ^ u32::from(b)) & 0xff) as usize] ^ (crc >> 8);
    }
    crc ^ 0xffff_ffff
}

/// The chunks of a PNG file, each checked for its CRC.
fn chunks(file: &[u8]) -> Vec<(String, Vec<u8>)> {
    assert_eq!(
        file[..8],
        [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a],
        "the signature"
    );
    let mut out = Vec::new();
    let mut at = 8;
    while at < file.len() {
        let len =
            usize::try_from(u32::from_be_bytes(file[at..at + 4].try_into().unwrap())).unwrap();
        let kind = String::from_utf8(file[at + 4..at + 8].to_vec()).unwrap();
        let data = file[at + 8..at + 8 + len].to_vec();
        let crc = u32::from_be_bytes(file[at + 8 + len..at + 12 + len].try_into().unwrap());
        assert_eq!(crc, crc32(&file[at + 4..at + 8 + len]), "{kind}");
        out.push((kind, data));
        at += 12 + len;
    }
    out
}

/// Reads a deflate stream bit by bit.
struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn bit(&mut self) -> u32 {
        let bit = u32::from(self.data[self.at / 8] >> (self.at % 8)) & 1;
        self.at += 1;
        bit
    }

    /// The next bits, the last one most significant (extra bits are stored this way).
    fn bits(&mut self, count: usize) -> u32 {
        (0..count).fold(0, |out, k| out | (self.bit() << k))
    }

    /// The next bits, the first one most significant (Huffman codes are stored this way).
    fn code(&mut self, count: usize) -> u32 {
        (0..count).fold(0, |out, _| (out << 1) | self.bit())
    }

    /// A literal or a length code, in the fixed Huffman table of RFC 1951, section 3.2.6.
    fn symbol(&mut self) -> u32 {
        let code = self.code(7);
        if code <= 0b001_0111 {
            return 256 + code;
        }
        let code = (code << 1) | self.bit();
        if (0x30..=0xbf).contains(&code) {
            return code - 0x30;
        }
        if (0xc0..=0xc7).contains(&code) {
            return 280 + code - 0xc0;
        }
        let code = (code << 1) | self.bit();
        assert!((0x190..=0x1ff).contains(&code), "a nine-bit literal code");
        code - 0x190 + 144
    }
}

/// Decodes the zlib stream of one block of fixed Huffman codes, which is all the encoder
/// writes, and checks its checksum.
fn inflate(z: &[u8]) -> Vec<u8> {
    const LENGTHS: [usize; 29] = [
        3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115,
        131, 163, 195, 227, 258,
    ];
    const LENGTH_BITS: [usize; 29] = [
        0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
    ];
    const DISTANCES: [usize; 30] = [
        1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
        2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
    ];
    const DISTANCE_BITS: [usize; 30] = [
        0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12,
        13, 13,
    ];
    assert_eq!(z[..2], [0x78, 0x01], "the header of zlib");
    let mut reader = Reader {
        data: &z[2..z.len() - 4],
        at: 0,
    };
    assert_eq!(reader.bit(), 1, "the final block");
    assert_eq!(reader.bits(2), 1, "fixed Huffman codes");
    let mut out = Vec::new();
    loop {
        let symbol = reader.symbol();
        if symbol == 256 {
            break;
        }
        if symbol < 256 {
            out.push(symbol as u8);
            continue;
        }
        let k = (symbol - 257) as usize;
        let length = LENGTHS[k] + reader.bits(LENGTH_BITS[k]) as usize;
        let d = reader.code(5) as usize;
        let distance = DISTANCES[d] + reader.bits(DISTANCE_BITS[d]) as usize;
        assert!(
            distance <= out.len(),
            "a match reaches back into what was written"
        );
        let from = out.len() - distance;
        for j in 0..length {
            let b = out[from + j];
            out.push(b);
        }
    }
    // Adler-32 of the decoded bytes
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &out {
        a = (a + u32::from(x)) % 65_521;
        b = (b + a) % 65_521;
    }
    assert_eq!(
        &z[z.len() - 4..],
        &((b << 16) | a).to_be_bytes(),
        "the checksum"
    );
    out
}

/// The pixels of a truecolour PNG file: its width, its height, and the colour of every pixel.
fn pixels(file: &[u8]) -> (usize, usize, Vec<[u8; 3]>) {
    let chunks = chunks(file);
    assert_eq!(chunks[0].0, "IHDR");
    assert_eq!(
        chunks[0].1[8..],
        [8, 2, 0, 0, 0],
        "8-bit truecolour, no interlace"
    );
    let width = usize::try_from(u32::from_be_bytes(chunks[0].1[..4].try_into().unwrap())).unwrap();
    let height =
        usize::try_from(u32::from_be_bytes(chunks[0].1[4..8].try_into().unwrap())).unwrap();
    assert_eq!(chunks.last().unwrap().0, "IEND");
    let mut stream = Vec::new();
    for (kind, data) in &chunks {
        if kind == "IDAT" {
            stream.extend(data);
        }
    }
    let raw = inflate(&stream);
    assert_eq!(raw.len(), height * (1 + width * 3));
    let mut px = Vec::new();
    for line in raw.chunks_exact(1 + width * 3) {
        assert_eq!(line[0], 0, "the plain filter");
        px.extend(
            line[1..]
                .as_chunks::<3>()
                .0
                .iter()
                .map(|c| [c[0], c[1], c[2]]),
        );
    }
    (width, height, px)
}

/// The colour of the canvas of a theme, from the text its palette holds it in.
fn canvas(theme: &Theme) -> [u8; 3] {
    let hex = theme.canvas_hex.trim_start_matches('#');
    std::array::from_fn(|k| u8::from_str_radix(&hex[k * 2..k * 2 + 2], 16).unwrap())
}

#[test]
fn png_image_holds_the_cells_of_the_screen() {
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;
    use ratatui::style::{Color, Modifier};

    let theme = Theme::truecolor();
    let (canvas, red, blue, green) = (canvas(&theme), [255u8, 0, 0], [0u8, 0, 255], [0u8, 255, 0]);
    let mut buf = Buffer::empty(Rect::new(0, 0, 6, 2));
    for (x, symbol, modifier) in [
        (0, "I", Modifier::empty()),
        (1, "I", Modifier::BOLD),
        (2, "\u{2588}", Modifier::empty()),
        (3, "\u{2580}", Modifier::empty()),
        (4, "\u{2502}", Modifier::empty()),
        (5, "I", Modifier::REVERSED),
    ] {
        buf[(x, 0)]
            .set_symbol(symbol)
            .set_fg(Color::Rgb(red[0], red[1], red[2]));
        buf[(x, 0)].set_bg(Color::Rgb(blue[0], blue[1], blue[2]));
        buf[(x, 0)].modifier = modifier;
    }
    // Blocks take their colour from the foreground
    buf[(2, 0)].set_fg(Color::Rgb(green[0], green[1], green[2]));
    buf[(3, 0)].set_fg(Color::Rgb(green[0], green[1], green[2]));

    let (w, h, px) = pixels(&png::buffer_to_png(&buf, &theme, 1));
    assert_eq!((w, h), (48, 32));
    let at = |x: usize, y: usize| px[y * w + x];
    // The stem of I is the fourth column of its cell, the eighth row of the next one is clear
    assert_eq!(at(3, 8), red);
    assert_eq!(at(2, 8), blue);
    assert_eq!(at(4, 8), blue);
    // Bold: two whole columns, grown towards the middle of the cell
    assert_eq!((at(11, 8), at(12, 8)), (red, red));
    assert_eq!((at(10, 8), at(13, 8)), (blue, blue));
    // A block fills its cell, an upper half block the upper half of it
    for y in 0..16 {
        for x in 16..24 {
            assert_eq!(at(x, y), green, "the block at {x},{y}");
        }
    }
    assert_eq!(
        (at(24, 0), at(31, 7), at(24, 8), at(31, 15)),
        (green, green, blue, blue)
    );
    // The vertical of box drawing is the fourth column, over the whole height
    assert_eq!((at(35, 0), at(35, 15), at(34, 8)), (red, red, blue));
    // Reversed colours swap
    assert_eq!((at(43, 8), at(42, 8)), (blue, red));
    // The row below is the canvas
    assert_eq!((at(0, 16), at(47, 31)), (canvas, canvas));

    let (w, h, px) = pixels(&png::buffer_to_png(&buf, &theme, 2));
    assert_eq!((w, h), (96, 64));
    let at = |x: usize, y: usize| px[y * w + x];
    // At twice the scale every unit of the font is four pixels: the stem of I is two
    // columns, the bold one four
    assert_eq!((at(6, 16), at(7, 16), at(8, 17)), (red, red, blue));
    assert_eq!(
        (at(22, 16), at(23, 16), at(24, 16), at(25, 16), at(26, 16)),
        (red, red, red, red, blue)
    );
}

#[test]
fn png_of_an_empty_screen_is_one_pixel() {
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;

    let theme = Theme::truecolor();
    let (w, h, px) = pixels(&png::buffer_to_png(
        &Buffer::empty(Rect::new(0, 0, 0, 0)),
        &theme,
        1,
    ));
    assert_eq!((w, h, px.len()), (1, 1, 1));
    assert_eq!(px[0], canvas(&theme));
}

/// The characters beyond ASCII that the sources hold outside comments: what the screen can
/// write.
fn special_characters() -> std::collections::BTreeSet<char> {
    fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }
    let mut files = Vec::new();
    walk(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    let mut found = std::collections::BTreeSet::new();
    for file in files {
        let text = fs::read_to_string(&file).unwrap();
        let b: Vec<char> = text.chars().collect();
        let mut i = 0;
        while i < b.len() {
            match b[i] {
                '/' if b.get(i + 1) == Some(&'/') => {
                    while i < b.len() && b[i] != '\n' {
                        i += 1;
                    }
                }
                '/' if b.get(i + 1) == Some(&'*') => {
                    let mut depth = 1;
                    i += 2;
                    while i < b.len() && depth > 0 {
                        if b[i] == '/' && b.get(i + 1) == Some(&'*') {
                            depth += 1;
                            i += 2;
                        } else if b[i] == '*' && b.get(i + 1) == Some(&'/') {
                            depth -= 1;
                            i += 2;
                        } else {
                            i += 1;
                        }
                    }
                }
                '"' => {
                    i += 1;
                    while i < b.len() && b[i] != '"' {
                        if b[i] == '\\' {
                            i += 1;
                        } else if !b[i].is_ascii() {
                            found.insert(b[i]);
                        }
                        i += 1;
                    }
                    i += 1;
                }
                '\'' if b.get(i + 1) == Some(&'\\') => {
                    i += 2;
                    while i < b.len() && b[i] != '\'' {
                        i += 1;
                    }
                    i += 1;
                }
                '\'' if b.get(i + 2) == Some(&'\'') => {
                    if !b[i + 1].is_ascii() {
                        found.insert(b[i + 1]);
                    }
                    i += 3;
                }
                c if !c.is_ascii() => {
                    found.insert(c);
                    i += 1;
                }
                _ => i += 1,
            }
        }
    }
    found
}

#[test]
fn every_character_the_interface_writes_has_a_glyph() {
    for c in ' '..='~' {
        assert!(png::has_glyph(c), "{c:?}");
    }
    let mut missing = Vec::new();
    for c in special_characters() {
        if !png::has_glyph(c) {
            missing.push(c);
        }
    }
    assert!(missing.is_empty(), "no glyph for {missing:?}");
    // Box drawing, the block elements and braille are drawn from their geometry, all of them
    assert!(
        ('\u{2500}'..='\u{259f}')
            .chain('\u{2800}'..='\u{28ff}')
            .all(png::has_glyph)
    );
}

#[test]
fn exports_the_screen_as_png() {
    let app = App::new();
    let dir = std::env::temp_dir().join(format!("chartui-exp-png-{}", std::process::id()));
    let _ = fs::create_dir_all(&dir);
    let path = dir.join("out.png");
    export_png_to(&app, &Theme::truecolor(), (80, 24), &path).unwrap();
    // Never smaller than the HTML snapshot, 16 by 32 pixels to a cell
    let (w, h, px) = pixels(&fs::read(&path).unwrap());
    assert_eq!((w, h), (80 * 16, 24 * 32));
    assert!(
        px.iter().any(|p| *p != canvas(&Theme::truecolor())),
        "the screen is drawn"
    );
    let _ = fs::remove_dir_all(&dir);
}
