//! Crosshair library: built-in crosshairs drawn from a description, so they
//! stay sharp at every size, and validation of custom PNG files.
//!
//! Built-in crosshairs are not scaled as images: each one is described in
//! pixels from its centre (arm length, thickness, gap …) and drawn again for
//! the chosen size. Odd sides keep a true centre pixel with odd line widths,
//! even sides (the 2 px crosses) keep the centre between the two middle
//! pixels. Custom PNGs are scaled by whole numbers (nearest neighbour).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub const MAX_SIDE: u32 = 512;
pub const MAX_BYTES: u64 = 2 * 1024 * 1024;
/// Largest side of a rendered crosshair (built-in at a large size, or a custom
/// PNG times its scale).
pub const MAX_RENDER_SIDE: u32 = 1024;
/// Size range (factor of the reference size of a built-in crosshair).
pub const SIZE_MIN: f32 = 0.25;
pub const SIZE_MAX: f32 = 6.0;
/// Size of new installations: smaller than the reference images. Existing
/// settings keep their old size (see `Config::migrate`).
pub const SIZE_DEFAULT: f32 = 0.75;

#[derive(Debug, thiserror::Error)]
pub enum CrosshairError {
    #[error("file: {0}")]
    Io(#[from] std::io::Error),
    #[error("PNG: {0}")]
    Decode(#[from] png::DecodingError),
    #[error("writing PNG: {0}")]
    Encode(#[from] png::EncodingError),
    #[error("{0}")]
    Invalid(String),
}

/// RGBA image with drawing helpers.
struct Canvas {
    w: u32,
    h: u32,
    px: Vec<u8>,
}

impl Canvas {
    fn new(w: u32, h: u32) -> Self {
        Self {
            w,
            h,
            px: vec![0; (w * h * 4) as usize],
        }
    }
    fn set(&mut self, x: i32, y: i32, c: [u8; 4]) {
        if x < 0 || y < 0 || x as u32 >= self.w || y as u32 >= self.h {
            return;
        }
        let i = ((y as u32 * self.w + x as u32) * 4) as usize;
        self.px[i..i + 4].copy_from_slice(&c);
    }
    fn alpha(&self, x: i32, y: i32) -> u8 {
        if x < 0 || y < 0 || x as u32 >= self.w || y as u32 >= self.h {
            return 0;
        }
        self.px[((y as u32 * self.w + x as u32) * 4 + 3) as usize]
    }
    fn rect(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, c: [u8; 4]) {
        for y in y0..=y1 {
            for x in x0..=x1 {
                self.set(x, y, c);
            }
        }
    }
    /// Dark 1 px outline around all set pixels, visible on light and dark
    /// backgrounds; `a` is its opacity.
    fn outline_alpha(&mut self, a: u8) {
        let mut add = Vec::new();
        for y in 0..self.h as i32 {
            for x in 0..self.w as i32 {
                if self.alpha(x, y) == 0 {
                    let near = [(-1, 0), (1, 0), (0, -1), (0, 1)]
                        .iter()
                        .any(|(dx, dy)| self.alpha(x + dx, y + dy) > 0);
                    if near {
                        add.push((x, y));
                    }
                }
            }
        }
        for (x, y) in add {
            self.set(x, y, [0, 0, 0, a]);
        }
    }
    /// Sets every pixel whose offset from the image centre satisfies `hit`.
    /// The offsets are whole numbers on odd sides and halves on even sides.
    fn paint(&mut self, c: [u8; 4], hit: impl Fn(f32, f32) -> bool) {
        let (cx, cy) = ((self.w as f32 - 1.0) / 2.0, (self.h as f32 - 1.0) / 2.0);
        for y in 0..self.h as i32 {
            for x in 0..self.w as i32 {
                if hit(x as f32 - cx, y as f32 - cy) {
                    self.set(x, y, c);
                }
            }
        }
    }
    fn png(&self) -> Result<Vec<u8>, CrosshairError> {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, self.w, self.h);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut w = enc.write_header()?;
            w.write_image_data(&self.px)?;
        }
        Ok(out)
    }
}

const WHITE: [u8; 4] = [255, 255, 255, 255];
const GREEN: [u8; 4] = [80, 255, 120, 255];
const ORANGE: [u8; 4] = [0xFF, 0x66, 0x00, 255];
/// Opacity of the dark outline of the white classics.
const DARK_OUTLINE: u8 = 200;
/// Opacity of the dark outline of the coloured sets (light, only for contrast).
const LIGHT_OUTLINE: u8 = 140;
/// Small tolerance for the half-pixel comparisons.
const EPS: f32 = 1e-3;

/// How a built-in crosshair is drawn, in pixels from the centre at its
/// reference size (`side`).
#[derive(Debug, Clone, Copy, PartialEq)]
enum Shape {
    /// Filled square: |dx|, |dy| <= r.
    Dot { side: u32, r: f32 },
    /// Four arms from `lo` to `hi` (distance from the centre), `thick` pixels
    /// wide; `dash` leaves a free band in every arm; `centre` adds a centre
    /// dot of the arm width.
    Cross {
        side: u32,
        thick: u32,
        lo: f32,
        hi: f32,
        dash: Option<(f32, f32)>,
        centre: bool,
    },
    /// Circle of `radius` (pixel centres closer than `half` to it) and a
    /// centre dot.
    Ring { side: u32, radius: f32, half: f32 },
    /// The range ladder, drawn with its own scale (1.0 = 1440p).
    Ladder { scale: f32 },
}

/// A built-in crosshair of the library.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Builtin {
    /// File name in the library (stable, English).
    pub file: &'static str,
    /// File name before 1.4.0 (German), renamed on start.
    pub legacy: Option<&'static str>,
    shape: Shape,
    colour: [u8; 4],
    outline: u8,
}

/// Colour sets of the cross/dot crosshairs: file names (cross, small, tiny,
/// dashed, dot) and colour.
const SETS: [([&str; 5], [u8; 4]); 3] = [
    (
        [
            "cross-green.png",
            "cross-small-green.png",
            "cross-tiny-green.png",
            "cross-dashed-green.png",
            "dot-green.png",
        ],
        [0x00, 0xFF, 0x00, 255],
    ),
    (
        [
            "cross-magenta.png",
            "cross-small-magenta.png",
            "cross-tiny-magenta.png",
            "cross-dashed-magenta.png",
            "dot-magenta.png",
        ],
        [0xFF, 0x00, 0xFF, 255],
    ),
    (
        [
            "cross-red.png",
            "cross-small-red.png",
            "cross-tiny-red.png",
            "cross-dashed-red.png",
            "dot-red.png",
        ],
        [0xFF, 0x00, 0x00, 255],
    ),
];

/// File names before 1.4.0 (German) and their English names.
pub const LEGACY_NAMES: [(&str, &str); 4] = [
    ("punkt.png", "dot-white.png"),
    ("kreuz.png", "cross-white.png"),
    ("kreuz-punkt-gruen.png", "cross-dot-green.png"),
    ("kreis.png", "circle-white.png"),
];

/// New name of a crosshair file renamed in 1.4.0 (`None`: name unchanged).
pub fn renamed(file: &str) -> Option<&'static str> {
    LEGACY_NAMES
        .iter()
        .find(|(old, _)| old.eq_ignore_ascii_case(file))
        .map(|(_, new)| *new)
}

fn make_builtins() -> Vec<Builtin> {
    let b = |file, shape, colour, outline| Builtin {
        file,
        legacy: LEGACY_NAMES
            .iter()
            .find(|(_, n)| *n == file)
            .map(|(o, _)| *o),
        shape,
        colour,
        outline,
    };
    let mut v = vec![
        b(
            "dot-white.png",
            Shape::Dot { side: 9, r: 1.0 },
            WHITE,
            DARK_OUTLINE,
        ),
        b(
            "cross-white.png",
            Shape::Cross {
                side: 23,
                thick: 1,
                lo: 3.0,
                hi: 9.0,
                dash: None,
                centre: false,
            },
            WHITE,
            DARK_OUTLINE,
        ),
        b(
            "cross-dot-green.png",
            Shape::Cross {
                side: 23,
                thick: 1,
                lo: 3.0,
                hi: 8.0,
                dash: None,
                centre: true,
            },
            GREEN,
            DARK_OUTLINE,
        ),
        b(
            "circle-white.png",
            Shape::Ring {
                side: 25,
                radius: 9.0,
                half: 0.75,
            },
            WHITE,
            DARK_OUTLINE,
        ),
    ];
    // 2 px crosses on even sides: the centre lies between the two middle
    // pixels, as the centre of a monitor with an even resolution
    for (names, c) in SETS {
        let cross = |side, lo, hi, dash| Shape::Cross {
            side,
            thick: 2,
            lo,
            hi,
            dash,
            centre: false,
        };
        v.push(b(names[0], cross(32, 3.5, 14.5, None), c, LIGHT_OUTLINE));
        v.push(b(names[1], cross(24, 2.5, 10.5, None), c, LIGHT_OUTLINE));
        v.push(b(names[2], cross(12, 0.5, 4.5, None), c, LIGHT_OUTLINE));
        v.push(b(
            names[3],
            cross(32, 3.5, 14.5, Some((8.5, 9.5))),
            c,
            LIGHT_OUTLINE,
        ));
        v.push(b(names[4], Shape::Dot { side: 5, r: 1.0 }, c, 220));
    }
    v.push(b(
        "range-ladder-1440p.png",
        Shape::Ladder { scale: 1.0 },
        ORANGE,
        LIGHT_OUTLINE,
    ));
    v.push(b(
        "range-ladder-4k.png",
        Shape::Ladder { scale: 1.5 },
        ORANGE,
        LIGHT_OUTLINE,
    ));
    v
}

/// All built-in crosshairs.
pub fn builtins() -> &'static [Builtin] {
    static ALL: OnceLock<Vec<Builtin>> = OnceLock::new();
    ALL.get_or_init(make_builtins)
}

/// The built-in crosshair of that file name.
pub fn builtin(file: &str) -> Option<&'static Builtin> {
    builtins().iter().find(|b| b.file == file)
}

/// Nearest whole number of the wanted parity (odd/even), at least `min`; ties
/// go up.
fn with_parity(v: f32, odd: bool, min: u32) -> u32 {
    let n = v.round().max(0.0) as u32;
    let n = if (n % 2 == 1) == odd {
        n
    } else if v >= n as f32 {
        n + 1
    } else {
        n.saturating_sub(1)
    };
    let mut n = n.max(min);
    if (n % 2 == 1) != odd {
        n += 1;
    }
    n
}

/// Rounds a distance from the centre onto the pixel grid: whole numbers on
/// odd sides, halves on even sides.
fn snap(v: f32, odd: bool) -> f32 {
    if odd {
        v.round()
    } else {
        (v - 0.5).round() + 0.5
    }
}

/// Clamps a size factor into the allowed range (NaN = 1.0).
pub fn clamp_size(size: f32) -> f32 {
    if size.is_finite() {
        size.clamp(SIZE_MIN, SIZE_MAX)
    } else {
        1.0
    }
}

impl Builtin {
    /// Side length at the reference size (the larger side for the ladder).
    fn reference_side(&self) -> u32 {
        match self.shape {
            Shape::Dot { side, .. } | Shape::Cross { side, .. } | Shape::Ring { side, .. } => side,
            Shape::Ladder { scale } => {
                let (_, s) = range_ladder(scale);
                s.width.max(s.height)
            }
        }
    }

    /// Size factor actually used: clamped, and small enough for
    /// [`MAX_RENDER_SIDE`].
    pub fn effective_size(&self, size: f32) -> f32 {
        let s = clamp_size(size);
        let limit = MAX_RENDER_SIDE as f32 / self.reference_side() as f32;
        s.min(limit * 0.98)
    }

    fn canvas(&self, size: f32) -> Canvas {
        let f = self.effective_size(size);
        let c = self.colour;
        let mut k = match self.shape {
            Shape::Dot { side, r } => {
                let odd = side % 2 == 1;
                let s = with_parity(side as f32 * f, odd, 3);
                let k = (s as f32 - 1.0) / (side as f32 - 1.0);
                let r = snap(r * k, odd).max(if odd { 0.0 } else { 0.5 });
                let mut k = Canvas::new(s, s);
                k.paint(c, |dx, dy| dx.abs() <= r + EPS && dy.abs() <= r + EPS);
                k
            }
            Shape::Cross {
                side,
                thick,
                lo,
                hi,
                dash,
                centre,
            } => {
                let odd = side % 2 == 1;
                let s = with_parity(side as f32 * f, odd, if odd { 5 } else { 6 });
                let k = (s as f32 - 1.0) / (side as f32 - 1.0);
                let t = with_parity(thick as f32 * k, odd, if odd { 1 } else { 2 });
                let hw = (t as f32 - 1.0) / 2.0;
                let edge = (s as f32 - 1.0) / 2.0 - 1.0; // room for the outline
                let lo = snap(lo * k, odd).max(if odd { 0.0 } else { 0.5 });
                let hi = snap(hi * k, odd).min(edge).max(lo);
                let dash = dash
                    .map(|(a, b)| (snap(a * k, odd), snap(b * k, odd)))
                    .filter(|(a, b)| *a > lo + EPS && *b < hi - EPS && a <= b);
                let mut k = Canvas::new(s, s);
                let arm = |along: f32, across: f32| {
                    let a = along.abs();
                    across.abs() <= hw + EPS
                        && a >= lo - EPS
                        && a <= hi + EPS
                        && !dash.is_some_and(|(x, y)| a >= x - EPS && a <= y + EPS)
                };
                k.paint(c, |dx, dy| {
                    arm(dy, dx)
                        || arm(dx, dy)
                        || (centre && dx.abs() <= hw + EPS && dy.abs() <= hw + EPS)
                });
                k
            }
            Shape::Ring { side, radius, half } => {
                let s = with_parity(side as f32 * f, true, 5);
                let k = (s as f32 - 1.0) / (side as f32 - 1.0);
                let (radius, half) = (radius * k, (half * k).max(0.75));
                let dot = (with_parity(k, true, 1) as f32 - 1.0) / 2.0;
                let mut k = Canvas::new(s, s);
                k.paint(c, |dx, dy| {
                    ((dx * dx + dy * dy).sqrt() - radius).abs() < half
                        || (dx.abs() <= dot + EPS && dy.abs() <= dot + EPS)
                });
                k
            }
            Shape::Ladder { scale } => return range_ladder(scale * f).0,
        };
        k.outline_alpha(self.outline);
        k
    }

    /// PNG of the crosshair at `size` (factor of the reference size), with
    /// its width and height.
    pub fn render(&self, size: f32) -> Result<(Vec<u8>, u32, u32), CrosshairError> {
        let k = self.canvas(size);
        Ok((k.png()?, k.w, k.h))
    }
}

/// The built-in crosshairs at their reference size (file name → PNG), built
/// once.
fn reference_pngs() -> &'static HashMap<&'static str, Vec<u8>> {
    static REF: OnceLock<HashMap<&'static str, Vec<u8>>> = OnceLock::new();
    REF.get_or_init(|| {
        builtins()
            .iter()
            .filter_map(|b| b.render(1.0).ok().map(|(png, _, _)| (b.file, png)))
            .collect()
    })
}

/// A crosshair ready to draw: the PNG, its size and the whole-number scale
/// the window applies (1 for built-ins, which are drawn at their size).
#[derive(Debug, Clone, PartialEq)]
pub struct Rendered {
    pub png: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub scale: u32,
    /// Drawn from its description (sharp at every size).
    pub builtin: bool,
}

/// Whole-number scale of a custom PNG for a size factor: rounded, at least 1,
/// and small enough for [`MAX_RENDER_SIDE`].
pub fn custom_scale(size: f32, width: u32, height: u32) -> u32 {
    let wanted = clamp_size(size).round().max(1.0) as u32;
    let fit = (MAX_RENDER_SIDE / width.max(height).max(1)).max(1);
    wanted.min(fit).min(8)
}

/// Prepares a library file for drawing at `size`. A file that is one of the
/// built-in crosshairs (same name, unchanged content) is drawn again at that
/// size; any other PNG keeps its pixels and gets a whole-number scale.
pub fn render(file: &str, bytes: &[u8], size: f32) -> Result<Rendered, CrosshairError> {
    let (width, height) = inspect(bytes)?;
    if let Some(b) = builtin(file)
        && reference_pngs().get(b.file).is_some_and(|r| r == bytes)
    {
        let (png, width, height) = b.render(size)?;
        return Ok(Rendered {
            png,
            width,
            height,
            scale: 1,
            builtin: true,
        });
    }
    Ok(Rendered {
        png: bytes.to_vec(),
        width,
        height,
        scale: custom_scale(size, width, height),
        builtin: false,
    })
}

/// 3×5 pixel digits 1–9 (rows top to bottom, 3 bits each, MSB left).
const DIGITS: [[u8; 5]; 9] = [
    [0b010, 0b110, 0b010, 0b010, 0b111],
    [0b110, 0b001, 0b010, 0b100, 0b111],
    [0b110, 0b001, 0b010, 0b001, 0b110],
    [0b101, 0b101, 0b111, 0b001, 0b001],
    [0b111, 0b100, 0b110, 0b001, 0b110],
    [0b011, 0b100, 0b110, 0b101, 0b010],
    [0b111, 0b001, 0b010, 0b010, 0b010],
    [0b010, 0b101, 0b010, 0b101, 0b010],
    [0b010, 0b101, 0b011, 0b001, 0b110],
];

/// Geometry of the range ladder (for the tests): side lengths and the centre.
pub struct LadderSize {
    pub width: u32,
    pub height: u32,
    pub centre: (i32, i32),
}

/// Range ladder: horizontal line with alternating small/large dots, a diamond
/// with small arrows in the middle, below it a vertical ladder with ticks and
/// the numbers 1–9 (holdover aid, not calibrated to a weapon). The image is
/// filled up transparently above, so the diamond is the exact image centre.
/// `s`: scale, 1.0 for 1440p, 1.5 for 4K.
fn range_ladder(s: f32) -> (Canvas, LadderSize) {
    let r = |v: f32| (v * s).round() as i32;
    let half_line = r(90.0); // horizontal line: half length
    let step = r(18.0); // dots on the line
    let gap = r(7.0); // free space around the diamond
    let diamond = r(3.0);
    let rung = r(16.0); // distance of the ladder rungs
    let font = r(2.0).max(2); // pixel size of the digits
    let small = r(1.0).max(1);
    let large = r(2.0).max(2);
    // extent from the centre: right/left and down; up is filled symmetrically
    let half_w = (half_line + large + 2).max(r(10.0) + 4 * font + 2);
    let down = 9 * rung + 3 * font + 2;
    let (w, h) = (2 * half_w + 1, 2 * down + 1);
    let (cx, cy) = (half_w, down);
    let mut k = Canvas::new(w as u32, h as u32);
    // horizontal line, left and right of the diamond
    k.rect(cx - half_line, cy, cx - gap, cy, ORANGE);
    k.rect(cx + gap, cy, cx + half_line, cy, ORANGE);
    // dots: odd steps small, even steps large
    let mut n = 1;
    while n * step <= half_line {
        let d = if n % 2 == 0 { large } else { small };
        for x in [cx - n * step, cx + n * step] {
            k.rect(x - d, cy - d, x + d, cy + d, ORANGE);
        }
        n += 1;
    }
    // diamond in the middle
    for dy in -diamond..=diamond {
        let span = diamond - dy.abs();
        k.rect(cx - span, cy + dy, cx + span, cy + dy, ORANGE);
    }
    // small arrows pointing at the diamond (left ">" and right "<")
    let tip = diamond + r(2.0).max(2);
    for i in 0..=r(2.0).max(2) {
        for x in [cx - tip - i, cx + tip + i] {
            k.set(x, cy - i, ORANGE);
            k.set(x, cy + i, ORANGE);
        }
    }
    // vertical ladder below
    k.rect(cx, cy + gap, cx, cy + 9 * rung, ORANGE);
    for n in 1..=9 {
        let y = cy + n * rung;
        let half = if n % 2 == 1 { r(8.0) } else { r(5.0) };
        k.rect(cx - half, y, cx + half, y, ORANGE);
        // number to the right of the rung, vertically centred on it
        let (x0, y0) = (cx + r(10.0), y - (5 * font) / 2);
        for (row, bits) in DIGITS[n as usize - 1].iter().enumerate() {
            for col in 0..3 {
                if bits & (0b100 >> col) != 0 {
                    let (px, py) = (x0 + col * font, y0 + row as i32 * font);
                    k.rect(px, py, px + font - 1, py + font - 1, ORANGE);
                }
            }
        }
    }
    k.outline_alpha(LIGHT_OUTLINE);
    let size = LadderSize {
        width: w as u32,
        height: h as u32,
        centre: (cx, cy),
    };
    (k, size)
}

/// Default crosshairs at their reference size: (file name, PNG).
pub fn standard_crosshairs() -> Result<Vec<(String, Vec<u8>)>, CrosshairError> {
    builtins()
        .iter()
        .map(|b| b.render(1.0).map(|(png, _, _)| (b.file.to_owned(), png)))
        .collect()
}

/// Renames the library files of 1.3 and older (German names) to their
/// English names. A file is only renamed when the new name is free; if both
/// exist, the old file is removed only when it is the unchanged built-in
/// image (nothing of the user's is lost). Returns the renamed (old, new) pairs.
pub fn migrate_library(dir: &Path) -> Vec<(&'static str, &'static str)> {
    let mut done = Vec::new();
    for (old, new) in LEGACY_NAMES {
        let (from, to) = (dir.join(old), dir.join(new));
        if !from.is_file() {
            continue;
        }
        if !to.exists() {
            if std::fs::rename(&from, &to).is_ok() {
                done.push((old, new));
            }
        } else if let (Ok(a), Some(b)) = (std::fs::read(&from), reference_pngs().get(new))
            && &a == b
        {
            let _ = std::fs::remove_file(&from);
        }
    }
    done
}

/// Installs the default crosshairs into the library (existing files are kept;
/// files with the old German names are renamed first).
pub fn install_standard(dir: &Path) -> Result<(), CrosshairError> {
    std::fs::create_dir_all(dir)?;
    migrate_library(dir);
    for (name, bytes) in standard_crosshairs()? {
        let p = dir.join(name);
        if !p.exists() {
            std::fs::write(p, bytes)?;
        }
    }
    Ok(())
}

/// Validates a PNG (format, size) and returns width/height.
pub fn inspect(bytes: &[u8]) -> Result<(u32, u32), CrosshairError> {
    if bytes.len() as u64 > MAX_BYTES {
        return Err(CrosshairError::Invalid("file too large (max. 2 MB)".into()));
    }
    let dec = png::Decoder::new(std::io::Cursor::new(bytes));
    let reader = dec.read_info()?;
    let info = reader.info();
    if info.width == 0 || info.height == 0 || info.width > MAX_SIDE || info.height > MAX_SIDE {
        return Err(CrosshairError::Invalid(format!(
            "size {}x{} not allowed (max. {MAX_SIDE}x{MAX_SIDE})",
            info.width, info.height
        )));
    }
    Ok((info.width, info.height))
}

/// PNG files of the library, sorted.
pub fn list(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| {
                    p.is_file()
                        && p.extension()
                            .and_then(|e| e.to_str())
                            .is_some_and(|e| e.eq_ignore_ascii_case("png"))
                })
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

/// Copies a custom PNG into the library (after validation) and returns the file name.
pub fn import(src: &Path, dir: &Path) -> Result<String, CrosshairError> {
    let bytes = std::fs::read(src)?;
    inspect(&bytes)?;
    let stem = src
        .file_stem()
        .map(|s| crate::voicepack::slug(&s.to_string_lossy()))
        .unwrap_or_else(|| "crosshair".into());
    std::fs::create_dir_all(dir)?;
    let mut name = format!("{stem}.png");
    let mut i = 2;
    while dir.join(&name).exists() {
        name = format!("{stem}-{i}.png");
        i += 1;
    }
    std::fs::write(dir.join(&name), bytes)?;
    Ok(name)
}

/// Window position (physical pixels) so the image sits exactly centred on the monitor.
/// Odd remainders are rounded down; `offset` corrects games that centre 1 px off.
pub fn centered_position(
    monitor_pos: (i32, i32),
    monitor_size: (u32, u32),
    window_size: (u32, u32),
    offset: (i32, i32),
) -> (i32, i32) {
    let x = monitor_pos.0 + (monitor_size.0 as i32 - window_size.0 as i32).div_euclid(2) + offset.0;
    let y = monitor_pos.1 + (monitor_size.1 as i32 - window_size.1 as i32).div_euclid(2) + offset.1;
    (x, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(bytes: &[u8]) -> (u32, u32, Vec<u8>) {
        let mut r = png::Decoder::new(std::io::Cursor::new(bytes))
            .read_info()
            .unwrap();
        let mut buf = vec![0; r.output_buffer_size().unwrap()];
        let info = r.next_frame(&mut buf).unwrap();
        (info.width, info.height, buf)
    }

    fn alpha(px: &[u8], w: u32, x: u32, y: u32) -> u8 {
        px[((y * w + x) * 4 + 3) as usize]
    }

    // ---- the drawing code of 1.3.1, to prove the reference size is unchanged

    fn legacy_cross(side: i32, gap: i32, dash: i32, c: [u8; 4]) -> Canvas {
        let mut k = Canvas::new(side as u32, side as u32);
        let m = side / 2;
        let (outer, inner) = (1, m - 1 - gap / 2);
        let mut arm = |from: i32, to: i32| {
            k.rect(m - 1, from, m, to, c);
            k.rect(m - 1, side - 1 - to, m, side - 1 - from, c);
            k.rect(from, m - 1, to, m, c);
            k.rect(side - 1 - to, m - 1, side - 1 - from, m, c);
        };
        if dash > 0 {
            let len = inner - outer + 1;
            let seg = (len - dash) / 2;
            arm(outer, outer + seg - 1);
            arm(inner - seg + 1, inner);
        } else {
            arm(outer, inner);
        }
        k.outline_alpha(LIGHT_OUTLINE);
        k
    }

    fn legacy_all() -> Vec<(&'static str, Vec<u8>)> {
        let mut out = Vec::new();
        let mut c = Canvas::new(9, 9);
        c.rect(3, 3, 5, 5, WHITE);
        c.outline_alpha(200);
        out.push(("punkt.png", c.png().unwrap()));
        let mut c = Canvas::new(23, 23);
        c.rect(11, 2, 11, 8, WHITE);
        c.rect(11, 14, 11, 20, WHITE);
        c.rect(2, 11, 8, 11, WHITE);
        c.rect(14, 11, 20, 11, WHITE);
        c.outline_alpha(200);
        out.push(("kreuz.png", c.png().unwrap()));
        let mut c = Canvas::new(23, 23);
        c.rect(11, 3, 11, 8, GREEN);
        c.rect(11, 14, 11, 19, GREEN);
        c.rect(3, 11, 8, 11, GREEN);
        c.rect(14, 11, 19, 11, GREEN);
        c.rect(11, 11, 11, 11, GREEN);
        c.outline_alpha(200);
        out.push(("kreuz-punkt-gruen.png", c.png().unwrap()));
        let mut c = Canvas::new(25, 25);
        for y in 0..25 {
            for x in 0..25 {
                let d = ((x as f32 - 12.0).powi(2) + (y as f32 - 12.0).powi(2)).sqrt();
                if (d - 9.0).abs() < 0.75 {
                    c.set(x, y, WHITE);
                }
            }
        }
        c.set(12, 12, WHITE);
        c.outline_alpha(200);
        out.push(("kreis.png", c.png().unwrap()));
        let names = ["green", "magenta", "red"];
        for (i, (_, col)) in SETS.iter().enumerate() {
            let n = names[i];
            let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
            out.push((
                leak(format!("cross-{n}.png")),
                legacy_cross(32, 6, 0, *col).png().unwrap(),
            ));
            out.push((
                leak(format!("cross-small-{n}.png")),
                legacy_cross(24, 4, 0, *col).png().unwrap(),
            ));
            out.push((
                leak(format!("cross-tiny-{n}.png")),
                legacy_cross(12, 0, 0, *col).png().unwrap(),
            ));
            out.push((
                leak(format!("cross-dashed-{n}.png")),
                legacy_cross(32, 6, 2, *col).png().unwrap(),
            ));
            let mut d = Canvas::new(5, 5);
            d.rect(1, 1, 3, 3, *col);
            d.outline_alpha(220);
            out.push((leak(format!("dot-{n}.png")), d.png().unwrap()));
        }
        out
    }

    #[test]
    fn reference_size_matches_the_old_images_pixel_for_pixel() {
        for (old_name, old) in legacy_all() {
            let file = renamed(old_name).unwrap_or(old_name);
            let b = builtin(file).unwrap_or_else(|| panic!("{file} missing"));
            let (png, _, _) = b.render(1.0).unwrap();
            assert_eq!(decode(&png), decode(&old), "{file}");
            // existing library files are recognised as built-in
            assert!(render(file, &old, 1.0).unwrap().builtin, "{file}");
        }
    }

    #[test]
    fn standard_pngs_are_valid_and_centered() {
        let all = standard_crosshairs().unwrap();
        assert_eq!(all.len(), 4 + 3 * 5 + 2);
        for (name, bytes) in &all {
            inspect(bytes).unwrap();
            assert!(!name.contains("kreuz") && !name.contains("punkt") && !name.contains("kreis"));
        }
    }

    /// Every built-in at many sizes: mirror symmetric in both axes (centre =
    /// image centre), same parity as the reference, line width of the same
    /// parity, within the size limit, and not empty.
    #[test]
    fn every_size_is_sharp_and_centred() {
        let mut sizes: Vec<f32> = (0..=23).map(|i| SIZE_MIN + i as f32 * 0.25).collect();
        sizes.extend([0.3, 0.55, 0.75, 1.1, 1.35, 2.2, 3.7]);
        for b in builtins() {
            let ladder = matches!(b.shape, Shape::Ladder { .. });
            let (rw, rh, _) = decode(&b.render(1.0).unwrap().0);
            for &s in &sizes {
                let (png, w, h) = b.render(s).unwrap();
                let (dw, dh, px) = decode(&png);
                assert_eq!((dw, dh), (w, h), "{} @ {s}", b.file);
                assert!(
                    w <= MAX_RENDER_SIDE && h <= MAX_RENDER_SIDE,
                    "{} @ {s}",
                    b.file
                );
                assert!(px.chunks(4).any(|p| p[3] == 255), "{} @ {s}: empty", b.file);
                if ladder {
                    assert_eq!((w % 2, h % 2), (1, 1), "{} @ {s}", b.file);
                    continue;
                }
                assert_eq!(w, h, "{} @ {s}", b.file);
                assert_eq!(w % 2, rw % 2, "{} @ {s}: parity", b.file);
                assert_eq!(h % 2, rh % 2);
                for y in 0..h {
                    for x in 0..w {
                        let a = alpha(&px, w, x, y);
                        assert_eq!(a, alpha(&px, w, w - 1 - x, y), "{} @ {s}: {x},{y}", b.file);
                        assert_eq!(a, alpha(&px, w, x, h - 1 - y), "{} @ {s}: {x},{y}", b.file);
                    }
                }
            }
        }
    }

    #[test]
    fn smaller_default_and_growing_sizes() {
        let b = builtin("cross-dot-green.png").unwrap();
        let side = |s| b.render(s).unwrap().1;
        assert_eq!(side(1.0), 23);
        assert!(side(SIZE_DEFAULT) < 23, "{}", side(SIZE_DEFAULT));
        assert_eq!(side(SIZE_DEFAULT) % 2, 1);
        let mut last = 0;
        for i in 1..=24 {
            let s = side(i as f32 * 0.25);
            assert!(s >= last, "sizes never shrink when the factor grows");
            last = s;
        }
        // line widths stay odd on odd sides: 1 px at 1.0, 3 px at 3.0
        let (_, w, _) = b.render(3.0).unwrap();
        let (_, _, px) = decode(&b.render(3.0).unwrap().0);
        let c = w / 2;
        let y = c - 15;
        let row: Vec<bool> = (0..w)
            .map(|x| px[((y * w + x) * 4) as usize + 1] == 255 && alpha(&px, w, x, y) == 255)
            .collect();
        let lit = row.iter().filter(|v| **v).count();
        assert_eq!(lit % 2, 1, "{row:?}");
        assert!(row[c as usize]);
    }

    #[test]
    fn custom_pngs_scale_by_whole_numbers() {
        let mut c = Canvas::new(10, 10);
        c.set(0, 0, WHITE);
        let png = c.png().unwrap();
        let r = render("mine.png", &png, 2.4).unwrap();
        assert!(!r.builtin);
        assert_eq!((r.width, r.height, r.scale), (10, 10, 2));
        assert_eq!(render("mine.png", &png, 0.3).unwrap().scale, 1);
        assert_eq!(custom_scale(6.0, 300, 300), 3);
        // a changed file with a built-in name is drawn as it is
        let r = render("dot-white.png", &png, 3.0).unwrap();
        assert!(!r.builtin && r.scale == 3);
    }

    #[test]
    fn parity_helpers() {
        assert_eq!(with_parity(2.0, true, 1), 3);
        assert_eq!(with_parity(17.25, true, 3), 17);
        assert_eq!(with_parity(18.0, true, 3), 19);
        assert_eq!(with_parity(23.9, false, 6), 24);
        assert_eq!(with_parity(0.2, false, 6), 6);
        assert_eq!(snap(2.4, true), 2.0);
        assert_eq!(snap(2.4, false), 2.5);
        assert_eq!(clamp_size(f32::NAN), 1.0);
        assert_eq!(clamp_size(100.0), SIZE_MAX);
    }

    #[test]
    fn range_ladder_centre() {
        for (s, file) in [
            (1.0, "range-ladder-1440p.png"),
            (1.5, "range-ladder-4k.png"),
        ] {
            let (canvas, size) = range_ladder(s);
            let (w, h, px) = decode(&canvas.png().unwrap());
            assert_eq!((w, h), (size.width, size.height), "{file}");
            assert_eq!(w % 2, 1, "{file}: odd width");
            assert_eq!(h % 2, 1, "{file}: odd height");
            assert_eq!(size.centre, ((w / 2) as i32, (h / 2) as i32), "{file}");
            let (cx, cy) = (w / 2, h / 2);
            let i = ((cy * w + cx) * 4) as usize;
            assert_eq!(&px[i..i + 4], &ORANGE, "{file}: centre pixel");
            let top = cy - 8 * s as u32;
            assert!(
                (0..top).all(|y| (0..w).all(|x| alpha(&px, w, x, y) == 0)),
                "{file}"
            );
            for x in 0..w {
                assert_eq!(
                    alpha(&px, w, x, cy),
                    alpha(&px, w, w - 1 - x, cy),
                    "{file}: {x}"
                );
            }
            let rung = (16.0 * s).round() as u32;
            assert_eq!(alpha(&px, w, cx, cy + 9 * rung), 255, "{file}");
            assert!(w <= MAX_SIDE && h <= MAX_SIDE);
        }
    }

    #[test]
    fn rejects_non_png_and_huge() {
        assert!(inspect(b"not a png").is_err());
        let mut c = Canvas::new(600, 4);
        c.set(0, 0, WHITE);
        assert!(inspect(&c.png().unwrap()).is_err());
    }

    #[test]
    fn centering_math() {
        assert_eq!(
            centered_position((1920, 0), (2560, 1440), (23, 23), (0, 0)),
            (1920 + 1268, 708)
        );
        assert_eq!(
            centered_position((0, 0), (1920, 1080), (9, 9), (1, -1)),
            (955 + 1, 535 - 1)
        );
    }

    #[test]
    fn import_list_and_rename() {
        let dir = std::env::temp_dir().join(format!("ps2t-xh-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // a 1.3 library: old German names, one of them changed by the user
        let legacy = legacy_all();
        std::fs::write(dir.join("punkt.png"), &legacy[0].1).unwrap();
        std::fs::write(dir.join("kreuz.png"), b"user data").unwrap();
        std::fs::write(dir.join("kreis.png"), &legacy[3].1).unwrap();
        std::fs::write(dir.join("circle-white.png"), &legacy[3].1).unwrap();
        install_standard(&dir).unwrap();
        assert!(!dir.join("punkt.png").exists() && dir.join("dot-white.png").exists());
        // renamed, content kept
        assert_eq!(
            std::fs::read(dir.join("cross-white.png")).unwrap(),
            b"user data"
        );
        // duplicate of the built-in image removed
        assert!(!dir.join("kreis.png").exists());
        assert_eq!(list(&dir).len(), standard_crosshairs().unwrap().len());
        let name = import(&dir.join("dot-white.png"), &dir).unwrap();
        assert_eq!(name, "dot-white-2.png");
        assert_eq!(
            renamed("KREUZ-PUNKT-GRUEN.png"),
            Some("cross-dot-green.png")
        );
        assert_eq!(renamed("cross-green.png"), None);
        let _ = std::fs::remove_dir_all(dir);
    }
}
