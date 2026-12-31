//! Pictures of the game window, only for reading the in-game map (see
//! `map_reader`). Linux: `GetImage` on the X server (the game is an XWayland
//! window). Windows: a copy of the screen where the game window lies. Nothing
//! here touches the game process, and the pictures stay in memory.

use ps2_tracker_core::hud;
use ps2_tracker_core::map_screen::{Frame, Grid};

use crate::focus::GameMatch;

/// 4 bytes per pixel (B, G, R, unused) to RGB.
fn to_rgb(px: &[u8]) -> Vec<u8> {
    px.as_chunks::<4>()
        .0
        .iter()
        .flat_map(|[b, g, r, _]| [*r, *g, *b])
        .collect()
}

#[cfg(target_os = "linux")]
pub use linux::Source;
#[cfg(target_os = "linux")]
mod linux {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{
        ConnectionExt, GetImageReply, ImageFormat, ImageOrder, MapState, Window,
    };
    use x11rb::rust_connection::RustConnection;

    use super::*;

    /// A window and its part that lies on the screen: the X server refuses
    /// pictures that reach beyond it.
    #[derive(Clone, Copy)]
    struct Layer {
        window: Window,
        x: i16,
        y: i16,
        w: u16,
        h: u16,
    }

    /// The game window and the windows inside it that fill it: Wine and
    /// XWayland may draw into one of those.
    pub struct Source {
        conn: RustConnection,
        layers: Vec<Layer>,
        /// The layer that had a picture last.
        used: usize,
    }

    impl Source {
        /// `None`: no game window.
        pub fn open(m: &GameMatch) -> Result<Option<Self>, String> {
            match crate::focus::game_window(m) {
                Some(w) => Self::of_window(w).map(Some),
                None => Ok(None),
            }
        }

        pub fn of_window(window: Window) -> Result<Self, String> {
            let (conn, screen) = x11rb::connect(None).map_err(|e| e.to_string())?;
            if conn.setup().image_byte_order != ImageOrder::LSB_FIRST {
                return Err("unsupported byte order of the X server".into());
            }
            let root = &conn.setup().roots[screen];
            let root = (root.root, root.width_in_pixels, root.height_in_pixels);
            let mut layers: Vec<Layer> = Vec::new();
            let mut next = vec![window];
            let mut full = 0;
            while let Some(w) = next.pop() {
                let Some(l) = visible(&conn, w, root) else {
                    continue;
                };
                let area = u32::from(l.w) * u32::from(l.h);
                if layers.is_empty() {
                    full = area;
                } else if area < full / 10 * 9 {
                    continue;
                }
                layers.push(l);
                if layers.len() >= 8 {
                    break;
                }
                if let Some(t) = conn.query_tree(w).ok().and_then(|c| c.reply().ok()) {
                    next.extend(t.children);
                }
            }
            if layers.is_empty() {
                return Err("the game window is not visible".into());
            }
            Ok(Self {
                conn,
                layers,
                used: 0,
            })
        }

        /// The colours of a few rows, to see whether the map is open.
        pub fn grid(&mut self) -> Result<Grid, String> {
            for i in 0..self.layers.len() {
                let n = (self.used + i) % self.layers.len();
                let l = self.layers[n];
                let asked: Vec<_> = Grid::rows(l.h.into())
                    .map(|y| {
                        self.conn.get_image(
                            ImageFormat::Z_PIXMAP,
                            l.window,
                            l.x,
                            l.y + y as i16,
                            l.w,
                            1,
                            !0,
                        )
                    })
                    .collect();
                let mut rows = Vec::with_capacity(asked.len());
                for c in asked {
                    rows.push(pixels(
                        c.map_err(|e| e.to_string())?
                            .reply()
                            .map_err(|e| e.to_string())?,
                    )?);
                }
                // an empty layer has one colour
                if rows
                    .iter()
                    .flat_map(|r| r.as_chunks::<3>().0)
                    .any(|p| *p != rows[0][..3])
                {
                    self.used = n;
                    return Ok(Grid::from_rows(
                        l.w.into(),
                        l.h.into(),
                        rows.iter().map(Vec::as_slice),
                    ));
                }
            }
            Err("the game window gives no picture".into())
        }

        pub fn frame(&self) -> Result<Frame, String> {
            self.copy(self.layers[self.used])
        }

        /// The part around the minimap and the height of the whole picture.
        pub fn low(&self) -> Result<(Frame, usize), String> {
            let mut l = self.layers[self.used];
            let full = usize::from(l.h);
            let (w, h) = hud::part(l.w.into(), full);
            l.y += (full - h) as i16;
            (l.w, l.h) = (w as u16, h as u16);
            Ok((self.copy(l)?, full))
        }

        fn copy(&self, l: Layer) -> Result<Frame, String> {
            let r = self
                .conn
                .get_image(ImageFormat::Z_PIXMAP, l.window, l.x, l.y, l.w, l.h, !0)
                .map_err(|e| e.to_string())?
                .reply()
                .map_err(|e| e.to_string())?;
            let rgb = pixels(r)?;
            let (w, h) = (usize::from(l.w), usize::from(l.h));
            if rgb.len() != 3 * w * h {
                return Err("unexpected size of the picture".into());
            }
            Ok(Frame { w, h, rgb })
        }
    }

    fn visible(conn: &RustConnection, window: Window, root: (Window, u16, u16)) -> Option<Layer> {
        let a = conn.get_window_attributes(window).ok()?.reply().ok()?;
        let g = conn.get_geometry(window).ok()?.reply().ok()?;
        let t = conn
            .translate_coordinates(window, root.0, 0, 0)
            .ok()?
            .reply()
            .ok()?;
        let (x, w) = clip(t.dst_x, g.width, root.1)?;
        let (y, h) = clip(t.dst_y, g.height, root.2)?;
        (a.map_state == MapState::VIEWABLE).then_some(Layer { window, x, y, w, h })
    }

    /// Start (inside the window) and length of the part on the screen.
    pub(super) fn clip(at: i16, len: u16, screen: u16) -> Option<(i16, u16)> {
        let from = (-i32::from(at)).max(0);
        let to = i32::from(len).min(i32::from(screen) - i32::from(at));
        let len = u16::try_from(to - from).ok().filter(|l| *l > 0)?;
        Some((from.try_into().ok()?, len))
    }

    fn pixels(r: GetImageReply) -> Result<Vec<u8>, String> {
        // 24 or 32 bits: B, G, R, unused; 30 bits (HDR) are laid out differently
        if !matches!(r.depth, 24 | 32) {
            return Err(format!("unsupported colour depth: {} bits", r.depth));
        }
        Ok(to_rgb(&r.data))
    }
}

#[cfg(windows)]
pub struct Source {
    at: (i32, i32, u16, u16),
}

#[cfg(windows)]
impl Source {
    /// `None`: the game window is not in the foreground.
    pub fn open(m: &GameMatch) -> Result<Option<Self>, String> {
        Ok(crate::focus::game_window(m).map(|at| Self { at }))
    }

    pub fn grid(&mut self) -> Result<Grid, String> {
        let f = self.frame()?;
        let row = 3 * f.w;
        Ok(Grid::from_rows(
            f.w,
            f.h,
            Grid::rows(f.h).map(|y| &f.rgb[y * row..(y + 1) * row]),
        ))
    }

    pub fn frame(&self) -> Result<Frame, String> {
        Self::copy(self.at)
    }

    /// The part around the minimap and the height of the whole picture.
    pub fn low(&self) -> Result<(Frame, usize), String> {
        let (x, y, w, full) = self.at;
        let (w, h) = hud::part(w.into(), full.into());
        let y = y + i32::from(full) - h as i32;
        Ok((Self::copy((x, y, w as u16, h as u16))?, full.into()))
    }

    fn copy((x, y, w, h): (i32, i32, u16, u16)) -> Result<Frame, String> {
        let px = crate::win_console::screen_pixels(x, y, w, h)
            .ok_or("the screen could not be copied")?;
        Ok(Frame {
            w: w.into(),
            h: h.into(),
            rgb: to_rgb(&px),
        })
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
pub struct Source;

#[cfg(not(any(target_os = "linux", windows)))]
impl Source {
    pub fn open(_m: &GameMatch) -> Result<Option<Self>, String> {
        Err("not supported on this platform".into())
    }
    pub fn grid(&mut self) -> Result<Grid, String> {
        Err("not supported on this platform".into())
    }
    pub fn low(&self) -> Result<(Frame, usize), String> {
        Err("not supported on this platform".into())
    }
    pub fn frame(&self) -> Result<Frame, String> {
        Err("not supported on this platform".into())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    #[cfg(target_os = "linux")]
    fn only_the_part_on_the_screen() {
        use super::linux::clip;
        assert_eq!(clip(0, 2560, 2560), Some((0, 2560)));
        assert_eq!(clip(-10, 1920, 5120), Some((10, 1910)));
        assert_eq!(clip(4000, 2560, 5120), Some((0, 1120)));
        assert_eq!(clip(5200, 2560, 5120), None);
        assert_eq!(clip(-3000, 2560, 5120), None);
    }

    #[test]
    fn swaps_the_channels() {
        assert_eq!(super::to_rgb(&[1, 2, 3, 9, 4, 5, 6, 9]), [3, 2, 1, 6, 5, 4]);
    }
}
