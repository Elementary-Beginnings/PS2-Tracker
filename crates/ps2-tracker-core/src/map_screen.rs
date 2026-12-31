//! Reads the capture timers from a picture of the in-game map.
//!
//! Nothing publishes where a capture is under way; the game shows it on its own
//! map: a ring around the base and the time left. Input is a picture of the
//! game window, output the bases with a running timer. Pure functions: the
//! picture is neither stored nor sent.
//!
//! 1. [`locate`] finds the continent: the owners are known, so the coloured
//!    territories are matched against the picture (place and scale).
//! 2. [`read`] looks at every base for the ring and reads the four digits.
//! 3. [`Timers`] joins the readings of several pictures.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

/// An RGB picture, 3 bytes per pixel, rows from the top.
#[derive(Clone)]
pub struct Frame {
    pub w: usize,
    pub h: usize,
    pub rgb: Vec<u8>,
}

/// Region → faction (1 VS, 2 NC, 3 TR).
pub type Owners = BTreeMap<u32, u8>;

/// Where a continent lies in the picture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fit {
    pub zone: u32,
    /// Centre of the continent, pixels.
    pub x: f32,
    pub y: f32,
    /// Side of the continent (8192 m), pixels.
    pub side: f32,
    /// Size of the symbols; 1 = small bases with a radius of 7.7 pixels,
    /// 0 = not measured yet.
    pub ui: f32,
    /// Share of the territory with the expected colour minus the wrong ones.
    pub score: f32,
}

/// What the map shows at one base.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reading {
    pub region: u32,
    pub state: Timer,
    /// Share of the ring that is visible, 0..1.
    pub ring: f32,
    /// How well the digits match, 0..1.
    pub text: f32,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timer {
    /// The base is visible and has no timer.
    None,
    /// Seconds left (`None`: not readable) and the faction the time runs for.
    Running {
        secs: Option<u16>,
        leader: Option<u8>,
    },
    /// Covered by other symbols or outside the picture.
    Hidden,
}

const SIDE_M: f32 = 8192.0;
const WARPGATE: u32 = 7;
/// Below this the picture does not show the map.
pub const MIN_SCORE: f32 = 0.6;
/// Radius of the white line around the symbol of a base.
const ICON: f32 = 7.73;
const ICON_BIG: f32 = 11.85;
/// Digits: left edges from the middle, size of a digit, middle of the text
/// below the middle of the symbol.
const DIGIT_X: [f32; 4] = [-10.6, -5.5, 1.7, 6.8];
const DIGIT_W: f32 = 4.0;
const DIGIT_H: f32 = 6.0;
const TEXT_Y: f32 = 11.2;
/// With all points of a base held no timer starts with more than this. With
/// fewer points it runs slower and shows more (The Crown: 8:42), so more
/// counts if the digits are read with certainty.
const USUAL: u16 = 330;
const LONGEST: u16 = 1199;
const CERTAIN: f32 = 0.8;
const NX: usize = 5;
const NY: usize = 7;
/// Mean brightness of each digit (5 × 7 samples, mean 0, length 1).
const DIGITS: [[f32; NX * NY]; 10] = [
    [
        0.05, 0.23, 0.15, 0.20, 0.14, 0.12, -0.02, -0.32, -0.14, 0.15, 0.10, -0.06, -0.36, -0.19,
        0.14, 0.10, -0.07, -0.37, -0.19, 0.14, 0.11, -0.05, -0.35, -0.16, 0.15, 0.07, 0.11, -0.07,
        0.04, 0.14, -0.12, 0.11, 0.15, 0.14, -0.04,
    ],
    [
        0.11, 0.29, 0.28, -0.05, -0.20, -0.10, 0.03, 0.21, -0.06, -0.23, -0.21, -0.06, 0.19, -0.06,
        -0.24, -0.23, -0.07, 0.18, -0.06, -0.24, -0.24, -0.08, 0.18, -0.07, -0.24, -0.08, 0.09,
        0.27, 0.09, -0.10, 0.07, 0.17, 0.23, 0.17, 0.03,
    ],
    [
        0.13, 0.23, 0.17, 0.22, 0.13, 0.05, -0.18, -0.31, -0.04, 0.19, -0.27, -0.33, -0.24, 0.06,
        0.16, -0.16, 0.05, 0.12, 0.07, -0.10, 0.09, 0.07, -0.12, -0.23, -0.31, 0.20, 0.13, -0.07,
        -0.10, -0.16, 0.07, 0.17, 0.14, 0.13, 0.01,
    ],
    [
        0.16, 0.20, 0.17, 0.25, 0.01, -0.07, -0.25, -0.29, 0.04, 0.09, -0.30, -0.05, 0.16, 0.25,
        -0.05, -0.33, -0.17, 0.01, 0.19, 0.03, -0.17, -0.28, -0.26, 0.04, 0.13, 0.07, 0.01, -0.04,
        0.13, 0.07, -0.03, 0.16, 0.19, 0.12, -0.16,
    ],
    [
        -0.14, 0.22, -0.07, 0.09, 0.13, 0.03, 0.13, -0.18, 0.07, 0.14, 0.16, -0.03, -0.26, 0.06,
        0.13, 0.23, 0.05, -0.05, 0.18, 0.15, 0.05, 0.04, 0.05, 0.23, 0.14, -0.27, -0.25, -0.20,
        0.10, 0.12, -0.35, -0.33, -0.29, -0.06, -0.04,
    ],
    [
        0.24, 0.18, 0.10, 0.04, -0.08, 0.21, -0.07, -0.26, -0.31, -0.33, 0.20, 0.27, 0.25, 0.11,
        -0.17, -0.15, -0.16, -0.11, 0.10, 0.03, -0.09, -0.29, -0.29, 0.03, 0.08, 0.10, 0.02, -0.01,
        0.13, 0.03, 0.0, 0.13, 0.15, 0.07, -0.15,
    ],
    [
        0.16, 0.18, 0.16, 0.17, 0.0, 0.21, -0.29, -0.35, -0.13, -0.03, 0.24, 0.0, -0.03, -0.09,
        -0.23, 0.26, -0.07, -0.15, 0.08, 0.09, 0.20, -0.32, -0.39, -0.02, 0.14, 0.18, -0.01, -0.06,
        0.12, 0.12, -0.04, 0.01, 0.0, 0.0, -0.10,
    ],
    [
        0.08, 0.14, 0.18, 0.35, 0.05, -0.23, -0.20, -0.10, 0.24, -0.03, -0.22, -0.14, 0.05, 0.18,
        -0.09, -0.20, -0.03, 0.27, 0.03, -0.15, -0.10, 0.10, 0.32, -0.12, -0.19, 0.07, 0.21, 0.13,
        -0.17, -0.19, 0.10, 0.12, -0.08, -0.18, -0.18,
    ],
    [
        0.17, 0.19, 0.18, 0.17, -0.20, 0.10, -0.31, -0.35, -0.01, -0.11, 0.09, 0.15, 0.16, 0.09,
        -0.23, 0.12, 0.01, -0.02, 0.09, -0.16, 0.13, -0.23, -0.29, 0.03, -0.07, 0.15, -0.05, -0.09,
        0.07, -0.10, 0.04, 0.25, 0.25, 0.06, -0.29,
    ],
    [
        0.21, 0.31, 0.29, 0.21, -0.19, 0.06, -0.32, -0.28, 0.13, -0.10, 0.13, -0.18, -0.16, 0.21,
        -0.08, 0.02, 0.09, 0.13, 0.27, -0.08, -0.15, -0.13, -0.06, 0.20, -0.10, -0.08, -0.17,
        -0.11, 0.14, -0.15, 0.02, 0.05, 0.07, 0.04, -0.24,
    ],
];

#[derive(Deserialize)]
struct RawRegion {
    id: u32,
    n: String,
    t: u32,
    p: Option<[f32; 2]>,
    o: Vec<Vec<[f32; 2]>>,
}
#[derive(Deserialize)]
struct RawContinent {
    regions: Vec<RawRegion>,
    links: Vec<[usize; 2]>,
}
struct Base {
    id: u32,
    at: [f32; 2],
    big: bool,
}
struct Continent {
    zone: u32,
    bases: Vec<Base>,
    /// Lattice: pairs of regions.
    links: Vec<[u32; 2]>,
    /// Names as `hud::letters`, with and without the kind of the base.
    names: Vec<(u32, Vec<Vec<usize>>)>,
    /// Sample points (0..1 from the top left) and their region, 0 = no land.
    points: Vec<([f32; 2], u32)>,
}

/// "Oshur Vast Expanse": empty sea along the edge.
const SEA_FRAME: u32 = 18347;

static CONTINENTS: LazyLock<Vec<Continent>> = LazyLock::new(|| {
    let raw: HashMap<u32, RawContinent> =
        serde_json::from_str(include_str!("../../../src/lib/map/regions.json")).unwrap_or_default();
    let mut all: Vec<Continent> = raw
        .into_iter()
        .map(|(zone, c)| {
            const N: i16 = 32;
            let mut points = Vec::new();
            for iy in 0..N {
                for ix in 0..N {
                    let at = [
                        (f32::from(ix) + 0.5) / f32::from(N),
                        (f32::from(iy) + 0.5) / f32::from(N),
                    ];
                    let (e, n) = ((at[0] - 0.5) * SIDE_M, (0.5 - at[1]) * SIDE_M);
                    let r = c
                        .regions
                        .iter()
                        .find(|r| r.id != SEA_FRAME && inside(&r.o, e, n));
                    points.push((at, r.map_or(0, |r| r.id)));
                }
            }
            let bases = c
                .regions
                .iter()
                .filter(|r| r.t != 0 && r.t != WARPGATE)
                .filter_map(|r| {
                    Some(Base {
                        id: r.id,
                        at: r.p?,
                        big: matches!(r.t, 2 | 3 | 4 | 11 | 12 | 14 | 16),
                    })
                })
                .collect();
            let links = c
                .links
                .iter()
                .filter_map(|[a, b]| Some([c.regions.get(*a)?.id, c.regions.get(*b)?.id]))
                .collect();
            let names = c
                .regions
                .iter()
                .filter(|r| r.t != 0 && r.t != WARPGATE)
                .map(|r| {
                    let kind = match r.t {
                        // 16: Jord on Esamir
                        2 | 16 => " Amp Station",
                        3 => " Bio Lab",
                        4 => " Tech Plant",
                        _ => return (r.id, vec![crate::hud::letters(&r.n)]),
                    };
                    let long = crate::hud::letters(&format!("{}{kind}", r.n));
                    (r.id, vec![crate::hud::letters(&r.n), long])
                })
                .collect();
            Continent {
                zone,
                bases,
                links,
                names,
                points,
            }
        })
        .collect();
    all.sort_by_key(|c| c.zone);
    all
});

/// Even-odd rule over all outlines.
fn inside(loops: &[Vec<[f32; 2]>], x: f32, y: f32) -> bool {
    let mut hit = false;
    for l in loops {
        for (i, a) in l.iter().enumerate() {
            let b = l[(i + 1) % l.len()];
            if (a[1] > y) != (b[1] > y) && x < (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]) + a[0] {
                hit = !hit;
            }
        }
    }
    hit
}

/// Faction whose territory has this colour, 0 = none.
fn faction_of(r: f32, g: f32, b: f32) -> u8 {
    let max = r.max(g).max(b);
    if max < 60.0 {
        0
    } else if r > 1.4 * g && r > 1.4 * b {
        3
    } else if b > 1.45 * r && g > 1.15 * r && b > 1.15 * g {
        2
    } else if b > 1.2 * g && r > 1.05 * g && b >= r {
        1
    } else {
        0
    }
}

/// The colours of the picture as factions, one value per cell.
pub struct Grid {
    cell: f32,
    w: usize,
    h: usize,
    of: Vec<u8>,
}

impl Grid {
    /// Rows a coarse grid needs: enough to tell whether the map is open.
    pub fn rows(h: usize) -> impl Iterator<Item = usize> {
        let cell = (h / 108).max(1);
        (0..h / cell).map(move |i| i * cell + cell / 2)
    }

    /// From the rows of [`Grid::rows`], each `w` pixels RGB.
    pub fn from_rows<'a>(w: usize, h: usize, rows: impl Iterator<Item = &'a [u8]>) -> Self {
        let cell = (h / 108).max(1);
        let gw = w / cell;
        let mut of = Vec::with_capacity(gw * (h / cell));
        for row in rows {
            for c in row.chunks_exact(3 * cell).take(gw) {
                of.push(mean_faction(c.as_chunks::<3>().0.iter()));
            }
        }
        let h = of.len().checked_div(gw).unwrap_or(0);
        Self {
            cell: cell as f32,
            w: gw,
            h,
            of,
        }
    }

    fn of_frame(f: &Frame, cell: usize) -> Self {
        let (w, h) = (f.w / cell, f.h / cell);
        let mut of = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let px = (0..cell).flat_map(|dy| {
                    let at = 3 * ((y * cell + dy) * f.w + x * cell);
                    f.rgb[at..at + 3 * cell].as_chunks::<3>().0.iter()
                });
                of.push(mean_faction(px));
            }
        }
        Self {
            cell: cell as f32,
            w,
            h,
            of,
        }
    }

    /// Share of the picture in the colour of a faction.
    pub fn coloured(&self) -> f32 {
        self.of.iter().filter(|f| **f != 0).count() as f32 / self.of.len().max(1) as f32
    }

    /// 1 = every visible point has the colour of its owner.
    fn score(&self, pts: &[([f32; 2], u8)], x: f32, y: f32, side: f32) -> f32 {
        let k = side / self.cell;
        let (x0, y0) = (x / self.cell - k / 2.0, y / self.cell - k / 2.0);
        let (mut sum, mut land) = (0.0, 0.0);
        for (at, want) in pts {
            if *want != 0 {
                land += 1.0;
            }
            let (px, py) = (x0 + at[0] * k, y0 + at[1] * k);
            if px < 0.0 || py < 0.0 || px >= self.w as f32 || py >= self.h as f32 {
                continue;
            }
            let is = self.of[py as usize * self.w + px as usize];
            sum += match (is, *want) {
                (0, 0) => 0.0,
                (0, _) => -0.3,
                (a, b) if a == b => 1.0,
                _ => -1.0,
            };
        }
        if land == 0.0 { 0.0 } else { sum / land }
    }

    /// The map close to where it was before.
    pub fn near(&self, zones: &BTreeMap<u32, Owners>, before: Fit) -> Option<Fit> {
        let c = CONTINENTS.iter().find(|c| c.zone == before.zone)?;
        let pts = owned(c, zones.get(&before.zone)?);
        let f = self.settle(&pts, before, self.cell, 0.25 * self.cell);
        (f.score >= MIN_SCORE).then_some(f)
    }

    /// The continent whose territories fit best.
    pub fn locate(&self, zones: &BTreeMap<u32, Owners>) -> Option<Fit> {
        let (w, h) = (self.w as f32 * self.cell, self.h as f32 * self.cell);
        let mut best: Option<Fit> = None;
        for c in CONTINENTS.iter() {
            let Some(pts) = zones.get(&c.zone).map(|o| owned(c, o)) else {
                continue;
            };
            let few: Vec<_> = pts.iter().copied().step_by(5).collect();
            let mut top: Vec<Fit> = Vec::new();
            let mut side = 0.5 * h;
            while side < 2.6 * h {
                let step = 2.0 * self.cell;
                let mut b = (f32::MIN, 0.0, 0.0);
                let mut y = 0.0;
                while y < h {
                    let mut x = 0.0;
                    while x < w {
                        let s = self.score(&few, x, y, side);
                        if s > b.0 {
                            b = (s, x, y);
                        }
                        x += step;
                    }
                    y += step;
                }
                top.push(Fit {
                    zone: c.zone,
                    x: b.1,
                    y: b.2,
                    side,
                    ui: 0.0,
                    score: b.0,
                });
                side *= 1.04;
            }
            top.sort_by(|a, b| b.score.total_cmp(&a.score));
            for f in top.into_iter().take(4) {
                let f = self.climb(&pts, f, 2.0 * self.cell, 0.25 * self.cell);
                if best.is_none_or(|b| f.score > b.score) {
                    best = Some(f);
                }
            }
        }
        best.filter(|f| f.score >= MIN_SCORE)
    }

    /// Like `climb`, but stays where it is unless another place is clearly
    /// better: a map that is still open has not moved.
    fn settle(&self, pts: &[([f32; 2], u8)], f: Fit, step: f32, end: f32) -> Fit {
        let score = self.score(pts, f.x, f.y, f.side);
        let n = self.climb(pts, f, step, end);
        if n.score > score + 0.02 {
            n
        } else {
            Fit { score, ..f }
        }
    }

    fn climb(&self, pts: &[([f32; 2], u8)], mut f: Fit, mut step: f32, end: f32) -> Fit {
        f.score = self.score(pts, f.x, f.y, f.side);
        while step >= end {
            let mut better = false;
            for (dx, dy, ds) in [
                (1.0, 0.0, 0.0),
                (-1.0, 0.0, 0.0),
                (0.0, 1.0, 0.0),
                (0.0, -1.0, 0.0),
                (0.0, 0.0, 2.0),
                (0.0, 0.0, -2.0),
            ] {
                let n = Fit {
                    x: f.x + dx * step,
                    y: f.y + dy * step,
                    side: f.side + ds * step,
                    ..f
                };
                let score = self.score(pts, n.x, n.y, n.side);
                if score > f.score {
                    f = Fit { score, ..n };
                    better = true;
                }
            }
            if !better {
                step /= 2.0;
            }
        }
        f
    }
}

fn mean_faction<'a>(px: impl Iterator<Item = &'a [u8; 3]>) -> u8 {
    let (mut s, mut n) = ([0u32; 3], 0u32);
    for p in px {
        for (s, v) in s.iter_mut().zip(p) {
            *s += u32::from(*v);
        }
        n += 1;
    }
    let [r, g, b] = s.map(|v| v as f32 / n.max(1) as f32);
    faction_of(r, g, b)
}

fn owned(c: &Continent, owners: &Owners) -> Vec<([f32; 2], u8)> {
    c.points
        .iter()
        .map(|(at, id)| (*at, owners.get(id).copied().unwrap_or(0)))
        .collect()
}

/// Brightness of the darkest channel: white is high, every faction colour low.
struct White<'a>(&'a Frame);

impl White<'_> {
    fn px(&self, x: usize, y: usize) -> f32 {
        let i = 3 * (y * self.0.w + x);
        let p = &self.0.rgb[i..i + 3];
        f32::from(p[0].min(p[1]).min(p[2]))
    }
    /// Between the pixels; outside the picture 0.
    fn at(&self, x: f32, y: f32) -> f32 {
        if x < 0.0 || y < 0.0 || x >= (self.0.w - 1) as f32 || y >= (self.0.h - 1) as f32 {
            return 0.0;
        }
        let (ix, iy) = (x as usize, y as usize);
        let (fx, fy) = (x.fract(), y.fract());
        (self.px(ix, iy) * (1.0 - fx) + self.px(ix + 1, iy) * fx) * (1.0 - fy)
            + (self.px(ix, iy + 1) * (1.0 - fx) + self.px(ix + 1, iy + 1) * fx) * fy
    }
    /// The line around a symbol has a gap in the colour of the faction on its
    /// inner side. The drawing inside the symbol has none: without this a
    /// circle of half the size fits the drawings of all bases.
    fn outline(&self, x: f32, y: f32, r: f32) -> f32 {
        CIRCLE
            .iter()
            .map(|(c, s)| {
                let at = |k: f32| self.at(x + k * r * c, y + k * r * s);
                at(1.0) - at(1.35).max(at(0.8))
            })
            .sum::<f32>()
            / CIRCLE.len() as f32
    }
    /// Mean brightness of the line with radius `r`, minus just outside of it.
    fn circle(&self, x: f32, y: f32, r: f32) -> f32 {
        CIRCLE
            .iter()
            .map(|(c, s)| {
                self.at(x + r * c, y + r * s) - self.at(x + 1.35 * r * c, y + 1.35 * r * s)
            })
            .sum::<f32>()
            / CIRCLE.len() as f32
    }
}

static CIRCLE: LazyLock<[(f32, f32); 24]> = LazyLock::new(|| {
    std::array::from_fn(|i| {
        let a = i as f32 * std::f32::consts::TAU / 24.0;
        (a.cos(), a.sin())
    })
});

fn place(f: &Fit, b: &Base) -> (f32, f32) {
    let k = f.side / SIDE_M;
    (f.x + b.at[0] * k, f.y - b.at[1] * k)
}

/// Finds the map; `before`: where it was in the last picture.
pub fn locate(f: &Frame, zones: &BTreeMap<u32, Owners>, before: Option<Fit>) -> Option<Fit> {
    let coarse = Grid::of_frame(f, (f.h / 108).max(1));
    let near = before.and_then(|b| coarse.near(zones, b));
    let fit = near.or_else(|| coarse.locate(zones))?;
    let c = CONTINENTS.iter().find(|c| c.zone == fit.zone)?;
    // the territories are right to a few pixels, the symbols to one
    let fine = Grid::of_frame(f, (f.h / 480).max(1));
    let pts = owned(c, zones.get(&fit.zone)?);
    let fit = if fit.ui > 0.0 {
        fine.settle(&pts, fit, 2.0 * fine.cell, 0.5)
    } else {
        fine.climb(&pts, fit, 4.0 * fine.cell, 0.5)
    };
    Some(align(f, c, fit))
}

/// Moves the continent until the white lines around the bases fit.
///
/// `outline` tells the right size of the symbols, but only close to the right
/// place; `circle` leads there from further away. Hence both ways.
fn align(f: &Frame, c: &Continent, fit: Fit) -> Fit {
    let white = White(f);
    let score = |g: &Fit, by_size: bool| -> f32 {
        c.bases
            .iter()
            .filter(|b| !b.big)
            .map(|b| {
                let (x, y) = place(g, b);
                let r = ICON * g.ui;
                if by_size {
                    white.outline(x, y, r).max(0.0)
                } else {
                    white.circle(x, y, r).max(0.0)
                }
            })
            .sum()
    };
    let known = [fit.ui];
    let sizes: &[f32] = if fit.ui > 0.0 {
        &known
    } else {
        &[0.6, 0.67, 0.75, 0.85, 1.0, 1.15, 1.33, 1.5, 1.75, 2.0]
    };
    let mut best = (f32::MIN, fit);
    for (ui, by_size) in sizes.iter().flat_map(|ui| [(*ui, false), (*ui, true)]) {
        let mut near = (f32::MIN, fit);
        for dy in -10i8..=10 {
            for dx in -10i8..=10 {
                let g = Fit {
                    x: fit.x + f32::from(dx) * 1.5,
                    y: fit.y + f32::from(dy) * 1.5,
                    ui,
                    ..fit
                };
                let s = score(&g, by_size);
                if s > near.0 {
                    near = (s, g);
                }
            }
        }
        let from = near.1;
        // the outlines of the territories leave the scale open by about 1 %
        for ds in -8i8..=8 {
            for dy in -3i8..=3 {
                for dx in -3i8..=3 {
                    let g = Fit {
                        side: from.side * (1.0 + f32::from(ds) * 0.0015),
                        x: from.x + f32::from(dx),
                        y: from.y + f32::from(dy),
                        ..from
                    };
                    let s = score(&g, by_size);
                    if s > near.0 {
                        near = (s, g);
                    }
                }
            }
        }
        let g = climb(climb(near.1, |g| score(g, by_size)), |g| score(g, true));
        let s = score(&g, true);
        if s > best.0 {
            best = (s, g);
        }
    }
    best.1
}

/// The best place in small steps from `g`.
fn climb(mut g: Fit, score: impl Fn(&Fit) -> f32) -> Fit {
    let mut s = score(&g);
    let size = g.ui;
    let mut step = 1.0;
    while step > 0.2 {
        let mut better = false;
        for (dx, dy, ds, du) in [
            (1.0, 0.0, 0.0, 0.0),
            (-1.0, 0.0, 0.0, 0.0),
            (0.0, 1.0, 0.0, 0.0),
            (0.0, -1.0, 0.0, 0.0),
            (0.0, 0.0, 2.0, 0.0),
            (0.0, 0.0, -2.0, 0.0),
            (0.0, 0.0, 0.0, 0.04),
            (0.0, 0.0, 0.0, -0.04),
        ] {
            let n = Fit {
                x: g.x + dx * step,
                y: g.y + dy * step,
                side: g.side + ds * step,
                ui: g.ui + du * step,
                ..g
            };
            // a far larger circle would fit the rings or the names
            if (n.ui / size - 1.0).abs() > 0.06 {
                continue;
            }
            let v = score(&n);
            if v > s {
                (s, g, better) = (v, n, true);
            }
        }
        if !better {
            step /= 2.0;
        }
    }
    g
}

pub(crate) fn base_names(zone: u32) -> &'static [(u32, Vec<Vec<usize>>)] {
    CONTINENTS
        .iter()
        .find(|c| c.zone == zone)
        .map_or(&[], |c| &c.names)
}

/// Whether that faction can attack the base. Bases without any enemy link in
/// Census count too: a few links of the game are missing there.
pub(crate) fn allowed(zone: u32, owners: &Owners, region: u32, by: u8) -> bool {
    CONTINENTS.iter().find(|c| c.zone == zone).is_some_and(|c| {
        let all = attackers(c, owners, region);
        all.is_empty() || all.contains(&by)
    })
}

/// Factions that can attack a base: they hold a linked one.
fn attackers(c: &Continent, owners: &Owners, region: u32) -> Vec<u8> {
    let own = owners.get(&region);
    c.links
        .iter()
        .filter_map(|[a, b]| match region {
            r if r == *a => owners.get(b),
            r if r == *b => owners.get(a),
            _ => None,
        })
        .filter(|f| own.is_some_and(|o| o != *f))
        .copied()
        .collect()
}

/// The timers of all bases of the continent. Only a base with a link to an
/// enemy can have one.
pub fn read(f: &Frame, fit: &Fit, owners: &Owners) -> Vec<Reading> {
    let Some(c) = CONTINENTS.iter().find(|c| c.zone == fit.zone) else {
        return Vec::new();
    };
    let mut all: Vec<_> = c
        .bases
        .iter()
        .map(|b| {
            let by = attackers(c, owners, b.id);
            let mut r = base(f, fit, b);
            if let Timer::Running { leader, .. } = &mut r.state {
                if by.is_empty() {
                    // The lattice in Census lacks a few links of the game
                    // (Scarred Mesa Skydock – Regent Rock Garrison). Only a
                    // timer that can be seen in full counts there.
                    if r.ring < RING || r.text < TEXT {
                        r.state = Timer::None;
                    }
                } else {
                    // an attacker with a link, or the holder taking it back
                    *leader = leader.filter(|l| by.contains(l) || owners.get(&b.id) == Some(l));
                }
            }
            r
        })
        .collect();
    if !plausible(&all) {
        for r in &mut all {
            r.state = Timer::Hidden;
        }
    }
    all
}

/// Digits are rarely covered. Many rings without digits mean that the symbols
/// were measured wrongly, not that captures are under way everywhere.
pub fn plausible(all: &[Reading]) -> bool {
    let (mut read, mut only_ring) = (0, 0);
    for r in all {
        match r.state {
            Timer::Running { secs: Some(_), .. } => read += 1,
            Timer::Running { secs: None, .. } => only_ring += 1,
            _ => {}
        }
    }
    only_ring <= 2 + read
}

fn base(f: &Frame, fit: &Fit, b: &Base) -> Reading {
    let white = White(f);
    let (x, y) = place(fit, b);
    let u = fit.ui;
    let (icon, k) = if b.big {
        (ICON_BIG, 4.0 / 3.0)
    } else {
        (ICON, 1.0)
    };
    let hidden = Reading {
        region: b.id,
        state: Timer::Hidden,
        ring: 0.0,
        text: 0.0,
    };
    let edge = 24.0 * u;
    if x < edge || y < edge || x > f.w as f32 - edge || y > f.h as f32 - edge {
        return hidden;
    }
    // some symbols lie beside the position in Census
    let mut best = (f32::MIN, x, y);
    for (reach, step) in [(9i8, 1.0), (4, 0.25)] {
        let from = best;
        for iy in -reach..=reach {
            for ix in -reach..=reach {
                let px = from.1 + f32::from(ix) * step * u;
                let py = from.2 + f32::from(iy) * step * u;
                let s = white.circle(px, py, icon * u) - 2.0 * (px - x).hypot(py - y) / u;
                if s > best.0 {
                    best = (s, px, py);
                }
            }
        }
    }
    // a symbol in front of the base can draw the search aside
    let look =
        |(s, x, y): (f32, f32, f32)| (s, ring(f, x, y, k * u), digits(&white, x, y, k * u, u));
    let there = look((white.circle(x, y, icon * u), x, y));
    let moved = look(best);
    let worth = |l: &(f32, f32, Text)| (l.1 / RING).max(l.2.fit / TEXT);
    let ((s, ring, mut t), x, y) = if worth(&there) >= worth(&moved) {
        (there, x, y)
    } else {
        (moved, best.1, best.2)
    };
    // The size is measured to about 3 %. With small digits that decides
    // whether they can be read; where a ring is, try the sizes beside it.
    if ring >= RING {
        for by in [0.97, 1.03] {
            let other = digits(&white, x, y, k * u * by, u * by);
            if other.fit > t.fit {
                t = other;
            }
        }
    }
    let g = glow(f, &t, k * u);
    // with a whole ring around the symbol it is certain that there are digits
    let need = if ring >= 0.9 { TEXT_RING } else { TEXT };
    let state = if ring >= RING_ALONE || t.fit >= need {
        Timer::Running {
            secs: (t.fit >= need).then_some(t.secs),
            // in the last minute the colour blinks grey
            leader: (t.fit >= need && t.secs >= 60)
                .then(|| glow_of(g).or_else(|| ring_of(f, x, y, k * u)))
                .flatten(),
        }
    } else if s >= SYMBOL && ring < NO_RING {
        Timer::None
    } else {
        Timer::Hidden
    };
    Reading {
        region: b.id,
        state,
        ring,
        text: t.fit,
    }
}

/// Measured on four pictures (33 timers, 279 bases without one): a visible
/// ring covers at least 0.75, anything else at most 0.53. Digits that are
/// not covered match with at least 0.76, anything else with at most 0.65.
const RING: f32 = 0.62;
const TEXT: f32 = 0.72;
/// Troop markers beside a symbol reach 0.67.
const RING_ALONE: f32 = 0.75;
const TEXT_RING: f32 = 0.66;
/// Below this ring and above this contrast of the symbol: surely no timer.
const NO_RING: f32 = 0.2;
const SYMBOL: f32 = 35.0;

/// Faction of the glow around the digits; `None` while it blinks grey.
pub(crate) fn glow_of([r, g, b]: [f32; 3]) -> Option<u8> {
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let span = max - min;
    if span < 0.3 * max {
        return None;
    }
    let hue = 60.0
        * if max == r {
            ((g - b) / span).rem_euclid(6.0)
        } else if max == g {
            (b - r) / span + 2.0
        } else {
            (r - g) / span + 4.0
        };
    match hue {
        185.0..229.0 => Some(2),
        229.0..328.0 => Some(1),
        h if !(20.0..328.0).contains(&h) => Some(3),
        _ => None,
    }
}

/// Faction whose colour part of the ring has: the ring turns from the colour
/// of the holder to that of the faction the time runs for.
fn ring_of(f: &Frame, x: f32, y: f32, k: f32) -> Option<u8> {
    let mut of = [0u8; 4];
    for i in 0..36u8 {
        let a = (f32::from(i) / 35.0 - 0.5) * 250.0_f32.to_radians();
        let (px, py) = (x + 12.5 * k * a.sin(), y - 12.5 * k * a.cos());
        let (px, py) = (px.round() as usize, py.round() as usize);
        if px < f.w && py < f.h {
            let at = 3 * (py * f.w + px);
            let c = [0, 1, 2].map(|i| f32::from(f.rgb[at + i]));
            of[usize::from(glow_of(c).unwrap_or(0))] += 1;
        }
    }
    // red is also the ground around many bases
    let (vs, nc) = (of[1], of[2]);
    match vs.max(nc) {
        n if n < 6 || n < 2 * vs.min(nc) => None,
        _ => Some(if vs > nc { 1 } else { 2 }),
    }
}

/// Share of the ring (open at the bottom) that stands out from both sides.
fn ring(f: &Frame, x: f32, y: f32, k: f32) -> f32 {
    let luma = |x: f32, y: f32| -> f32 {
        let (x, y) = (x.round() as usize, y.round() as usize);
        if x >= f.w || y >= f.h {
            return 0.0;
        }
        let i = 3 * (y * f.w + x);
        f.rgb[i..i + 3].iter().map(|v| f32::from(*v)).sum::<f32>() / 3.0
    };
    const N: i8 = 36;
    let mut hit = 0.0;
    for i in 0..N {
        // 0 = up, ±125°
        let a = (f32::from(i) / f32::from(N - 1) - 0.5) * 250.0_f32.to_radians();
        let (dx, dy) = (a.sin(), -a.cos());
        let peak = [11.7, 12.5, 13.3]
            .map(|r| luma(x + r * k * dx, y + r * k * dy))
            .into_iter()
            .fold(0.0, f32::max);
        let side = luma(x + 9.7 * k * dx, y + 9.7 * k * dy)
            .max(luma(x + 16.0 * k * dx, y + 16.0 * k * dy));
        if peak > side + 20.0 {
            hit += 1.0;
        }
    }
    hit / f32::from(N)
}

/// What stands below the symbol of a base.
#[derive(Clone, Copy)]
struct Text {
    /// Mean match of the four digits, −1..1.
    fit: f32,
    secs: u16,
    /// Middle of the upper edge.
    x: f32,
    y: f32,
}

/// The best reading "mm:ss".
fn digits(white: &White, x: f32, y: f32, k: f32, u: f32) -> Text {
    let t = digits_to(white, [x, y], k, u, LONGEST);
    if t.secs <= USUAL || t.fit >= CERTAIN {
        return t;
    }
    digits_to(white, [x, y], k, u, USUAL)
}

fn digits_to(white: &White, [x, y]: [f32; 2], k: f32, u: f32, longest: u16) -> Text {
    let try_at = |tx: f32, ty: f32| {
        let mut sum = 0.0;
        let mut d = [0u16; 4];
        for (i, left) in DIGIT_X.iter().enumerate() {
            let max = [
                longest / 600,
                longest / 60 % 10,
                longest % 60 / 10,
                longest % 10,
            ];
            // below the limit in one place, the next ones are free
            let free = (0..i).any(|j| d[j] < max[j]);
            let max = match i {
                _ if !free => max[i],
                2 => 5,
                _ => 9,
            };
            let (m, n) = digit(white, tx + left * k, ty, k, max);
            sum += m;
            d[i] = n;
        }
        Text {
            fit: sum / 4.0,
            secs: (d[0] * 10 + d[1]) * 60 + d[2] * 10 + d[3],
            x: tx,
            y: ty,
        }
    };
    let mut best = try_at(x, y + TEXT_Y * k);
    for step in [0.5, 0.2] {
        let from = best;
        for iy in -4i8..=4 {
            for ix in -4i8..=4 {
                let t = try_at(
                    from.x + f32::from(ix) * step * u,
                    from.y + f32::from(iy) * step * u,
                );
                if t.fit > best.fit {
                    best = t;
                }
            }
        }
    }
    best
}

/// Mean colour in the hollow parts of the digits: the glow of the text.
fn glow(f: &Frame, t: &Text, k: f32) -> [f32; 3] {
    let d = [
        t.secs / 600,
        t.secs / 60 % 10,
        t.secs % 60 / 10,
        t.secs % 10,
    ];
    let (mut sum, mut n) = ([0.0; 3], 0.0f32);
    for (left, d) in DIGIT_X.iter().zip(d) {
        for (i, v) in DIGITS[usize::from(d)].iter().enumerate() {
            if *v > -0.12 {
                continue;
            }
            let (ix, iy) = ((i % NX) as f32, (i / NX) as f32);
            let px = (t.x + (left + (ix + 0.5) * DIGIT_W / NX as f32) * k) as usize;
            let py = (t.y + (iy + 0.5) * DIGIT_H / NY as f32 * k) as usize;
            if px < f.w && py < f.h {
                let at = 3 * (py * f.w + px);
                for (s, v) in sum.iter_mut().zip(&f.rgb[at..at + 3]) {
                    *s += f32::from(*v);
                }
                n += 1.0;
            }
        }
    }
    sum.map(|s| s / n.max(1.0))
}

/// Match (−1..1) and value of one digit up to `max`.
fn digit(white: &White, left: f32, top: f32, k: f32, max: u16) -> (f32, u16) {
    let mut v = [0.0f32; NX * NY];
    for (i, v) in v.iter_mut().enumerate() {
        let (ix, iy) = ((i % NX) as f32, (i / NX) as f32);
        *v = white.at(
            left + (ix + 0.5) * DIGIT_W / NX as f32 * k,
            top + (iy + 0.5) * DIGIT_H / NY as f32 * k,
        );
    }
    let mean = v.iter().sum::<f32>() / v.len() as f32;
    let len = v
        .iter()
        .map(|a| (a - mean).powi(2))
        .sum::<f32>()
        .sqrt()
        .max(1.0);
    (0..=max)
        .zip(&DIGITS)
        .map(|(n, d)| {
            (
                v.iter()
                    .zip(d)
                    .map(|(a, b)| (a - mean) / len * b)
                    .sum::<f32>(),
                n,
            )
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .unwrap_or((0.0, 0))
}

/// A running capture as the views get it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Capture {
    pub zone: u32,
    pub region: u32,
    /// Unix time at which the timer ends, if it could be read.
    pub ends: Option<i64>,
    /// The faction the time runs for.
    pub leader: Option<u8>,
    /// When the base was last seen on the map with this timer.
    pub seen: i64,
}

#[derive(Debug, Clone)]
struct Entry {
    /// The last readings of the end; the one most others agree with counts.
    ends: VecDeque<i64>,
    leader: Option<u8>,
    seen: i64,
    /// Pictures in a row without the timer.
    gone: u8,
}

/// The timers over time: one picture can misread a digit or have a symbol in
/// front of a base, several rarely do.
#[derive(Debug, Default)]
pub struct Timers {
    zone: u32,
    of: BTreeMap<u32, Entry>,
}

impl Timers {
    const KEEP: usize = 7;
    /// Readings of the same timer differ by at most this many seconds.
    const SAME: i64 = 2;
    /// No decision this long after the end: the timer was stopped.
    const GRACE: i64 = 20;
    /// A timer without a readable time.
    const UNREAD: i64 = 240;

    /// A line behind a digit is misread the same way for some pictures, so
    /// the majority counts, and among equals the newest.
    fn end(e: &Entry) -> Option<i64> {
        let votes = |x: i64| {
            e.ends
                .iter()
                .filter(|y| (*y - x).abs() <= Self::SAME)
                .count()
        };
        e.ends.iter().copied().max_by_key(|x| votes(*x))
    }

    /// The readings of one picture taken at `now`.
    pub fn update(&mut self, zone: u32, readings: &[Reading], now: i64) {
        if self.zone != zone {
            self.zone = zone;
            self.of.clear();
        }
        for r in readings {
            match r.state {
                Timer::Hidden => {}
                Timer::None => {
                    if let Some(e) = self.of.get_mut(&r.region) {
                        e.gone += 1;
                        if e.gone >= 2 {
                            self.of.remove(&r.region);
                        }
                    }
                }
                Timer::Running { secs, leader } => {
                    let e = self.of.entry(r.region).or_insert_with(|| Entry {
                        ends: VecDeque::new(),
                        leader: None,
                        seen: now,
                        gone: 0,
                    });
                    e.gone = 0;
                    e.seen = now;
                    // the holder takes it back: the time runs the other way
                    if leader.is_some() && e.leader.is_some() && leader != e.leader {
                        e.ends.clear();
                    }
                    e.leader = leader.or(e.leader);
                    let Some(end) = secs.map(|s| now + i64::from(s)) else {
                        continue;
                    };
                    e.ends.push_back(end);
                    if e.ends.len() > Self::KEEP {
                        e.ends.pop_front();
                    }
                }
            }
        }
    }

    /// Census reports a capture or a defence: that timer is over.
    pub fn decided(&mut self, zone: u32, region: u32) -> bool {
        zone == self.zone && self.of.remove(&region).is_some()
    }

    pub fn list(&mut self, now: i64) -> Vec<Capture> {
        self.of.retain(|_, e| match Self::end(e) {
            Some(end) => now <= end + Self::GRACE,
            None => now <= e.seen + Self::UNREAD,
        });
        self.of
            .iter()
            .map(|(region, e)| Capture {
                zone: self.zone,
                region: *region,
                ends: Self::end(e),
                leader: e.leader,
                seen: e.seen,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AMERISH: u32 = 6;

    fn continent(zone: u32) -> &'static Continent {
        CONTINENTS.iter().find(|c| c.zone == zone).unwrap()
    }

    /// West VS, middle NC, east TR.
    fn owners(zone: u32) -> BTreeMap<u32, Owners> {
        let mut o = Owners::new();
        for (at, id) in &continent(zone).points {
            if *id != 0 {
                o.insert(
                    *id,
                    if at[0] < 0.36 {
                        1
                    } else if at[0] < 0.6 {
                        2
                    } else {
                        3
                    },
                );
            }
        }
        BTreeMap::from([(zone, o)])
    }

    fn put(f: &mut Frame, x: f32, y: f32, c: [u8; 3]) {
        if x >= 0.0 && y >= 0.0 && (x as usize) < f.w && (y as usize) < f.h {
            let i = 3 * (y as usize * f.w + x as usize);
            f.rgb[i..i + 3].copy_from_slice(&c);
        }
    }

    fn circle(f: &mut Frame, x: f32, y: f32, r0: f32, r1: f32, open: bool, c: [u8; 3]) {
        let n = (r1.ceil() as i16) + 1;
        for dy in -n..=n {
            for dx in -n..=n {
                let (dx, dy) = (f32::from(dx), f32::from(dy));
                let r = dx.hypot(dy);
                if r >= r0 && r <= r1 && !(open && dy > 0.6 * r) {
                    put(f, x + dx, y + dy, c);
                }
            }
        }
    }

    /// The digits as the game draws them, from the measured samples.
    fn text(f: &mut Frame, x: f32, y: f32, u: f32, secs: u16, glow: [u8; 3]) {
        let d = [secs / 600, secs / 60 % 10, secs % 60 / 10, secs % 10];
        for (left, d) in DIGIT_X.iter().zip(d) {
            let left = x + left * u;
            for iy in 0..=(DIGIT_H * u) as u8 {
                for ix in 0..=(DIGIT_W * u) as u8 {
                    let (px, py) = (left.floor() + f32::from(ix), y.floor() + f32::from(iy));
                    // where the middle of this pixel lies in the samples
                    let sx = (px + 0.5 - left) / (DIGIT_W * u) * NX as f32 - 0.5;
                    let sy = (py + 0.5 - y) / (DIGIT_H * u) * NY as f32 - 0.5;
                    if !(-0.5..NX as f32 - 0.5).contains(&sx)
                        || !(-0.5..NY as f32 - 0.5).contains(&sy)
                    {
                        continue;
                    }
                    let get = |x: f32, y: f32| {
                        let x = x.clamp(0.0, NX as f32 - 1.0) as usize;
                        DIGITS[usize::from(d)][y.clamp(0.0, NY as f32 - 1.0) as usize * NX + x]
                    };
                    let (fx, fy) = (sx - sx.floor(), sy - sy.floor());
                    let row =
                        |y: f32| get(sx.floor(), y) * (1.0 - fx) + get(sx.floor() + 1.0, y) * fx;
                    let v = row(sy.floor()) * (1.0 - fy) + row(sy.floor() + 1.0) * fy;
                    let t = ((v + 0.15) / 0.3).clamp(0.0, 1.0);
                    put(
                        f,
                        px,
                        py,
                        glow.map(|g| (f32::from(g) * (1.0 - t) + 240.0 * t) as u8),
                    );
                }
            }
        }
    }

    /// The regions in steps of 1/192 of the continent, with their real outlines.
    fn outlines(zone: u32) -> Vec<([f32; 2], u32)> {
        let raw: HashMap<u32, RawContinent> =
            serde_json::from_str(include_str!("../../../src/lib/map/regions.json")).unwrap();
        let regions: Vec<_> = raw[&zone]
            .regions
            .iter()
            .filter(|r| r.id != SEA_FRAME)
            .map(|r| {
                let p = || r.o.iter().flatten();
                let span = |i: usize| {
                    p().fold((f32::MAX, f32::MIN), |a, v| (a.0.min(v[i]), a.1.max(v[i])))
                };
                (r, span(0), span(1))
            })
            .collect();
        let mut out = Vec::new();
        for iy in 0..FINE {
            for ix in 0..FINE {
                let at = [ix, iy].map(|i| (f32::from(i) + 0.5) / f32::from(FINE));
                let (e, n) = ((at[0] - 0.5) * SIDE_M, (0.5 - at[1]) * SIDE_M);
                let hit = regions.iter().find(|(r, x, y)| {
                    (x.0..=x.1).contains(&e) && (y.0..=y.1).contains(&n) && inside(&r.o, e, n)
                });
                if let Some((r, ..)) = hit {
                    out.push((at, r.id));
                }
            }
        }
        out
    }
    const FINE: u8 = 192;

    /// A game screen (width, height) with the map in it.
    fn screen(size: (usize, usize), fit: Fit, timers: &[(u32, u16, [u8; 3])]) -> Frame {
        let mut f = Frame {
            w: size.0,
            h: size.1,
            rgb: [6u8, 18, 20].repeat(size.0 * size.1),
        };
        let own = &owners(fit.zone)[&fit.zone];
        let c = continent(fit.zone);
        let cell = fit.side / f32::from(FINE);
        for (at, id) in &outlines(fit.zone) {
            let col = match own.get(id) {
                Some(1) => [110, 80, 150],
                Some(2) => [50, 130, 180],
                Some(3) => [190, 70, 75],
                _ => continue,
            };
            let px = fit.x + (at[0] - 0.5) * fit.side - cell / 2.0;
            let py = fit.y + (at[1] - 0.5) * fit.side - cell / 2.0;
            for dy in 0..=cell as u16 {
                for dx in 0..=cell as u16 {
                    put(&mut f, px + f32::from(dx), py + f32::from(dy), col);
                }
            }
        }
        let u = fit.ui;
        for b in &c.bases {
            let (px, py) = place(&fit, b);
            let r = if b.big { ICON_BIG } else { ICON } * u;
            circle(
                &mut f,
                px,
                py,
                r - 0.8 * u,
                r + 0.8 * u,
                false,
                [250, 250, 250],
            );
            // the drawing inside, about as round as the line around it
            circle(&mut f, px, py, 0.0, 0.5 * r, false, [250, 250, 250]);
            if let Some((_, secs, glow)) = timers.iter().find(|t| t.0 == b.id) {
                circle(&mut f, px, py, 11.7 * u, 13.4 * u, true, [225, 225, 230]);
                text(&mut f, px, py + TEXT_Y * u, u, *secs, *glow);
            }
        }
        f
    }

    fn map_at(zone: u32, x: f32, y: f32, side: f32, ui: f32) -> Fit {
        Fit {
            zone,
            x,
            y,
            side,
            ui,
            score: 1.0,
        }
    }

    /// Small bases that lie well inside the picture.
    fn small(size: (usize, usize), fit: &Fit) -> Vec<u32> {
        let m = 40.0 * fit.ui;
        continent(fit.zone)
            .bases
            .iter()
            .filter(|b| {
                let (x, y) = place(fit, b);
                !b.big && x > m && y > m && x < size.0 as f32 - m && y < size.1 as f32 - m
            })
            .map(|b| b.id)
            .collect()
    }

    #[test]
    fn finds_the_map_on_any_screen_and_reads_the_timers() {
        let mut missed = 0;
        // 16:9, 16:10, 21:9, 32:9, 4:3; map zoomed in and out, not centred
        for (size, x, y, side, ui) in [
            ((1920, 1080), 900.0, 560.0, 1020.0, 1.0),
            ((1920, 1200), 1000.0, 600.0, 1500.0, 1.0),
            ((2560, 1440), 1280.0, 700.0, 1365.0, 1.0),
            ((3440, 1440), 1800.0, 740.0, 2000.0, 1.0),
            ((5120, 1440), 2584.0, 690.0, 2010.0, 1.0),
            ((3840, 2160), 1900.0, 1100.0, 2050.0, 1.5),
            ((1600, 1200), 780.0, 620.0, 1150.0, 1.0),
        ] {
            let at = map_at(AMERISH, x, y, side, ui);
            let own = &owners(AMERISH)[&AMERISH];
            let ids = small(size, &at);
            let c = continent(AMERISH);
            let front: Vec<_> = ids
                .iter()
                .filter_map(|id| Some((*id, *attackers(c, own, *id).first()?)))
                .collect();
            let glow = |f: u8| [[140, 40, 190], [20, 120, 200], [200, 40, 45]][usize::from(f) - 1];
            let pick = [front[0], front[front.len() / 2], front[front.len() - 1]];
            let timers: Vec<_> = pick
                .iter()
                .zip([171, 45, 238])
                .map(|((id, by), secs)| (*id, secs, glow(*by)))
                .collect();
            // behind the front there is none, whatever it looks like there
            let quiet = ids
                .iter()
                .find(|id| attackers(c, own, **id).is_empty())
                .unwrap();
            let mut f = screen(size, at, &timers);
            let b = c.bases.iter().find(|b| b.id == *quiet).unwrap();
            let (px, py) = place(&at, b);
            circle(&mut f, px, py, 11.7 * ui, 13.4 * ui, true, [225, 225, 230]);
            let fit = locate(&f, &owners(AMERISH), None).unwrap_or_else(|| panic!("{size:?}"));
            assert!(
                (fit.x - x).abs() < 2.5 && (fit.y - y).abs() < 2.5 && (fit.side - side).abs() < 8.0,
                "{size:?} {fit:?}"
            );
            let running: Vec<_> = read(&f, &fit, own)
                .into_iter()
                .filter_map(|r| match r.state {
                    Timer::Running { secs, leader } => Some((r.region, secs, leader)),
                    _ => None,
                })
                .collect();
            let want = [
                (timers[0].0, 171, Some(pick[0].1)),
                (timers[1].0, 45, None),
                (timers[2].0, 238, Some(pick[2].1)),
            ];
            assert_eq!(running.len(), want.len(), "{size:?} {running:?}");
            for (r, w) in running.iter().zip(want) {
                // small digits can be missed, their colour with them; never wrong
                assert_eq!(r.0, w.0, "{size:?} {fit:?}");
                assert!(r.2 == w.2 || r.2.is_none(), "{size:?} {r:?} {w:?}");
                // one picture can misread the last digit; `Timers` evens that out
                let off = r.1.map(|s| s.abs_diff(w.1));
                assert!(off.is_none_or(|d| d < 10), "{size:?} {r:?} {w:?}");
                missed += u8::from(r.1.is_none()) + u8::from(r.2 != w.2);
            }
            // the next picture starts from the last place
            let again = locate(&f, &owners(AMERISH), Some(fit)).unwrap();
            assert!(
                (again.x - x).abs() < 2.5 && (again.side - side).abs() < 8.0,
                "{again:?}"
            );
            let still = read(&f, &again, own)
                .into_iter()
                .filter(|r| matches!(r.state, Timer::Running { .. }));
            assert_eq!(
                still.map(|r| r.region).collect::<Vec<_>>(),
                timers.iter().map(|t| t.0).collect::<Vec<_>>()
            );
        }
        assert!(missed <= 4, "{missed} of 42");
    }

    #[test]
    fn the_right_continent_even_from_a_few_rows() {
        let mut zones = owners(AMERISH);
        for z in [2, 4, 8] {
            zones.extend(owners(z));
        }
        let f = screen((1920, 1080), map_at(8, 1000.0, 560.0, 1200.0, 1.0), &[]);
        let rows = Grid::rows(f.h).map(|y| &f.rgb[3 * y * f.w..3 * (y + 1) * f.w]);
        let g = Grid::from_rows(f.w, f.h, rows);
        assert!(g.coloured() > 0.2);
        assert_eq!(g.locate(&zones).unwrap().zone, 8);
    }

    #[test]
    fn a_picture_without_the_map_gives_nothing() {
        let (w, h) = (1280, 720);
        // sky above, sand below
        let mut rgb = [90u8, 150, 215].repeat(w * h / 2);
        rgb.extend([170u8, 130, 90].repeat(w * h / 2));
        assert_eq!(locate(&Frame { w, h, rgb }, &owners(AMERISH), None), None);
        let dark = Frame {
            w,
            h,
            rgb: vec![0; 3 * w * h],
        };
        assert_eq!(locate(&dark, &owners(AMERISH), None), None);
        let tiny = Frame {
            w: 3,
            h: 2,
            rgb: vec![0; 18],
        };
        assert_eq!(locate(&tiny, &owners(AMERISH), None), None);
    }

    fn seen(region: u32, secs: Option<u16>) -> Reading {
        Reading {
            region,
            state: Timer::Running {
                secs,
                leader: Some(1),
            },
            ring: 1.0,
            text: 0.9,
        }
    }
    fn not(region: u32, state: Timer) -> Reading {
        Reading {
            region,
            state,
            ring: 0.0,
            text: 0.0,
        }
    }

    #[test]
    fn a_misread_digit_does_not_move_the_timer() {
        let mut t = Timers::default();
        for (at, secs) in [(1000, 100), (1002, 98), (1004, 36), (1006, 34), (1008, 92)] {
            t.update(6, &[seen(1, Some(secs))], at);
        }
        assert_eq!(t.list(1008)[0].ends, Some(1100));
        // the timer started again
        for i in 0..5u16 {
            t.update(6, &[seen(1, Some(240 - 2 * i))], 1010 + i64::from(2 * i));
        }
        assert_eq!(t.list(1020)[0].ends, Some(1250));
    }

    #[test]
    fn long_timers_need_certain_digits() {
        for shown in [329, 330, 522, 599, 754] {
            let mut f = Frame {
                w: 80,
                h: 60,
                rgb: [60u8, 40, 40].repeat(80 * 60),
            };
            text(&mut f, 40.0, 30.0, 1.0, shown, [40, 90, 150]);
            let read = |f: &Frame| digits(&White(f), 40.0, 30.0 - TEXT_Y, 1.0, 1.0);
            assert_eq!(read(&f).secs, shown);
            // a line of the map across the minutes
            for y in 26..40 {
                put(&mut f, 36.0, y as f32, [250, 250, 250]);
                put(&mut f, 37.0, y as f32, [250, 250, 250]);
            }
            let t = read(&f);
            assert!(t.secs <= USUAL || t.fit >= CERTAIN, "{shown} {}", t.secs);
        }
    }

    #[test]
    fn rings_everywhere_are_a_wrong_measure() {
        let ring: Vec<_> = (0..30).map(|i| seen(i, None)).collect();
        assert!(!plausible(&ring));
        assert!(plausible(&ring[..2]));
        let mut some: Vec<_> = (30..34).map(|i| seen(i, Some(100))).collect();
        some.extend(&ring[..3]);
        assert!(plausible(&some));
    }

    #[test]
    fn the_holder_takes_it_back() {
        let mut t = Timers::default();
        for at in 0..6u16 {
            t.update(6, &[seen(1, Some(100 - 2 * at))], 1000 + i64::from(2 * at));
        }
        let mut back = seen(1, Some(240));
        if let Timer::Running { leader, .. } = &mut back.state {
            *leader = Some(3);
        }
        t.update(6, &[back], 1012);
        let l = t.list(1012);
        assert_eq!((l[0].ends, l[0].leader), (Some(1252), Some(3)));
    }

    #[test]
    fn covered_bases_keep_their_timer_and_empty_ones_lose_it() {
        let mut t = Timers::default();
        t.update(6, &[seen(1, Some(100)), seen(2, None)], 1000);
        for at in 1..5 {
            t.update(6, &[not(1, Timer::Hidden), not(2, Timer::None)], 1000 + at);
        }
        let l = t.list(1005);
        assert_eq!(l.iter().map(|c| c.region).collect::<Vec<_>>(), [1]);
        assert_eq!((l[0].leader, l[0].seen), (Some(1), 1000));
        // over, and nothing was reported
        assert!(t.list(1121).is_empty());
    }

    #[test]
    fn a_decision_or_another_continent_ends_the_timers() {
        let mut t = Timers::default();
        t.update(6, &[seen(1, Some(100)), seen(2, Some(50))], 1000);
        assert!(!t.decided(2, 1));
        assert!(t.decided(6, 1));
        assert_eq!(t.list(1000).len(), 1);
        t.update(2, &[seen(9, Some(50))], 1001);
        assert_eq!(
            t.list(1001)
                .iter()
                .map(|c| (c.zone, c.region))
                .collect::<Vec<_>>(),
            [(2, 9)]
        );
    }
}
