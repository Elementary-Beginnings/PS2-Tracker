//! Reads the capture of the base the player is at from the picture of the game
//! while the in-game map is closed: the lines around the minimap at the bottom
//! left show the name of the base, the time left, and a bar with the holder on
//! the left, the attacker on the right and an arrow for whom the time runs.
//!
//! Places are measured from the bottom left in a picture 1440 pixels high. The
//! text is white in one font; it is compared letter by letter with samples
//! from the game and the result with the names of the bases of the continent.

use crate::map_screen::{Frame, Reading, Timer, allowed, base_names, glow_of};
use crate::territory::Owners as Zones;

/// Part of the picture that is needed, from the bottom left.
#[must_use]
pub fn part(w: usize, h: usize) -> (usize, usize) {
    let s = 1.25 * (h as f32 / 1440.0).max(1.0);
    (((340.0 * s) as usize).min(w), ((660.0 * s) as usize).min(h))
}

/// What could be read of the lines around the minimap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Lines {
    /// The base the player is at.
    pub region: Option<u32>,
    pub secs: Option<u16>,
    pub bar: Option<Bar>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bar {
    pub holder: u8,
    /// `None`: its part of the bar is too small.
    pub attacker: Option<u8>,
    /// The holder is taking the base back.
    pub back: bool,
}

/// `f`: the `part` of a picture `full_h` pixels high.
#[must_use]
pub fn lines(f: &Frame, full_h: usize, zone: u32) -> Lines {
    let s = full_h as f32 / 1440.0;
    let mut sizes = vec![s];
    for more in [1.0, 0.8 * s, 1.2 * s] {
        if sizes.iter().all(|x| (x / more - 1.0).abs() > 0.05) {
            sizes.push(more);
        }
    }
    sizes
        .into_iter()
        .map(|s| Lines {
            region: name(f, s, zone),
            secs: time(f, s),
            bar: bar(f, s),
        })
        .max_by_key(|l| {
            u8::from(l.region.is_some()) + u8::from(l.secs.is_some()) + u8::from(l.bar.is_some())
        })
        .unwrap_or_default()
}

impl Lines {
    /// The capture, if base and time were read and the bar agrees with Census
    /// and the lattice. In front of something bright the bar cannot be read;
    /// then it is open for whom the time runs.
    #[must_use]
    pub fn reading(&self, zone: u32, zones: &Zones) -> Option<Reading> {
        let owners = zones.get(&zone)?;
        let (region, secs) = (self.region?, self.secs?);
        let held = *owners.get(&region)?;
        let fits = |by: u8| by != held && allowed(zone, owners, region, by);
        let leader = match self.bar {
            Some(b) if b.holder != held || b.attacker.is_some_and(|by| !fits(by)) => return None,
            Some(b) if b.back => Some(held),
            Some(b) => b.attacker,
            None if (1..=3).any(fits) => None,
            None => return None,
        };
        Some(Reading {
            region,
            state: Timer::Running {
                secs: Some(secs),
                leader,
            },
            ring: 1.0,
            text: 1.0,
        })
    }
}

const NX: usize = 8;
const NY: usize = 10;

/// White parts of a rectangle: 0 background, 1 text.
struct Field {
    w: usize,
    h: usize,
    v: Vec<f32>,
}

impl Field {
    /// `x`, `y`: left and right, upper and lower edge; `y` from the bottom.
    fn of(f: &Frame, s: f32, x: [f32; 2], y: [f32; 2]) -> Option<Self> {
        let px = |v: f32| (v * s).round().max(0.0) as usize;
        let (x0, x1) = (px(x[0]), px(x[1]).min(f.w));
        let (y0, y1) = (f.h.checked_sub(px(y[0]))?, f.h.checked_sub(px(y[1]))?);
        if x1 <= x0 + 4 || y1 <= y0 + 4 {
            return None;
        }
        let mut v = Vec::with_capacity((x1 - x0) * (y1 - y0));
        for y in y0..y1 {
            for p in f.rgb[3 * (y * f.w + x0)..3 * (y * f.w + x1)]
                .as_chunks::<3>()
                .0
            {
                v.push(f32::from(p[0].min(p[1]).min(p[2])));
            }
        }
        let mut sorted = v.clone();
        sorted.sort_by(f32::total_cmp);
        let (lo, hi) = (sorted[v.len() / 2], sorted[v.len() * 98 / 100]);
        if hi - lo < 60.0 {
            return None;
        }
        for v in &mut v {
            *v = ((*v - lo) / (hi - lo)).clamp(0.0, 1.0);
        }
        Some(Self {
            w: x1 - x0,
            h: y1 - y0,
            v,
        })
    }
    fn at(&self, x: usize, y: usize) -> f32 {
        self.v[y * self.w + x]
    }
    /// Letters: connected columns brighter than `limit` that are about as high
    /// as the others.
    fn glyphs(&self, limit: f32, high: f32) -> Vec<Glyph> {
        let mut all = Vec::new();
        let mut from = None;
        for x in 0..=self.w {
            let ink = x < self.w && (0..self.h).any(|y| self.at(x, y) > limit);
            match (ink, from) {
                (true, None) => from = Some(x),
                (false, Some(a)) => {
                    from = None;
                    let mut rows = (0..self.h).filter(|y| (a..x).any(|x| self.at(x, *y) > 0.4));
                    if let Some(top) = rows.next() {
                        let end = rows.next_back().unwrap_or(top) + 1;
                        if (0.72..1.35).contains(&((end - top) as f32 / high)) {
                            self.split(a, x, top, end, &mut all);
                        }
                    }
                }
                _ => {}
            }
        }
        all
    }
    /// Letters that touch (T and A) are cut where the least ink is.
    fn split(&self, x0: usize, x1: usize, y0: usize, y1: usize, all: &mut Vec<Glyph>) {
        let (wide, high) = ((x1 - x0) as f32, (y1 - y0) as f32);
        // far wider: no text
        if wide <= 1.05 * high || wide > 6.0 * high {
            all.push(self.glyph(x0, x1, y0, y1));
            return;
        }
        let ink = |x: usize| (y0..y1).map(|y| self.at(x, y)).sum::<f32>();
        // not at the edge: no letter but I is narrower than half its height
        let edge = ((0.45 * high) as usize).max(1);
        let cut = (x0 + edge..x1 - edge).min_by(|a, b| ink(*a).total_cmp(&ink(*b)));
        let cut = cut.unwrap_or((x0 + x1) / 2);
        self.split(x0, cut, y0, y1, all);
        self.split(cut, x1, y0, y1, all);
    }
    /// The letter in `NX` × `NY` cells, mean 0, length 1.
    fn glyph(&self, x0: usize, x1: usize, y0: usize, y1: usize) -> Glyph {
        const N: usize = 4;
        let mut cells = [0.0f32; NX * NY];
        for (i, c) in cells.iter_mut().enumerate() {
            for j in 0..N * N {
                let u = ((i % NX) as f32 + ((j % N) as f32 + 0.5) / N as f32) / NX as f32;
                let v = ((i / NX) as f32 + ((j / N) as f32 + 0.5) / N as f32) / NY as f32;
                *c += self.at(
                    x0 + (u * (x1 - x0) as f32) as usize,
                    y0 + (v * (y1 - y0) as f32) as usize,
                );
            }
        }
        let mean = cells.iter().sum::<f32>() / cells.len() as f32;
        for c in &mut cells {
            *c -= mean;
        }
        let len = cells.iter().map(|c| c * c).sum::<f32>().sqrt().max(1e-3);
        for c in &mut cells {
            *c /= len;
        }
        Glyph {
            from: x0,
            to: x1,
            high: (y1 - y0) as f32,
            cells,
        }
    }
}

struct Glyph {
    from: usize,
    to: usize,
    high: f32,
    cells: [f32; NX * NY],
}

impl Glyph {
    /// How well it is that letter or digit (index in `GLYPHS`), at most 1.
    fn like(&self, n: usize) -> f32 {
        let (wide, cells) = &GLYPHS[n];
        let same = self
            .cells
            .iter()
            .zip(cells)
            .map(|(a, b)| a * f32::from(*b) / 250.0)
            .sum::<f32>();
        same - 0.8 * ((self.to - self.from) as f32 / self.high - wide).abs()
    }
}

const LIMITS: [f32; 5] = [0.35, 0.5, 0.65, 0.75, 0.85];

/// The base whose name is written at the bottom of the minimap.
fn name(f: &Frame, s: f32, zone: u32) -> Option<u32> {
    let field = Field::of(f, s, [42.0, 330.0], [63.0, 40.0])?;
    LIMITS
        .iter()
        .filter_map(|l| {
            let g = field.glyphs(*l, 10.0 * s);
            if g.len() < 3 {
                return None;
            }
            let (mut best, mut next) = ((0.0, 0), 0.0f32);
            for (region, names) in base_names(zone) {
                // the sign of the faction before the name can look like a letter
                let v = names
                    .iter()
                    .map(|n| alike(&g, n).max(alike(&g[1..], n)))
                    .fold(0.0, f32::max);
                if v > best.0 {
                    next = best.0;
                    best = (v, *region);
                } else {
                    next = next.max(v);
                }
            }
            let ahead = best.0 - next;
            (best.0 >= NAME && ahead >= CLEAR || best.0 >= FAIR && ahead >= 2.0 * CLEAR)
                .then_some(best)
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|b| b.1)
}
const NAME: f32 = 0.62;
const CLEAR: f32 = 0.1;
/// Small text, but no other name comes near.
const FAIR: f32 = 0.5;

/// Mean match of the letters with a name; letters may be missing or too many.
fn alike(g: &[Glyph], name: &[usize]) -> f32 {
    const GAP: f32 = -0.3;
    if g.len().abs_diff(name.len()) > 3 {
        return 0.0;
    }
    let mut row: Vec<f32> = (0..=name.len()).map(|i| i as f32 * GAP).collect();
    for g in g {
        let mut diagonal = row[0];
        row[0] += GAP;
        for (i, n) in name.iter().enumerate() {
            let v = (diagonal + g.like(*n)).max(row[i].max(row[i + 1]) + GAP);
            diagonal = std::mem::replace(&mut row[i + 1], v);
        }
    }
    row[name.len()] / g.len().max(name.len()) as f32
}

/// Time left in seconds.
fn time(f: &Frame, s: f32) -> Option<u16> {
    let field = Field::of(f, s, [225.0, 320.0], [597.0, 562.0])?;
    LIMITS
        .iter()
        .filter_map(|l| {
            let g = field.glyphs(*l, 13.0 * s);
            // a shield can stand in front of the time
            let [.., a, b, c, d] = g.as_slice() else {
                return None;
            };
            // the colon
            let gap = |a: &Glyph, b: &Glyph| b.from as f32 - a.to as f32;
            if gap(b, c) < 1.5 * gap(a, b).max(gap(c, d)).max(1.0) {
                return None;
            }
            let (mut worst, mut sum) = (1.0f32, 0.0);
            let mut n = [0u16; 4];
            for (n, (g, max)) in n.iter_mut().zip([(a, 1), (b, 9), (c, 5), (d, 9)]) {
                let (v, best) = (0..=max)
                    .map(|n| (g.like(usize::from(n)), n))
                    .max_by(|a, b| a.0.total_cmp(&b.0))?;
                worst = worst.min(v);
                sum += v / 4.0;
                *n = best;
            }
            (worst >= DIGIT && sum >= DIGITS)
                .then_some(((n[0] * 10 + n[1]) * 60 + n[2] * 10 + n[3], sum))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|t| t.0)
}
const DIGIT: f32 = 0.4;
const DIGITS: f32 = 0.6;

fn bar(f: &Frame, s: f32) -> Option<Bar> {
    let at = |v: f32| (v * s).round() as usize;
    let mid = f.h.checked_sub(at(618.5))?;
    let reach = at(5.0);
    if mid < reach || mid + reach >= f.h || at(275.0) >= f.w {
        return None;
    }
    let px = |x: usize, y: usize| {
        let at = 3 * (y * f.w + x);
        [f.rgb[at], f.rgb[at + 1], f.rgb[at + 2]]
    };
    let white = |x: usize, y: usize, limit: u8| px(x, y).iter().all(|v| *v > limit);
    // the white frame: a column that is bright from top to bottom
    let frame = |x: &usize| (mid - reach..=mid + reach).all(|y| white(*x, y, 95));
    let x0 = (at(36.0)..at(72.0)).rfind(frame)? + 2;
    let x1 = (at(240.0)..at(275.0)).find(frame)?.checked_sub(1)?;
    let mean = |from: usize, to: usize| {
        let mut sum = [0.0f32; 3];
        for x in from..to {
            for (s, v) in sum.iter_mut().zip(px(x, mid)) {
                *s += f32::from(v);
            }
        }
        glow_of(sum.map(|v| v / (to - from).max(1) as f32))
    };
    // the arrow: white, its tip in the middle row
    let first = |y: usize| (x0..x1).find(|x| white(*x, y, 150));
    let tip = first(mid)?;
    let (up, down) = (first(mid - reach)?, first(mid + reach)?);
    let ends = (up + down) as f32 / 2.0;
    if up.abs_diff(down) > reach || (ends - tip as f32).abs() < 1.2 * s {
        return None;
    }
    let left = tip.min(up).checked_sub(at(2.0)).filter(|x| *x > x0 + 2);
    let right = (tip.max(up)..x1).find(|x| !white(*x, mid, 110))? + at(3.0);
    let holder = mean(x0, left?)?;
    let attacker = (right + 2 <= x1).then(|| mean(right, x1)).flatten();
    (attacker != Some(holder)).then_some(Bar {
        holder,
        attacker,
        back: tip as f32 > ends,
    })
}

/// Indexes in `GLYPHS` of the letters and digits of a name.
pub(crate) fn letters(name: &str) -> Vec<usize> {
    name.chars()
        .filter_map(|c| c.to_digit(36))
        .map(|d| d as usize)
        .collect()
}

/// 0–9 and A–Z: width to height, and `NX` × `NY` cells (mean 0, length 250).
#[rustfmt::skip]
const GLYPHS: [(f32, [i16; NX * NY]); 36] = [
    (0.69, [-40, -15, 19, 36, 35, 19, -12, -38, -5, 35, 13, -12, -12, 12, 35, 3, 14, 34, -23, -40, -40, -20, 27, 21, 15, 33, -24, -40, -40, -20, 26, 20, 15, 33, -25, -41, -42, -22, 26, 21, 14, 33, -26, -42, -42, -22, 25, 21, 14, 33, -25, -41, -41, -21, 26, 22, 15, 34, -25, -41, -41, -21, 26, 21, 2, 36, 0, -28, -28, -1, 35, 9, -31, 4, 34, 41, 41, 34, 6, -30]), // 0
    (0.67, [-2, 18, 27, -11, -23, -36, -37, -37, 58, 65, 59, 13, -11, -36, -36, -36, 11, 15, 30, 9, -14, -39, -39, -39, 0, 3, 21, 5, -16, -40, -40, -40, 0, 3, 22, 6, -15, -39, -38, -38, 1, 4, 25, 12, -9, -33, -33, -33, 4, 8, 26, 17, -4, -29, -30, -30, 18, 20, 22, 25, 7, -33, -15, -15, 20, 22, 10, 16, 8, -3, 30, -7, 30, 41, 40, 39, 38, 43, 49, -5]), // 1
    (0.67, [-37, -11, 15, 24, 24, 14, -13, -37, -7, 39, 25, 8, 10, 26, 38, -9, 22, 34, -21, -36, -35, -20, 35, 19, -15, -15, -30, -33, -33, -21, 35, 21, -34, -34, -34, -28, -16, 12, 39, 1, -37, -18, 9, 27, 38, 26, -3, -35, -18, 35, 35, 8, -20, -31, -36, -37, 4, 39, -14, -37, -37, -37, -37, -37, 4, 40, 8, -4, -5, -5, -7, -16, 0, 44, 45, 44, 44, 44, 40, 17]), // 2
    (0.62, [-27, 2, 21, 26, 25, 17, -10, -32, 13, 41, 27, 10, 15, 33, 41, -8, 14, 7, -29, -40, -40, -9, 37, 11, -32, -36, -39, -40, -39, -4, 39, 4, -40, -32, 7, 22, 29, 39, 31, -18, -40, -34, -6, 4, 9, 26, 30, -10, -37, -40, -40, -40, -39, -14, 31, 16, 6, -9, -35, -40, -40, -19, 30, 21, 23, 34, 6, -10, -7, 15, 38, 4, -20, 19, 40, 42, 42, 36, 5, -29]), // 3
    (0.62, [-32, -32, 8, 23, -31, -30, 23, 11, -32, -17, 35, 4, -32, -28, 34, 21, -32, 24, 31, -26, -32, -28, 34, 21, -23, 35, 14, -31, -32, -28, 34, 20, 11, 35, -17, -32, -32, -28, 34, 21, 31, 33, 13, 13, 13, 15, 36, 20, 32, 35, 35, 35, 35, 35, 37, 21, -23, -22, -22, -22, -22, -18, 35, 21, -32, -32, -32, -32, -32, -28, 34, 21, -32, -32, -32, -32, -32, -29, 33, 20]), // 4
    (0.67, [-15, 24, 28, 27, 25, 15, 11, -22, 0, 47, 25, 14, 13, 6, 5, -24, 0, 42, -9, -38, -38, -38, -38, -38, 0, 44, 1, -24, -29, -34, -38, -38, -8, 39, 42, 44, 44, 33, 9, -29, -36, -27, -27, -25, -8, 1, 33, 4, -33, -38, -41, -40, -24, -22, 25, 15, 1, 3, -31, -33, -24, -23, 33, 20, 4, 45, 14, -4, -12, 0, 48, 12, -30, 6, 34, 36, 36, 38, 22, -27]), // 5
    (0.67, [-34, 1, 23, 28, 27, 14, -18, -43, 12, 36, 14, -5, 2, 24, 34, -18, 27, 15, -33, -46, -44, -20, 14, -9, 29, 12, -31, -42, -42, -41, -39, -39, 30, 24, 20, 29, 31, 18, -13, -39, 29, 36, 8, -8, -4, 18, 34, -10, 28, 13, -35, -48, -46, -20, 29, 10, 27, 12, -36, -48, -46, -22, 28, 11, 17, 31, -7, -27, -22, 6, 34, -4, -24, 17, 36, 36, 37, 33, 4, -36]), // 6
    (0.67, [8, 27, 27, 27, 27, 27, 27, 27, 15, 40, 40, 40, 40, 41, 47, 48, -25, -25, -25, -25, -25, -6, 42, 16, -25, -25, -25, -25, -25, 38, 34, -14, -25, -25, -25, -25, -1, 48, 15, -24, -25, -25, -25, -22, 31, 44, -8, -25, -25, -25, -25, -4, 45, 27, -23, -25, -25, -25, -18, 28, 41, -15, -25, -25, -25, -25, 6, 48, -2, -25, -25, -25, -25, -25, 33, 33, -19, -25, -25, -25]), // 7
    (0.66, [-43, -8, 18, 28, 27, 15, -14, -49, -11, 35, 4, -19, -16, 8, 32, -16, 6, 36, -28, -47, -44, -24, 36, -1, -4, 36, -7, -38, -35, -3, 36, -7, -28, 23, 34, 24, 25, 34, 22, -28, 3, 34, -3, -14, -13, -2, 31, -1, 20, 34, -31, -46, -45, -30, 34, 11, 20, 32, -34, -49, -49, -32, 34, 12, 2, 36, -1, -23, -22, 1, 36, -4, -44, 1, 30, 37, 38, 29, -1, -45]), // 8
    (0.70, [-41, 1, 23, 30, 29, 15, -17, -48, 13, 33, 3, -18, -11, 15, 29, -20, 33, 18, -25, -43, -39, -11, 33, 1, 34, 19, -21, -37, -34, -8, 33, 5, 24, 34, -4, -24, -18, 9, 37, 5, -18, 21, 37, 39, 34, 35, 36, 3, -43, -43, -41, -39, -38, -13, 33, 0, -18, -16, -37, -45, -42, -14, 32, -1, 10, 31, -11, -36, -29, 2, 32, -10, -28, 18, 35, 35, 36, 33, 6, -41]), // 9
    (0.71, [-31, -31, -22, 32, 23, -26, -32, -32, -31, -31, -1, 40, 43, -13, -30, -32, -31, -30, 22, 23, 40, 13, -28, -31, -31, -22, 37, 5, 27, 33, -21, -31, -31, -3, 39, -17, 6, 41, -7, -30, -29, 24, 23, -25, -18, 38, 14, -29, -22, 40, 41, 33, 33, 44, 31, -25, -2, 41, 4, -3, -3, 11, 41, -11, 22, 27, -26, -31, -31, -22, 34, 17, 34, 4, -30, -32, -32, -30, 15, 29]), // A
    (0.69, [12, 31, 30, 30, 25, 10, -19, -46, 18, 30, -21, -21, -10, 25, 25, -30, 18, 27, -42, -44, -42, -3, 31, -22, 18, 27, -41, -43, -40, 5, 29, -27, 18, 33, 10, 10, 22, 35, 2, -40, 18, 28, -30, -31, -21, 14, 33, -10, 18, 27, -43, -45, -44, -36, 29, 8, 18, 27, -43, -45, -44, -35, 30, 8, 18, 31, -13, -14, -7, 17, 34, -8, 10, 29, 29, 28, 23, 15, -12, -42]), // B
    (0.69, [-25, 15, 36, 40, 39, 36, 17, -20, 12, 42, 4, -16, -16, 4, 43, 16, 25, 33, -22, -32, -33, -27, 30, 23, 26, 32, -23, -33, -33, -32, -24, -23, 26, 32, -23, -33, -33, -33, -33, -33, 26, 32, -23, -33, -33, -33, -33, -32, 26, 32, -23, -33, -33, -31, -7, -5, 25, 33, -21, -32, -33, -26, 34, 26, 9, 41, 10, -10, -9, 11, 44, 13, -27, 10, 33, 36, 35, 32, 8, -25]), // C
    (0.67, [26, 26, 27, 27, 25, 21, 3, -32, 34, 4, -20, -20, -16, 0, 31, 21, 34, -4, -33, -33, -33, -33, 19, 30, 34, -4, -33, -33, -33, -33, 17, 30, 34, -4, -33, -33, -33, -33, 18, 30, 34, -4, -33, -33, -33, -33, 18, 30, 34, -4, -33, -33, -33, -33, 17, 30, 34, -4, -33, -33, -33, -33, 18, 30, 34, -4, -33, -33, -29, -11, 29, 27, 34, 34, 34, 34, 33, 28, 13, -25]), // D
    (0.58, [22, 32, 32, 31, 31, 31, 29, 7, 31, 32, -7, -16, -17, -17, -18, -25, 31, 29, -21, -34, -35, -36, -36, -36, 31, 29, -19, -31, -31, -32, -33, -34, 31, 37, 22, 19, 19, 19, 15, -16, 31, 34, 2, -8, -8, -8, -11, -28, 31, 29, -21, -34, -35, -35, -36, -36, 31, 29, -22, -35, -35, -36, -36, -36, 31, 31, -9, -18, -18, -19, -19, -22, 27, 36, 35, 34, 34, 34, 33, 19]), // E
    (0.73, [3, 51, 48, 48, 48, 48, 45, 3, 5, 51, 1, -9, -9, -9, -9, -18, 5, 50, -13, -24, -24, -24, -24, -24, 5, 50, -13, -24, -24, -24, -24, -24, 5, 51, 35, 32, 32, 32, 29, -15, 5, 51, -4, -14, -14, -14, -15, -23, 5, 50, -13, -24, -24, -24, -24, -24, 5, 50, -13, -24, -24, -24, -24, -24, 5, 50, -13, -24, -24, -24, -24, -24, 4, 49, -13, -24, -24, -24, -24, -24]), // F
    (0.65, [-30, 2, 22, 30, 28, 22, 0, -30, 12, 37, 8, -16, -14, 8, 38, 4, 24, 30, -32, -38, -38, -36, 28, 17, 25, 29, -34, -38, -38, -37, -26, -27, 25, 29, -34, -38, -37, -37, -37, -36, 24, 29, -34, -11, 33, 33, 33, 13, 25, 29, -34, -30, -18, -17, 29, 19, 24, 30, -33, -38, -38, -35, 28, 18, 16, 37, 0, -26, -24, -2, 36, 7, -25, 14, 32, 34, 33, 32, 12, -23]), // G
    (0.69, [23, 0, -36, -37, -37, -26, 27, 9, 32, 8, -35, -36, -35, -23, 37, 18, 33, 9, -33, -34, -33, -22, 37, 19, 33, 11, -29, -31, -30, -20, 37, 19, 33, 36, 26, 26, 26, 27, 39, 19, 33, 19, -11, -12, -11, -2, 37, 19, 32, 9, -32, -33, -32, -21, 37, 19, 32, 9, -33, -34, -33, -22, 37, 19, 32, 8, -35, -35, -34, -23, 37, 18, 18, 1, -37, -36, -36, -29, 25, 11]), // H
    (0.15, [-85, -63, -42, -35, -32, -37, -56, -81, -19, 1, 20, 28, 31, 26, 6, -21, -18, 1, 20, 28, 31, 26, 6, -20, -18, 1, 20, 28, 31, 26, 6, -20, -18, 1, 20, 28, 31, 26, 6, -20, -18, 1, 20, 28, 31, 26, 6, -20, -18, 1, 20, 28, 31, 26, 6, -20, -18, 1, 20, 28, 31, 26, 6, -20, -19, 1, 20, 28, 31, 26, 6, -20, -51, -29, -7, 1, 4, -3, -27, -55]), // I
    (0.58, [-24, -24, -24, -24, -24, -22, 40, 40, -24, -24, -24, -24, -24, -20, 40, 40, -24, -24, -24, -24, -24, -20, 40, 40, -24, -24, -24, -24, -24, -19, 40, 40, -24, -24, -24, -24, -24, -19, 40, 40, -24, -24, -24, -24, -24, -19, 40, 40, 0, -5, -24, -24, -24, -18, 40, 40, 40, 28, -22, -22, -21, -15, 40, 40, 25, 40, 10, -1, -1, 17, 40, 33, -19, 16, 32, 38, 38, 32, 13, -16]), // J
    (0.65, [31, 0, -30, -30, -27, 2, 24, -21, 43, 7, -30, -30, 9, 41, 5, -30, 43, 7, -30, -4, 41, 22, -26, -30, 43, 7, -11, 35, 0, -27, -30, -30, 43, 20, 41, 15, -30, -30, -30, -30, 43, 24, 43, 23, -30, -30, -30, -30, 43, 7, -12, 34, 15, -20, -30, -30, 43, 7, -30, -9, 39, 34, -16, -30, 43, 7, -30, -30, -7, 37, 25, -28, 31, 1, -30, -30, -30, -9, 27, 0]), // K
    (0.56, [36, 30, -10, -21, -23, -23, -23, -23, 42, 35, -8, -21, -23, -23, -23, -23, 42, 35, -8, -21, -23, -23, -23, -23, 42, 35, -8, -21, -23, -23, -23, -23, 42, 35, -8, -21, -23, -23, -23, -23, 42, 35, -8, -21, -23, -23, -23, -23, 42, 35, -8, -20, -23, -23, -23, -23, 42, 35, -8, -20, -23, -23, -23, -23, 42, 38, 3, -6, -8, -8, -8, -12, 39, 44, 45, 45, 45, 45, 45, 29]), // L
    (0.84, [21, -12, -38, -38, -38, -38, -3, 25, 29, 19, -37, -38, -38, -33, 30, 33, 29, 36, -23, -38, -38, -13, 37, 33, 29, 31, 12, -35, -37, 15, 24, 33, 29, 5, 35, -26, -29, 32, -1, 33, 29, -12, 20, 5, 2, 12, -9, 33, 29, -14, -11, 27, 29, -13, -9, 33, 29, -15, -34, 25, 30, -34, -10, 33, 29, -15, -37, -20, -20, -37, -10, 33, 25, -18, -38, -38, -38, -37, -14, 29]), // M
    (0.69, [14, 17, -32, -47, -49, -42, 5, 18, 22, 37, 7, -39, -48, -40, 14, 24, 23, 35, 34, -18, -43, -39, 15, 25, 23, 15, 26, 11, -33, -36, 16, 25, 23, 8, -13, 25, -5, -29, 16, 25, 24, 8, -34, 3, 26, -6, 19, 25, 25, 8, -37, -28, 20, 23, 30, 25, 25, 8, -37, -44, -11, 27, 39, 25, 23, 8, -37, -45, -39, 2, 34, 25, 14, -5, -42, -46, -46, -32, 15, 13]), // N
    (0.70, [-30, 8, 29, 35, 35, 31, 11, -26, 12, 36, 2, -19, -21, 2, 36, 13, 23, 25, -29, -40, -40, -32, 21, 26, 23, 23, -30, -40, -40, -34, 19, 26, 23, 23, -30, -40, -40, -34, 19, 26, 23, 22, -30, -40, -40, -34, 19, 26, 23, 23, -30, -40, -40, -34, 19, 26, 22, 24, -28, -39, -40, -32, 21, 26, 10, 34, 4, -14, -15, 5, 38, 12, -28, 7, 28, 32, 33, 30, 9, -29]), // O
    (0.70, [20, 36, 39, 39, 37, 28, 3, -30, 29, 21, -7, -12, -4, 21, 41, 5, 29, 13, -25, -32, -31, -17, 33, 24, 29, 13, -25, -32, -31, -19, 32, 25, 29, 14, -23, -30, -24, 0, 39, 15, 29, 42, 41, 41, 43, 41, 21, -25, 29, 23, -5, -11, -15, -24, -31, -32, 29, 14, -24, -32, -32, -32, -32, -32, 29, 14, -24, -32, -32, -32, -32, -32, 25, 10, -25, -32, -32, -32, -32, -32]), // P
    (0.70, [-27, -3, 33, 39, 39, 32, -8, -27, -24, 43, 18, -12, -12, 22, 34, -27, -20, 46, -3, -27, -27, 2, 41, -27, -20, 46, -3, -27, -27, 2, 41, -27, -20, 46, -3, -27, -27, 2, 41, -27, -20, 46, -3, -27, -27, 2, 41, -27, -22, 46, 2, -27, -27, 7, 39, -27, -27, 24, 43, 31, 32, 44, 14, -27, -27, -27, -11, -3, 41, 12, -27, -27, -27, -27, -27, -27, 3, 41, -22, -27]), // Q
    (0.67, [14, 30, 30, 31, 29, 22, 1, -34, 22, 25, -17, -21, -17, 8, 36, 7, 22, 22, -36, -41, -42, -33, 22, 23, 22, 22, -36, -42, -42, -35, 19, 23, 22, 25, -22, -26, -22, -4, 33, 12, 22, 36, 27, 26, 33, 33, 4, -29, 22, 23, -28, -30, 10, 34, -17, -41, 22, 22, -36, -41, -26, 30, 14, -37, 22, 22, -36, -42, -39, 1, 33, -19, 21, 21, -37, -42, -42, -30, 26, 13]), // R
    (0.65, [-28, 10, 30, 34, 32, 29, 11, -21, 12, 38, -1, -27, -27, -4, 35, 21, 23, 32, -24, -39, -40, -33, 22, 24, 14, 40, 6, -27, -36, -37, -32, -28, -28, 9, 30, 34, 22, 4, -18, -36, -40, -38, -33, -18, 7, 30, 39, 9, -16, -19, -37, -39, -37, -23, 31, 31, 30, 20, -32, -40, -40, -34, 23, 32, 22, 36, -4, -25, -25, -5, 34, 25, -25, 12, 33, 35, 34, 31, 11, -19]), // S
    (0.69, [31, 49, 50, 51, 51, 50, 49, 38, -10, -4, 0, 42, 42, 4, -3, -8, -23, -23, -18, 37, 36, -14, -21, -22, -23, -23, -18, 36, 37, -13, -22, -23, -23, -23, -19, 36, 36, -15, -21, -23, -23, -23, -19, 36, 36, -15, -22, -22, -23, -23, -18, 36, 36, -16, -23, -23, -23, -23, -19, 36, 36, -15, -22, -22, -23, -24, -19, 36, 35, -16, -23, -23, -24, -24, -19, 32, 32, -17, -23, -23]), // T
    (0.73, [13, 27, -24, -36, -36, -29, 10, 27, 18, 31, -23, -36, -36, -28, 14, 31, 18, 31, -23, -36, -36, -27, 14, 31, 18, 31, -23, -36, -36, -27, 14, 31, 18, 31, -22, -36, -36, -27, 14, 31, 18, 31, -22, -36, -36, -27, 14, 31, 18, 32, -22, -36, -36, -27, 14, 31, 17, 34, -21, -36, -36, -26, 16, 31, 3, 43, 12, -13, -14, 2, 38, 18, -27, 12, 38, 41, 41, 40, 20, -18]), // U
    (0.69, [38, 14, -27, -27, -27, -27, 10, 41, 17, 38, -27, -27, -27, -27, 29, 23, -10, 43, -9, -27, -27, -20, 42, -14, -25, 35, 19, -27, -27, 13, 34, -26, -27, 23, 36, -21, -18, 36, 21, -27, -27, 1, 46, -5, 10, 45, 2, -27, -27, -21, 45, 12, 33, 46, -16, -27, -27, -27, 24, 31, 45, 30, -26, -27, -27, -27, -3, 45, 45, -5, -27, -27, -27, -27, -21, 37, 28, -22, -27, -27]), // V
    (1.10, [14, 2, -37, 4, 23, -23, -25, 45, -13, 13, -34, 14, 40, -19, -10, 42, -30, 21, -32, 24, 48, -13, 1, 20, -32, 21, -27, 26, 39, 4, 9, 1, -33, 19, -23, 23, 29, 29, 13, -13, -34, 17, -4, 16, 11, 49, 17, -18, -35, 10, 30, 6, -9, 52, 24, -27, -37, 0, 52, -7, -30, 51, 26, -37, -38, -12, 51, -22, -37, 25, 14, -39, -39, -31, -1, -36, -39, -20, -21, -39]), // W
    (0.89, [6, 32, -4, -35, -35, -27, 26, 21, -20, 29, 35, -24, -32, 28, 34, -16, -35, -1, 36, 12, 7, 36, 13, -35, -35, -33, 31, 33, 22, 34, -24, -35, -35, -35, -1, 32, 35, 17, -30, -35, -35, -35, -1, 32, 35, 17, -30, -35, -35, -21, 36, 26, 22, 33, -4, -27, -35, 12, 36, 1, -10, 36, 28, -27, -16, 36, 25, -35, -35, 12, 26, -2, 19, 25, -14, -35, -35, -30, 22, 27]), // X
    (0.70, [34, 34, -16, -25, -25, -23, 20, 31, 8, 51, 5, -24, -24, -3, 49, 2, -21, 41, 37, -24, -14, 33, 36, -13, -25, 1, 51, 0, 11, 49, 11, -23, -25, -18, 34, 40, 46, 34, -21, -24, -25, -24, -5, 53, 38, -7, -24, -24, -25, -25, -22, 42, 27, -19, -24, -24, -25, -25, -22, 42, 27, -19, -24, -24, -25, -25, -22, 42, 27, -19, -24, -24, -25, -25, -23, 39, 26, -20, -24, -24]), // Y
    (0.62, [-22, 36, 36, 36, 36, 36, 36, -19, -24, 6, 7, 7, 7, 34, 44, -20, -26, -26, -26, -26, -11, 43, 14, -26, -26, -26, -26, -23, 33, 34, -23, -26, -26, -26, -26, 13, 44, -9, -26, -26, -26, -26, -11, 43, 11, -26, -26, -26, -26, -24, 32, 30, -25, -26, -26, -26, -26, 10, 43, -12, -26, -26, -26, -26, -15, 43, 31, -1, -1, -1, -1, -20, -5, 44, 44, 44, 44, 44, 44, -8]), // Z
];

#[cfg(test)]
mod tests {
    use super::*;

    /// A name as it would be read without any fault.
    fn written(name: &[usize]) -> Vec<Glyph> {
        name.iter()
            .map(|n| Glyph {
                from: 0,
                to: (GLYPHS[*n].0 * 100.0) as usize,
                high: 100.0,
                cells: GLYPHS[*n].1.map(|c| f32::from(c) / 250.0),
            })
            .collect()
    }

    #[test]
    fn names_are_told_apart() {
        let (mut all, mut clear) = (0, 0);
        for zone in [2, 4, 6, 8, 344] {
            for (region, names) in base_names(zone) {
                for name in names {
                    let g = written(name);
                    let of = |names: &Vec<Vec<usize>>| {
                        names.iter().map(|n| alike(&g, n)).fold(0.0, f32::max)
                    };
                    let own = of(names);
                    let next = base_names(zone)
                        .iter()
                        .filter(|(r, _)| r != region)
                        .map(|(_, n)| of(n))
                        .fold(0.0, f32::max);
                    assert!(own > next, "{zone} {region}");
                    all += 1;
                    clear += usize::from(own - next >= CLEAR);
                }
            }
        }
        assert!(clear * 100 >= all * 90, "{clear} of {all}");
    }

    #[test]
    fn a_missing_letter_does_no_harm() {
        let crown = letters("The Crown");
        let mut g = written(&crown);
        g.remove(3);
        assert!(alike(&g, &crown) > NAME);
        assert!(alike(&g, &letters("The Ascent")) < NAME - CLEAR);
    }

    /// Parts of two screenshots (5120 × 1440), everything but the lines black.
    #[test]
    fn reads_the_lines_of_real_pictures() {
        let crown = include_bytes!("../tests/fixtures/hud/crown.png").as_slice();
        let jord = include_bytes!("../tests/fixtures/hud/jord.png").as_slice();
        // The Crown: VS attacks TR; Jord Amp Station: TR takes it back from VS
        for (png, zone, region, secs, leader) in [(crown, 2, 2306, 522, 1), (jord, 8, 18253, 50, 3)]
        {
            let mut r = png::Decoder::new(std::io::Cursor::new(png))
                .read_info()
                .unwrap();
            let mut rgb = vec![0; r.output_buffer_size().unwrap()];
            let i = r.next_frame(&mut rgb).unwrap();
            let f = Frame {
                w: i.width as usize,
                h: i.height as usize,
                rgb,
            };
            let all = lines(&f, 1438, zone);
            assert_eq!((all.region, all.secs), (Some(region), Some(secs)));
            let taken = |lines: Lines, held: u8| {
                // every other base belongs to VS
                let mut own: std::collections::BTreeMap<u32, u8> =
                    base_names(zone).iter().map(|(r, _)| (*r, 1)).collect();
                own.insert(region, held);
                lines.reading(zone, &[(zone, own)].into())
            };
            let state = |leader| Timer::Running {
                secs: Some(secs),
                leader,
            };
            assert_eq!(taken(all, 3).unwrap().state, state(Some(leader)));
            // Census has another holder: not that base or not up to date
            assert!(taken(all, 2).is_none());
            // the bar in front of something bright
            let no_bar = Lines { bar: None, ..all };
            assert_eq!(taken(no_bar, 3).unwrap().state, state(None));
        }
    }

    #[test]
    fn a_picture_without_the_lines_gives_nothing() {
        let (w, h) = part(2560, 1440);
        let zones: Zones = [(2, [(2306, 3)].into())].into();
        for rgb in [
            [90u8, 110, 140].repeat(w * h),
            (0..w * h)
                .flat_map(|i| [if i % 7 < 3 { 255u8 } else { 20 }; 3])
                .collect(),
        ] {
            assert!(
                lines(&Frame { w, h, rgb }, 1440, 2)
                    .reading(2, &zones)
                    .is_none()
            );
        }
    }
}
