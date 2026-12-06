//! The glyphs of the PNG snapshot: a vector font of our own.
//!
//! Every letter, digit and sign is drawn here from strokes and shapes, in the units of a cell
//! that is 8 wide and 16 high (the origin is the top-left corner and y grows downwards). Nothing
//! is taken from another font. Straight strokes lie half a unit from the pixel edges, which makes
//! them exactly one pixel thick; in bold they grow by half a unit towards the middle of the
//! letter and so become two whole pixels, while curves keep their outer edge. Box drawing,
//! block elements, braille and the symbols of the screen are drawn from their geometry, so they
//! tile and join up exactly.

/// Width of a cell in the units of the font
pub(super) const CW: u32 = 8;
/// Height of a cell in the units of the font
pub(super) const CH: u32 = 16;

/// Samples along each edge of a pixel that the coverage is counted on
const SUB: u32 = 4;

/// x of the middle line of box drawing (the fourth pixel column)
const MID_X: f32 = 3.5;
/// y of the middle line of box drawing (the eighth pixel row)
const MID_Y: f32 = 7.5;

/// A shape of a glyph, in the units of the cell
#[derive(Clone, Copy, Debug, PartialEq)]
enum Prim {
    /// A stroke through the points
    Stroke(&'static [(f32, f32)]),
    /// A straight stroke from `a` to `b`
    Line {
        /// Where the stroke begins
        a: (f32, f32),
        /// Where it ends
        b: (f32, f32),
    },
    /// A part of the line around an ellipse, from angle `a0` to `a1` in degrees (0 is its
    /// right, 90 its bottom, growing clockwise on the screen)
    Arc {
        /// Centre of the ellipse
        c: (f32, f32),
        /// Radii of the ellipse
        r: (f32, f32),
        /// Angle the part begins at
        a0: f32,
        /// Angle it ends at
        a1: f32,
    },
    /// A filled ellipse
    Disc {
        /// Centre
        c: (f32, f32),
        /// Radii
        r: (f32, f32),
    },
    /// A filled rectangle, open at its far edges
    Rect {
        /// Left edge
        x0: f32,
        /// Top edge
        y0: f32,
        /// Right edge
        x1: f32,
        /// Bottom edge
        y1: f32,
    },
    /// A filled polygon
    Poly(&'static [(f32, f32)]),
    /// A shade of the block elements: 1 light, 2 medium, 3 dark
    Shade(u8),
}

const fn stroke(pts: &'static [(f32, f32)]) -> Prim {
    Prim::Stroke(pts)
}

const fn line(a: (f32, f32), b: (f32, f32)) -> Prim {
    Prim::Line { a, b }
}

const fn arc(c: (f32, f32), r: (f32, f32), a0: f32, a1: f32) -> Prim {
    Prim::Arc { c, r, a0, a1 }
}

const fn disc(c: (f32, f32), r: (f32, f32)) -> Prim {
    Prim::Disc { c, r }
}

/// A round dot of punctuation
const fn dot(x: f32, y: f32) -> Prim {
    disc((x, y), (0.75, 0.75))
}

const fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> Prim {
    Prim::Rect { x0, y0, x1, y1 }
}

macro_rules! glyph {
    ($($prim:expr),* $(,)?) => { Some(vec![$($prim),*]) };
}

/// The letters of the alphabet and the Turkish ones.
fn letter(c: char) -> Option<Vec<Prim>> {
    match c {
        'A' => glyph![
            stroke(&[(1.0, 12.5), (4.0, 3.5), (7.0, 12.5)]),
            stroke(&[(2.0, 9.5), (6.0, 9.5)])
        ],
        'B' => glyph![
            stroke(&[(1.5, 12.5), (1.5, 3.5), (4.0, 3.5)]),
            stroke(&[(1.5, 7.5), (4.0, 7.5)]),
            stroke(&[(1.5, 12.5), (4.0, 12.5)]),
            arc((4.0, 5.5), (2.5, 2.0), -90.0, 90.0),
            arc((4.0, 10.0), (2.5, 2.5), -90.0, 90.0)
        ],
        'C' => glyph![arc((4.0, 8.0), (2.5, 4.5), 45.0, 315.0)],
        'D' => glyph![
            stroke(&[(1.5, 12.5), (1.5, 3.5), (4.0, 3.5)]),
            stroke(&[(1.5, 12.5), (4.0, 12.5)]),
            arc((4.0, 8.0), (2.5, 4.5), -90.0, 90.0)
        ],
        'E' => glyph![
            stroke(&[(6.5, 3.5), (1.5, 3.5), (1.5, 12.5), (6.5, 12.5)]),
            stroke(&[(1.5, 8.5), (5.5, 8.5)])
        ],
        'F' => glyph![
            stroke(&[(6.5, 3.5), (1.5, 3.5), (1.5, 12.5)]),
            stroke(&[(1.5, 8.5), (5.5, 8.5)])
        ],
        'G' => glyph![
            arc((4.0, 8.0), (2.5, 4.5), 0.0, 315.0),
            stroke(&[(6.5, 8.5), (4.0, 8.5)])
        ],
        'H' => glyph![
            stroke(&[(1.5, 3.5), (1.5, 12.5)]),
            stroke(&[(6.5, 3.5), (6.5, 12.5)]),
            stroke(&[(1.5, 8.5), (6.5, 8.5)])
        ],
        'I' => glyph![
            stroke(&[(3.5, 3.5), (3.5, 12.5)]),
            stroke(&[(1.5, 3.5), (5.5, 3.5)]),
            stroke(&[(1.5, 12.5), (5.5, 12.5)])
        ],
        'J' => glyph![
            stroke(&[(6.5, 3.5), (6.5, 10.0)]),
            arc((4.5, 10.0), (2.0, 2.5), 0.0, 180.0)
        ],
        'K' => glyph![
            stroke(&[(1.5, 3.5), (1.5, 12.5)]),
            stroke(&[(6.5, 3.5), (1.5, 9.5)]),
            stroke(&[(3.5, 7.1), (6.5, 12.5)])
        ],
        'L' => glyph![stroke(&[(1.5, 3.5), (1.5, 12.5), (6.5, 12.5)])],
        'M' => glyph![stroke(&[
            (1.5, 12.5),
            (1.5, 3.5),
            (4.0, 9.5),
            (6.5, 3.5),
            (6.5, 12.5)
        ])],
        'N' => glyph![stroke(&[(1.5, 12.5), (1.5, 3.5), (6.5, 12.5), (6.5, 3.5)])],
        'O' => glyph![arc((4.0, 8.0), (2.5, 4.5), 0.0, 360.0)],
        'P' => glyph![
            stroke(&[(1.5, 12.5), (1.5, 3.5), (4.0, 3.5)]),
            stroke(&[(1.5, 7.5), (4.0, 7.5)]),
            arc((4.0, 5.5), (2.5, 2.0), -90.0, 90.0)
        ],
        'Q' => glyph![
            arc((4.0, 8.0), (2.5, 4.5), 0.0, 360.0),
            stroke(&[(4.8, 10.8), (6.8, 13.3)])
        ],
        'R' => glyph![
            stroke(&[(1.5, 12.5), (1.5, 3.5), (4.0, 3.5)]),
            stroke(&[(1.5, 7.5), (4.0, 7.5)]),
            arc((4.0, 5.5), (2.5, 2.0), -90.0, 90.0),
            stroke(&[(4.0, 7.5), (6.5, 12.5)])
        ],
        'S' => glyph![
            arc((4.0, 5.75), (2.5, 2.25), 90.0, 330.0),
            arc((4.0, 10.25), (2.5, 2.25), 270.0, 510.0)
        ],
        'T' => glyph![
            stroke(&[(1.5, 3.5), (6.5, 3.5)]),
            stroke(&[(3.5, 3.5), (3.5, 12.5)])
        ],
        'U' => glyph![
            stroke(&[(6.5, 3.5), (6.5, 10.0)]),
            arc((4.0, 10.0), (2.5, 2.5), 0.0, 180.0),
            stroke(&[(1.5, 10.0), (1.5, 3.5)])
        ],
        'V' => glyph![stroke(&[(1.5, 3.5), (4.0, 12.5), (6.5, 3.5)])],
        'W' => glyph![stroke(&[
            (1.0, 3.5),
            (2.8, 12.5),
            (4.0, 7.0),
            (5.2, 12.5),
            (7.0, 3.5)
        ])],
        'X' => glyph![
            stroke(&[(1.5, 3.5), (6.5, 12.5)]),
            stroke(&[(6.5, 3.5), (1.5, 12.5)])
        ],
        'Y' => glyph![
            stroke(&[(1.5, 3.5), (3.5, 8.5)]),
            stroke(&[(6.5, 3.5), (3.5, 8.5), (3.5, 12.5)])
        ],
        'Z' => glyph![stroke(&[(1.5, 3.5), (6.5, 3.5), (1.5, 12.5), (6.5, 12.5)])],
        'a' => glyph![
            arc((4.0, 9.5), (2.5, 3.0), 0.0, 360.0),
            stroke(&[(6.5, 6.5), (6.5, 12.5)])
        ],
        'b' => glyph![
            stroke(&[(1.5, 3.5), (1.5, 12.5)]),
            stroke(&[(1.5, 6.5), (4.0, 6.5)]),
            arc((4.0, 9.5), (2.5, 3.0), -90.0, 90.0),
            stroke(&[(1.5, 12.5), (4.0, 12.5)])
        ],
        'c' => glyph![arc((4.0, 9.5), (2.5, 3.0), 45.0, 315.0)],
        'd' => glyph![
            stroke(&[(6.5, 3.5), (6.5, 12.5)]),
            stroke(&[(6.5, 6.5), (4.0, 6.5)]),
            arc((4.0, 9.5), (2.5, 3.0), 270.0, 450.0),
            stroke(&[(6.5, 12.5), (4.0, 12.5)])
        ],
        'e' => glyph![
            stroke(&[(1.5, 9.5), (6.5, 9.5)]),
            arc((4.0, 9.5), (2.5, 3.0), 0.0, 315.0)
        ],
        'f' => glyph![
            stroke(&[(3.5, 12.5), (3.5, 5.0)]),
            arc((5.0, 5.0), (1.5, 1.5), 180.0, 270.0),
            stroke(&[(1.5, 8.5), (5.5, 8.5)])
        ],
        'g' => glyph![
            arc((4.0, 9.5), (2.5, 3.0), 0.0, 360.0),
            stroke(&[(6.5, 9.5), (6.5, 13.0)]),
            arc((4.5, 13.0), (2.0, 2.0), 0.0, 180.0)
        ],
        'h' => glyph![
            stroke(&[(1.5, 3.5), (1.5, 12.5)]),
            arc((4.0, 9.5), (2.5, 3.0), 180.0, 360.0),
            stroke(&[(6.5, 9.5), (6.5, 12.5)])
        ],
        'i' => glyph![stroke(&[(3.5, 6.5), (3.5, 12.5)]), dot(3.5, 4.0)],
        'j' => glyph![
            stroke(&[(5.5, 6.5), (5.5, 13.0)]),
            arc((4.0, 13.0), (1.5, 2.0), 0.0, 180.0),
            dot(5.5, 4.0)
        ],
        'k' => glyph![
            stroke(&[(1.5, 3.5), (1.5, 12.5)]),
            stroke(&[(5.8, 6.5), (1.5, 10.3)]),
            stroke(&[(3.2, 8.8), (6.0, 12.5)])
        ],
        'l' => glyph![stroke(&[(3.5, 3.5), (3.5, 12.5)])],
        // The widest letter takes the whole cell: three stems with a pixel between them
        'm' => glyph![
            stroke(&[(0.5, 6.5), (0.5, 12.5)]),
            arc((2.5, 9.5), (2.0, 3.0), 180.0, 360.0),
            stroke(&[(4.5, 9.5), (4.5, 12.5)]),
            arc((6.0, 9.5), (1.5, 3.0), 180.0, 360.0),
            stroke(&[(7.5, 9.5), (7.5, 12.5)])
        ],
        'n' => glyph![
            stroke(&[(1.5, 6.5), (1.5, 12.5)]),
            arc((4.0, 9.5), (2.5, 3.0), 180.0, 360.0),
            stroke(&[(6.5, 9.5), (6.5, 12.5)])
        ],
        'o' => glyph![arc((4.0, 9.5), (2.5, 3.0), 0.0, 360.0)],
        'p' => glyph![
            stroke(&[(1.5, 15.0), (1.5, 6.5), (4.0, 6.5)]),
            arc((4.0, 9.5), (2.5, 3.0), -90.0, 90.0),
            stroke(&[(1.5, 12.5), (4.0, 12.5)])
        ],
        'q' => glyph![
            stroke(&[(6.5, 15.0), (6.5, 6.5), (4.0, 6.5)]),
            arc((4.0, 9.5), (2.5, 3.0), 270.0, 450.0),
            stroke(&[(6.5, 12.5), (4.0, 12.5)])
        ],
        'r' => glyph![
            stroke(&[(1.5, 12.5), (1.5, 6.5)]),
            arc((4.5, 9.0), (3.0, 2.5), 180.0, 270.0)
        ],
        's' => glyph![
            arc((4.0, 8.0), (2.5, 1.5), 90.0, 330.0),
            arc((4.0, 11.0), (2.5, 1.5), 270.0, 510.0)
        ],
        't' => glyph![
            stroke(&[(1.5, 6.5), (5.5, 6.5)]),
            stroke(&[(3.5, 4.5), (3.5, 11.0)]),
            arc((5.0, 11.0), (1.5, 1.5), 180.0, 90.0)
        ],
        'u' => glyph![
            stroke(&[(1.5, 6.5), (1.5, 10.0)]),
            arc((4.0, 10.0), (2.5, 2.5), 180.0, 0.0),
            stroke(&[(6.5, 10.0), (6.5, 6.5)])
        ],
        'v' => glyph![stroke(&[(1.5, 6.5), (4.0, 12.5), (6.5, 6.5)])],
        'w' => glyph![stroke(&[
            (1.0, 6.5),
            (2.6, 12.5),
            (4.0, 8.8),
            (5.4, 12.5),
            (7.0, 6.5)
        ])],
        'x' => glyph![
            stroke(&[(1.5, 6.5), (6.5, 12.5)]),
            stroke(&[(6.5, 6.5), (1.5, 12.5)])
        ],
        'y' => glyph![
            stroke(&[(1.5, 6.5), (4.2, 12.5)]),
            stroke(&[(6.5, 6.5), (6.5, 13.0)]),
            arc((4.5, 13.0), (2.0, 2.0), 0.0, 180.0)
        ],
        'z' => glyph![stroke(&[(1.5, 6.5), (6.5, 6.5), (1.5, 12.5), (6.5, 12.5)])],
        // The letters of the Turkish alphabet, by their code points
        '\u{e7}' => with('c', &cedilla(4.5)),
        '\u{c7}' => with('C', &cedilla(4.5)),
        '\u{11f}' => with('g', &[breve(4.0, 4.3)]),
        '\u{11e}' => with('G', &[breve(4.0, 1.4)]),
        '\u{131}' => glyph![stroke(&[(3.5, 6.5), (3.5, 12.5)])],
        '\u{130}' => with('I', &[dot(3.5, 1.5)]),
        '\u{f6}' => with('o', &[dot(2.7, 4.3), dot(5.3, 4.3)]),
        '\u{d6}' => with('O', &[dot(2.7, 1.5), dot(5.3, 1.5)]),
        '\u{15f}' => with('s', &cedilla(4.5)),
        '\u{15e}' => with('S', &cedilla(4.5)),
        '\u{fc}' => with('u', &[dot(2.7, 4.3), dot(5.3, 4.3)]),
        '\u{dc}' => with('U', &[dot(2.7, 1.5), dot(5.3, 1.5)]),
        _ => None,
    }
}

/// A letter with more shapes: its diacritics
fn with(base: char, extra: &[Prim]) -> Option<Vec<Prim>> {
    let mut prims = letter(base)?;
    prims.extend(extra.iter().copied());
    Some(prims)
}

/// The hook under a letter, hanging from `x`: a short stem, then a bow to the left.
fn cedilla(x: f32) -> [Prim; 2] {
    [
        line((x, 13.0), (x, 14.3)),
        arc((x - 0.8, 14.3), (0.8, 0.8), 0.0, 180.0),
    ]
}

/// The small bow over a letter
const fn breve(x: f32, y: f32) -> Prim {
    arc((x, y), (1.5, 0.9), 15.0, 165.0)
}

/// The digits.
fn digit(c: char) -> Option<Vec<Prim>> {
    match c {
        '0' => glyph![
            arc((4.0, 8.0), (2.5, 4.5), 0.0, 360.0),
            stroke(&[(5.6, 5.0), (2.4, 11.0)])
        ],
        '1' => glyph![
            stroke(&[(2.5, 5.0), (3.5, 3.5), (3.5, 12.5)]),
            stroke(&[(1.5, 12.5), (5.5, 12.5)])
        ],
        '2' => glyph![
            arc((4.0, 5.5), (2.5, 2.0), 180.0, 360.0),
            stroke(&[(6.5, 5.5), (1.5, 12.5), (6.5, 12.5)])
        ],
        '3' => glyph![
            stroke(&[(1.5, 3.5), (4.0, 3.5)]),
            arc((4.0, 5.5), (2.5, 2.0), -90.0, 90.0),
            arc((4.0, 10.0), (2.5, 2.5), -90.0, 140.0)
        ],
        '4' => glyph![stroke(&[(4.5, 12.5), (4.5, 3.5), (1.5, 9.5), (6.5, 9.5)])],
        '5' => glyph![
            stroke(&[(6.0, 3.5), (1.5, 3.5), (1.5, 10.0)]),
            arc((4.0, 10.0), (2.5, 2.5), 180.0, 495.0)
        ],
        '6' => glyph![
            stroke(&[(5.8, 3.5), (1.5, 10.0)]),
            arc((4.0, 10.0), (2.5, 2.5), 180.0, 495.0)
        ],
        '7' => glyph![stroke(&[(1.5, 3.5), (6.5, 3.5), (3.0, 12.5)])],
        '8' => glyph![
            arc((4.0, 5.5), (2.5, 2.0), 0.0, 360.0),
            arc((4.0, 10.0), (2.5, 2.5), 0.0, 360.0)
        ],
        '9' => glyph![
            stroke(&[(2.2, 12.5), (6.5, 6.0)]),
            arc((4.0, 6.0), (2.5, 2.5), 0.0, 315.0)
        ],
        _ => None,
    }
}

/// Punctuation and the signs of the keyboard.
fn punct(c: char) -> Option<Vec<Prim>> {
    match c {
        '!' => glyph![stroke(&[(3.5, 3.5), (3.5, 9.5)]), dot(3.5, 12.0)],
        '"' => glyph![
            stroke(&[(2.5, 3.5), (2.5, 6.0)]),
            stroke(&[(4.5, 3.5), (4.5, 6.0)])
        ],
        '#' => glyph![
            stroke(&[(3.5, 3.5), (2.5, 12.5)]),
            stroke(&[(5.5, 3.5), (4.5, 12.5)]),
            stroke(&[(1.5, 6.5), (6.5, 6.5)]),
            stroke(&[(1.5, 9.5), (6.5, 9.5)])
        ],
        '$' => glyph![
            arc((4.0, 5.75), (2.5, 2.25), 90.0, 330.0),
            arc((4.0, 10.25), (2.5, 2.25), 270.0, 510.0),
            stroke(&[(3.5, 2.5), (3.5, 14.5)])
        ],
        '%' => glyph![
            arc((2.2, 5.2), (1.3, 1.3), 0.0, 360.0),
            arc((5.8, 10.8), (1.3, 1.3), 0.0, 360.0),
            stroke(&[(6.3, 3.8), (1.7, 11.2)])
        ],
        '&' => glyph![
            arc((3.8, 5.75), (1.5, 2.25), 0.0, 360.0),
            stroke(&[(3.8, 8.0), (6.5, 12.5)]),
            stroke(&[(5.1, 4.4), (1.5, 10.25)]),
            arc((4.0, 10.25), (2.5, 2.25), 180.0, -60.0)
        ],
        '\'' => glyph![stroke(&[(3.5, 3.5), (3.5, 6.0)])],
        '(' => glyph![arc((5.9, 8.0), (4.4, 6.36), 135.0, 225.0)],
        ')' => glyph![arc((2.1, 8.0), (4.4, 6.36), -45.0, 45.0)],
        '*' => glyph![
            stroke(&[(3.5, 4.0), (3.5, 8.5)]),
            stroke(&[(1.4, 5.2), (5.6, 7.3)]),
            stroke(&[(1.4, 7.3), (5.6, 5.2)])
        ],
        '+' => glyph![
            stroke(&[(3.5, 5.5), (3.5, 11.5)]),
            stroke(&[(1.0, 8.5), (6.0, 8.5)])
        ],
        ',' => glyph![stroke(&[(3.8, 12.0), (2.8, 15.0)])],
        '-' => glyph![stroke(&[(1.5, 8.5), (6.5, 8.5)])],
        '.' => glyph![dot(3.5, 12.0)],
        '/' => glyph![stroke(&[(6.5, 3.5), (1.5, 12.5)])],
        ':' => glyph![dot(3.5, 7.0), dot(3.5, 12.0)],
        ';' => glyph![dot(3.5, 7.0), stroke(&[(3.8, 12.0), (2.8, 15.0)])],
        '<' => glyph![stroke(&[(5.5, 4.5), (2.0, 8.5), (5.5, 12.5)])],
        '=' => glyph![
            stroke(&[(1.5, 6.5), (6.5, 6.5)]),
            stroke(&[(1.5, 10.5), (6.5, 10.5)])
        ],
        '>' => glyph![stroke(&[(2.5, 4.5), (6.0, 8.5), (2.5, 12.5)])],
        '?' => glyph![
            arc((3.5, 5.75), (2.0, 2.25), 180.0, 450.0),
            stroke(&[(3.5, 8.0), (3.5, 10.5)]),
            dot(3.5, 12.0)
        ],
        '@' => glyph![
            arc((4.0, 8.0), (3.0, 4.5), 330.0, 690.0),
            arc((4.0, 8.5), (1.3, 1.7), 0.0, 360.0),
            stroke(&[(5.5, 6.8), (5.5, 9.5)])
        ],
        '[' => glyph![stroke(&[(5.5, 3.5), (2.5, 3.5), (2.5, 12.5), (5.5, 12.5)])],
        '\u{5c}' => glyph![stroke(&[(1.5, 3.5), (6.5, 12.5)])],
        ']' => glyph![stroke(&[(2.5, 3.5), (5.5, 3.5), (5.5, 12.5), (2.5, 12.5)])],
        '^' => glyph![stroke(&[(1.5, 8.5), (3.5, 4.5), (5.5, 8.5)])],
        '_' => glyph![stroke(&[(0.5, 13.5), (7.5, 13.5)])],
        '`' => glyph![stroke(&[(5.0, 3.5), (3.0, 6.0)])],
        '{' => glyph![
            arc((5.5, 5.5), (2.0, 2.0), 180.0, 270.0),
            stroke(&[(3.5, 5.5), (3.5, 6.0)]),
            arc((3.5, 8.0), (2.0, 2.0), 270.0, 180.0),
            arc((3.5, 8.0), (2.0, 2.0), 180.0, 90.0),
            stroke(&[(3.5, 10.0), (3.5, 10.5)]),
            arc((5.5, 10.5), (2.0, 2.0), 180.0, 90.0)
        ],
        '|' => glyph![stroke(&[(3.5, 2.5), (3.5, 13.5)])],
        '}' => glyph![
            arc((2.5, 5.5), (2.0, 2.0), 0.0, -90.0),
            stroke(&[(4.5, 5.5), (4.5, 6.0)]),
            arc((4.5, 8.0), (2.0, 2.0), 270.0, 360.0),
            arc((4.5, 8.0), (2.0, 2.0), 0.0, 90.0),
            stroke(&[(4.5, 10.0), (4.5, 10.5)]),
            arc((2.5, 10.5), (2.0, 2.0), 0.0, 90.0)
        ],
        '~' => glyph![
            arc((2.5, 8.0), (1.5, 1.2), 0.0, 180.0),
            arc((5.5, 8.0), (1.5, 1.2), 180.0, 360.0)
        ],
        _ => None,
    }
}

/// The five points of a star and the corners between them.
const STAR: [(f32, f32); 10] = [
    (4.0, 5.3),
    (4.88, 7.69),
    (7.42, 7.79),
    (5.43, 9.36),
    (6.12, 11.81),
    (4.0, 10.4),
    (1.88, 11.81),
    (2.57, 9.36),
    (0.58, 10.01),
    (3.12, 7.69),
];

/// The cloth of the flag, on the right of its pole.
const FLAG: [(f32, f32); 5] = [(2.5, 3.5), (6.5, 3.5), (5.0, 6.0), (6.5, 8.5), (2.5, 8.5)];

/// The symbols the screen writes besides box drawing and blocks. They are not text: bold
/// leaves them as they are.
fn symbol(c: char) -> Option<Vec<Prim>> {
    match c {
        '·' => glyph![dot(4.0, 8.0)],
        '×' => glyph![
            stroke(&[(2.0, 6.0), (6.0, 10.0)]),
            stroke(&[(6.0, 6.0), (2.0, 10.0)])
        ],
        '±' => glyph![
            stroke(&[(3.5, 4.0), (3.5, 10.5)]),
            stroke(&[(1.5, 7.5), (5.5, 7.5)]),
            stroke(&[(1.5, 12.5), (5.5, 12.5)])
        ],
        '≈' => glyph![
            arc((2.5, 7.0), (1.5, 1.0), 0.0, 180.0),
            arc((5.5, 7.0), (1.5, 1.0), 180.0, 360.0),
            arc((2.5, 11.0), (1.5, 1.0), 0.0, 180.0),
            arc((5.5, 11.0), (1.5, 1.0), 180.0, 360.0)
        ],
        '≥' => glyph![
            stroke(&[(2.0, 4.5), (6.0, 8.0), (2.0, 11.5)]),
            stroke(&[(1.5, 13.5), (6.5, 13.5)])
        ],
        '√' => glyph![stroke(&[(0.5, 8.5), (2.3, 8.0), (3.9, 13.0), (6.5, 3.5)])],
        '–' => glyph![stroke(&[(1.0, 8.5), (7.0, 8.5)])],
        '—' => glyph![stroke(&[(0.5, 8.5), (7.5, 8.5)])],
        '…' => glyph![dot(1.5, 12.0), dot(4.0, 12.0), dot(6.5, 12.0)],
        '›' => glyph![stroke(&[(2.5, 5.0), (5.5, 8.5), (2.5, 12.0)])],
        '←' => glyph![
            stroke(&[(7.5, 8.5), (0.5, 8.5)]),
            stroke(&[(3.5, 4.5), (0.5, 8.5), (3.5, 12.5)])
        ],
        '→' => glyph![
            stroke(&[(0.5, 8.5), (7.5, 8.5)]),
            stroke(&[(4.5, 4.5), (7.5, 8.5), (4.5, 12.5)])
        ],
        '↑' => glyph![
            stroke(&[(3.5, 14.5), (3.5, 1.5)]),
            stroke(&[(0.5, 5.0), (3.5, 1.5), (6.5, 5.0)])
        ],
        '↓' => glyph![
            stroke(&[(3.5, 1.5), (3.5, 14.5)]),
            stroke(&[(0.5, 11.0), (3.5, 14.5), (6.5, 11.0)])
        ],
        '▲' => glyph![Prim::Poly(&[(4.0, 4.5), (6.5, 10.5), (1.5, 10.5)])],
        '▼' => glyph![Prim::Poly(&[(1.5, 5.5), (6.5, 5.5), (4.0, 11.5)])],
        '▸' => glyph![Prim::Poly(&[(2.5, 5.0), (6.0, 8.5), (2.5, 12.0)])],
        '■' => glyph![rect(1.5, 5.5, 6.5, 10.5)],
        '◆' => glyph![Prim::Poly(&[
            (4.0, 3.5),
            (7.0, 8.5),
            (4.0, 13.5),
            (1.0, 8.5)
        ])],
        '●' => glyph![disc((4.0, 8.5), (3.0, 3.0))],
        '○' => glyph![arc((4.0, 8.5), (2.75, 2.75), 0.0, 360.0)],
        '★' => glyph![Prim::Poly(&STAR)],
        '⚑' => glyph![stroke(&[(2.5, 3.0), (2.5, 13.5)]), Prim::Poly(&FLAG)],
        _ => None,
    }
}

/// How a box drawing line is drawn.
#[derive(Clone, Copy)]
enum Pattern {
    /// Without a gap
    Solid,
    /// Three dashes
    Dashed,
    /// Four short dashes
    Dotted,
}

/// The offsets of the lines of a direction from the middle of the cell: none, one, or a double
/// line.
const fn offsets(kind: u8) -> &'static [f32] {
    match kind {
        0 => &[],
        1 => &[0.0],
        _ => &[-2.0, 2.0],
    }
}

/// The strokes of a box drawing character from what leaves its middle: to the right, the left,
/// up and down (0 nothing, 1 a line, 2 a double line), solid or broken.
fn box_lines(dirs: [u8; 4], pattern: Pattern) -> Vec<Prim> {
    // Where each direction begins and ends: along x for right and left, along y for up and down
    const SPANS: [(f32, f32); 4] = [(MID_X, 8.0), (0.0, MID_X), (0.0, MID_Y), (MID_Y, 16.0)];
    let mut prims = Vec::new();
    for (d, &kind) in dirs.iter().enumerate() {
        let horizontal = d < 2;
        let (a, b) = SPANS[d];
        // The dashes of the whole cell, from its edge
        let pieces: &[(f32, f32)] = match (pattern, horizontal) {
            (Pattern::Solid, _) => &[(a, b)],
            (Pattern::Dashed, true) => &[(0.0, 2.0), (3.0, 5.0), (6.0, 8.0)],
            (Pattern::Dashed, false) => &[(0.0, 4.0), (6.0, 10.0), (12.0, 16.0)],
            (Pattern::Dotted, true) => &[(0.0, 1.0), (2.0, 3.0), (4.0, 5.0), (6.0, 7.0)],
            (Pattern::Dotted, false) => &[(0.0, 3.0), (4.0, 7.0), (8.0, 11.0), (12.0, 15.0)],
        };
        for &offset in offsets(kind) {
            for &(from, until) in pieces {
                let (from, until) = (from.max(a), until.min(b));
                if from >= until {
                    continue;
                }
                if horizontal {
                    prims.push(rect(
                        from,
                        MID_Y + offset - 0.5,
                        until,
                        MID_Y + offset + 0.5,
                    ));
                } else {
                    prims.push(rect(
                        MID_X + offset - 0.5,
                        from,
                        MID_X + offset + 0.5,
                        until,
                    ));
                }
            }
        }
    }
    prims
}

/// Box drawing (U+2500 to U+257F). Heavy lines are drawn like light ones.
fn box_drawing(c: char) -> Option<Vec<Prim>> {
    let plain = |dirs: [u8; 4]| Some(box_lines(dirs, Pattern::Solid));
    let dashed = |dirs: [u8; 4]| Some(box_lines(dirs, Pattern::Dashed));
    let dotted = |dirs: [u8; 4]| Some(box_lines(dirs, Pattern::Dotted));
    match u32::from(c) {
        0x2500 | 0x2501 => plain([1, 1, 0, 0]),
        0x2502 | 0x2503 => plain([0, 0, 1, 1]),
        0x2504..=0x2505 | 0x254C..=0x254D => dashed([1, 1, 0, 0]),
        0x2508..=0x2509 => dotted([1, 1, 0, 0]),
        0x2506..=0x2507 => dashed([0, 0, 1, 1]),
        0x250A..=0x250B | 0x254E..=0x254F => dotted([0, 0, 1, 1]),
        0x250C..=0x250F => plain([1, 0, 0, 1]),
        0x2510..=0x2513 => plain([0, 1, 0, 1]),
        0x2514..=0x2517 => plain([1, 0, 1, 0]),
        0x2518..=0x251B => plain([0, 1, 1, 0]),
        0x251C..=0x2523 => plain([1, 0, 1, 1]),
        0x2524..=0x252B => plain([0, 1, 1, 1]),
        0x252C..=0x2533 => plain([1, 1, 0, 1]),
        0x2534..=0x253B => plain([1, 1, 1, 0]),
        0x2546..=0x254B => dashed([1, 1, 1, 1]),
        0x2550 => plain([2, 2, 0, 0]),
        0x2551 => plain([0, 0, 2, 2]),
        0x2552 => plain([2, 0, 0, 1]),
        0x2553 => plain([1, 0, 0, 2]),
        0x2554 => plain([2, 0, 0, 2]),
        0x2555 => plain([0, 2, 0, 1]),
        0x2556 => plain([0, 1, 0, 2]),
        0x2557 => plain([0, 2, 0, 2]),
        0x2558 => plain([2, 0, 1, 0]),
        0x2559 => plain([1, 0, 2, 0]),
        0x255A => plain([2, 0, 2, 0]),
        0x255B => plain([0, 2, 1, 0]),
        0x255C => plain([0, 1, 2, 0]),
        0x255D => plain([0, 2, 2, 0]),
        0x255E => plain([2, 0, 1, 1]),
        0x255F => plain([1, 0, 2, 2]),
        0x2560 => plain([2, 0, 2, 2]),
        0x2561 => plain([0, 2, 1, 1]),
        0x2562 => plain([0, 1, 2, 2]),
        0x2563 => plain([0, 2, 2, 2]),
        0x2564 => plain([1, 1, 0, 2]),
        0x2565 => plain([2, 2, 0, 1]),
        0x2566 => plain([2, 2, 0, 2]),
        0x2567 => plain([1, 1, 2, 0]),
        0x2568 => plain([2, 2, 1, 0]),
        0x2569 => plain([2, 2, 2, 0]),
        0x256A => plain([1, 1, 2, 2]),
        0x256B => plain([2, 2, 1, 1]),
        0x256C => plain([2, 2, 2, 2]),
        0x256D => glyph![arc((MID_X, MID_Y), (4.5, 8.5), 90.0, 0.0)],
        0x256E => glyph![arc((MID_X, MID_Y), (3.5, 8.5), 180.0, 90.0)],
        0x256F => glyph![arc((MID_X, MID_Y), (3.5, 7.5), 270.0, 180.0)],
        0x2570 => glyph![arc((MID_X, MID_Y), (4.5, 7.5), 270.0, 360.0)],
        0x2571 => glyph![line((0.0, 16.0), (8.0, 0.0))],
        0x2572 => glyph![line((0.0, 0.0), (8.0, 16.0))],
        0x2573 => glyph![line((0.0, 16.0), (8.0, 0.0)), line((0.0, 0.0), (8.0, 16.0))],
        0x2574 | 0x2578 | 0x2579 => plain([0, 1, 0, 0]),
        0x2575 => plain([0, 0, 1, 0]),
        0x2576 | 0x257A => plain([1, 0, 0, 0]),
        0x2577 | 0x257B => plain([0, 0, 0, 1]),
        0x253C..=0x2545 | 0x257C..=0x257F => plain([1, 1, 1, 1]),
        _ => None,
    }
}

/// Block elements (U+2580 to U+259F): rectangles by the eighth of the cell, and three shades.
fn block(c: char) -> Option<Vec<Prim>> {
    let n = u32::from(c);
    let both = |a: Prim, b: Prim| Some(vec![a, b]);
    match n {
        0x2580 => Some(vec![rect(0.0, 0.0, 8.0, 8.0)]),
        // The lower n eighths
        0x2581..=0x2588 => Some(vec![rect(0.0, 16.0 - (n - 0x2580) as f32 * 2.0, 8.0, 16.0)]),
        // The left seven to one eighths
        0x2589..=0x258F => Some(vec![rect(0.0, 0.0, (0x2590 - n) as f32, 16.0)]),
        0x2590 => Some(vec![rect(4.0, 0.0, 8.0, 16.0)]),
        0x2591 => Some(vec![Prim::Shade(1)]),
        0x2592 => Some(vec![Prim::Shade(2)]),
        0x2593 => Some(vec![Prim::Shade(3)]),
        0x2594 => Some(vec![rect(0.0, 0.0, 8.0, 2.0)]),
        0x2595 => Some(vec![rect(6.0, 0.0, 8.0, 16.0)]),
        0x2596 => Some(vec![rect(0.0, 8.0, 4.0, 16.0)]),
        0x2597 => Some(vec![rect(4.0, 8.0, 8.0, 16.0)]),
        0x2598 => Some(vec![rect(0.0, 0.0, 4.0, 8.0)]),
        0x2599 => both(rect(0.0, 0.0, 8.0, 8.0), rect(0.0, 8.0, 4.0, 16.0)),
        0x259A => both(rect(0.0, 0.0, 4.0, 8.0), rect(4.0, 8.0, 8.0, 16.0)),
        0x259B => both(rect(0.0, 0.0, 8.0, 8.0), rect(4.0, 8.0, 8.0, 16.0)),
        0x259C => both(rect(0.0, 0.0, 4.0, 8.0), rect(0.0, 8.0, 8.0, 16.0)),
        0x259D => Some(vec![rect(4.0, 0.0, 8.0, 8.0)]),
        0x259E => both(rect(4.0, 0.0, 8.0, 8.0), rect(0.0, 8.0, 4.0, 16.0)),
        0x259F => both(rect(4.0, 0.0, 8.0, 8.0), rect(0.0, 8.0, 8.0, 16.0)),
        _ => None,
    }
}

/// Braille (U+2800 to U+28FF), the spinner of the status line among it: the dots the code
/// switches on, in two columns of four.
fn braille(c: char) -> Option<Vec<Prim>> {
    // x, y and the bit of dots 1 to 8: 1, 2, 3 and 7 in the left column, the others on the right
    const DOTS: [(f32, f32, u32); 8] = [
        (2.5, 4.0, 0x01),
        (2.5, 7.0, 0x02),
        (2.5, 10.0, 0x04),
        (5.5, 4.0, 0x08),
        (5.5, 7.0, 0x10),
        (5.5, 10.0, 0x20),
        (2.5, 13.0, 0x40),
        (5.5, 13.0, 0x80),
    ];
    let n = u32::from(c);
    if !(0x2800..=0x28FF).contains(&n) {
        return None;
    }
    Some(
        DOTS.iter()
            .filter(|d| n & d.2 != 0)
            .map(|d| disc((d.0, d.1), (0.9, 0.9)))
            .collect(),
    )
}

/// The shapes of a character and whether it is text, which bold makes thicker. `None` when
/// the font does not know the character.
fn glyph(c: char) -> Option<(Vec<Prim>, bool)> {
    if c == ' ' {
        return Some((Vec::new(), true));
    }
    letter(c)
        .or_else(|| digit(c))
        .or_else(|| punct(c))
        .map(|p| (p, true))
        .or_else(|| symbol(c).map(|p| (p, false)))
        .or_else(|| box_drawing(c).map(|p| (p, false)))
        .or_else(|| block(c).map(|p| (p, false)))
        .or_else(|| braille(c).map(|p| (p, false)))
}

/// Whether the font has a glyph for the character.
#[must_use]
pub fn has_glyph(c: char) -> bool {
    glyph(c).is_some()
}

/// What is drawn for a character the font does not know: the empty frame of another alphabet.
fn tofu() -> Vec<Prim> {
    vec![stroke(&[
        (1.5, 3.5),
        (6.5, 3.5),
        (6.5, 12.5),
        (1.5, 12.5),
        (1.5, 3.5),
    ])]
}

/// A stroke from one point to another.
type Seg = ((f32, f32), (f32, f32));

/// A primitive prepared for the rasterizer.
enum Shape {
    /// Strokes of thickness `t`, each a capsule with round ends
    Caps {
        segs: Vec<Seg>,
        t: f32,
    },
    Disc {
        c: (f32, f32),
        r: (f32, f32),
    },
    Rect {
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
    },
    Poly(&'static [(f32, f32)]),
    Shade(u8),
}

/// Whether two coordinates are those of the same straight horizontal or vertical line.
fn level(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

/// Squared distance from a point to a segment.
fn distance2(x: f32, y: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length2 = dx * dx + dy * dy;
    let along = if length2 > 0.0 {
        (((x - a.0) * dx + (y - a.1) * dy) / length2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (ex, ey) = (x - (a.0 + along * dx), y - (a.1 + along * dy));
    ex * ex + ey * ey
}

/// Whether a point lies inside a polygon (the even-odd rule).
fn inside_poly(x: f32, y: f32, pts: &[(f32, f32)]) -> bool {
    let Some(last) = pts.len().checked_sub(1) else {
        return false;
    };
    let mut inside = false;
    let mut j = last;
    for (i, &(xi, yi)) in pts.iter().enumerate() {
        let (xj, yj) = pts[j];
        if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
            inside = !inside;
        }
        j = i;
    }
    inside
}

impl Shape {
    /// The primitive at its weight: a bold stroke is two units thick and its line lies half a
    /// unit towards the middle of the letter, where it covers whole pixels again; a curve keeps
    /// its outer edge.
    fn of(prim: Prim, bold: bool) -> Self {
        let t = if bold { 2.0 } else { 1.0 };
        let grown = if bold { 0.5 } else { 0.0 };
        let shift = |p: (f32, f32), q: (f32, f32)| {
            if !bold {
                p
            } else if level(p.0, q.0) {
                (p.0 + 0.5 * (4.0 - p.0).signum(), p.1)
            } else if level(p.1, q.1) {
                (p.0, p.1 + 0.5 * (8.0 - p.1).signum())
            } else {
                p
            }
        };
        match prim {
            Prim::Stroke(pts) => Self::Caps {
                t,
                segs: pts
                    .windows(2)
                    .map(|w| (shift(w[0], w[1]), shift(w[1], w[0])))
                    .collect(),
            },
            Prim::Line { a, b } => Self::Caps {
                t,
                segs: vec![(shift(a, b), shift(b, a))],
            },
            Prim::Arc { c, r, a0, a1 } => {
                let (kx, ky) = if bold {
                    ((r.0 - 0.5) / r.0, (r.1 - 0.5) / r.1)
                } else {
                    (1.0, 1.0)
                };
                // A point every ten degrees at the most
                let steps = (((a1 - a0).abs() / 10.0).ceil() as usize).max(1);
                let pts: Vec<(f32, f32)> = (0..=steps)
                    .map(|k| {
                        let angle = (a0 + (a1 - a0) * k as f32 / steps as f32).to_radians();
                        (c.0 + r.0 * kx * angle.cos(), c.1 + r.1 * ky * angle.sin())
                    })
                    .collect();
                Self::Caps {
                    t,
                    segs: pts.windows(2).map(|w| (w[0], w[1])).collect(),
                }
            }
            // A dot grows with the weight, like a stroke
            Prim::Disc { c, r } => Self::Disc {
                c,
                r: (r.0 + grown, r.1 + grown),
            },
            Prim::Rect { x0, y0, x1, y1 } => Self::Rect { x0, y0, x1, y1 },
            Prim::Poly(pts) => Self::Poly(pts),
            Prim::Shade(kind) => Self::Shade(kind),
        }
    }

    /// The box the shape lies in: from (x0, y0) to (x1, y1)
    fn bounds(&self) -> (f32, f32, f32, f32) {
        match *self {
            Self::Caps { ref segs, t } => {
                let mut x0 = f32::MAX;
                let mut y0 = f32::MAX;
                let mut x1 = f32::MIN;
                let mut y1 = f32::MIN;
                for &(a, b) in segs {
                    for p in [a, b] {
                        x0 = x0.min(p.0);
                        y0 = y0.min(p.1);
                        x1 = x1.max(p.0);
                        y1 = y1.max(p.1);
                    }
                }
                (x0 - t / 2.0, y0 - t / 2.0, x1 + t / 2.0, y1 + t / 2.0)
            }
            Self::Disc { c, r } => (c.0 - r.0, c.1 - r.1, c.0 + r.0, c.1 + r.1),
            Self::Rect { x0, y0, x1, y1 } => (x0, y0, x1, y1),
            Self::Poly(pts) => {
                let mut x0 = f32::MAX;
                let mut y0 = f32::MAX;
                let mut x1 = f32::MIN;
                let mut y1 = f32::MIN;
                for &(x, y) in pts {
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x);
                    y1 = y1.max(y);
                }
                (x0, y0, x1, y1)
            }
            Self::Shade(_) => (0.0, 0.0, CW as f32, CH as f32),
        }
    }

    /// Whether a point of the cell (in the units of the font) is covered.
    fn contains(&self, x: f32, y: f32) -> bool {
        match *self {
            Self::Caps { ref segs, t } => segs
                .iter()
                .any(|&(a, b)| distance2(x, y, a, b) <= t * t / 4.0),
            Self::Disc { c, r } => {
                let (dx, dy) = ((x - c.0) / r.0, (y - c.1) / r.1);
                dx * dx + dy * dy <= 1.0
            }
            Self::Rect { x0, y0, x1, y1 } => x >= x0 && x < x1 && y >= y0 && y < y1,
            Self::Poly(pts) => inside_poly(x, y, pts),
            Self::Shade(kind) => {
                let (even_x, even_y) = (x.floor() as i32 % 2 == 0, y.floor() as i32 % 2 == 0);
                match kind {
                    1 => even_x && even_y,
                    2 => even_x == even_y,
                    _ => !(even_x && even_y),
                }
            }
        }
    }
}

/// The glyph of a character as the coverage of each pixel of a cell drawn with `scale` pixels
/// to a unit: row by row, 0 for none to 255 for the whole pixel. A character the font does not
/// know gets its empty frame.
pub(super) fn mask(c: char, bold: bool, italic: bool, scale: u32) -> Vec<u8> {
    // Text takes the weight; the shapes of the screen are drawn as they are
    let (prims, weight) = match glyph(c) {
        Some((prims, true)) => (prims, bold),
        Some((prims, false)) => (prims, false),
        None => (tofu(), false),
    };
    let scale = scale.max(1);
    let (w, h) = (CW * scale, CH * scale);
    let mut coverage = vec![0u32; (w * h) as usize];
    for prim in prims {
        let shape = Shape::of(prim, weight);
        let (bx0, by0, bx1, by1) = shape.bounds();
        // The pixels of the cell the shape touches; italics lean, so their box is wider
        let slack = if italic { 1.0 } else { 0.0 };
        let px0 = ((bx0 - slack).max(0.0) * scale as f32).floor() as u32;
        let px1 = ((bx1 + slack).max(0.0) * scale as f32).ceil() as u32;
        let py0 = ((by0 - slack).max(0.0) * scale as f32).floor() as u32;
        let py1 = ((by1 + slack).max(0.0) * scale as f32).ceil() as u32;
        for py in py0..py1.min(h) {
            for px in px0..px1.min(w) {
                let mut hits = 0;
                for sy in 0..SUB {
                    for sx in 0..SUB {
                        let x = (px as f32 + (sx as f32 + 0.5) / SUB as f32) / scale as f32;
                        let y = (py as f32 + (sy as f32 + 0.5) / SUB as f32) / scale as f32;
                        // Italic leans to the right, so a sample is read further left higher up
                        let x = if italic { x + (y - 12.5) * 0.2 } else { x };
                        if shape.contains(x, y) {
                            hits += 1;
                        }
                    }
                }
                let slot = &mut coverage[(py * w + px) as usize];
                if hits > *slot {
                    *slot = hits;
                }
            }
        }
    }
    coverage
        .iter()
        .map(|&h| (h * 255 / (SUB * SUB)) as u8)
        .collect()
}
