//! The map in its own window, meant to stay open on a second monitor. Unlike
//! the overlay windows it is an ordinary window: decorated, resizable and in
//! the task bar.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder};

use crate::engine::state;

pub const LABEL: &str = "map";
pub const TITLE: &str = "PS2 Session Tracker – Map";
/// Smallest part of the window (physical pixels, each direction) that must lie
/// on a monitor for a remembered place to be used again.
const MIN_VISIBLE: i64 = 120;

/// Place and size in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub maximized: bool,
}

/// Position and size of a monitor.
type Area = (i32, i32, u32, u32);

fn overlap(p: &Place, a: &Area) -> (i64, i64) {
    let span = |p0: i32, pl: u32, a0: i32, al: u32| {
        let end = (i64::from(p0) + i64::from(pl)).min(i64::from(a0) + i64::from(al));
        end - i64::from(p0.max(a0))
    };
    (span(p.x, p.width, a.0, a.2), span(p.y, p.height, a.1, a.3))
}

/// Where the window opens: the remembered place while its monitor is still
/// there, else maximized on a monitor other than the main window's. With one
/// monitor `None` (the window manager places it).
fn choose(saved: Option<Place>, monitors: &[Area], main: Option<Area>) -> Option<Place> {
    if let Some(p) = saved
        && monitors.iter().any(|a| {
            let (w, h) = overlap(&p, a);
            w >= MIN_VISIBLE && h >= MIN_VISIBLE
        })
    {
        return Some(p);
    }
    let other = monitors.iter().find(|a| Some(**a) != main)?;
    if monitors.len() < 2 {
        return None;
    }
    let (width, height) = (other.2 * 4 / 5, other.3 * 4 / 5);
    Some(Place {
        x: other.0 + (other.2 - width) as i32 / 2,
        y: other.1 + (other.3 - height) as i32 / 2,
        width,
        height,
        maximized: true,
    })
}

fn file(app: &AppHandle) -> PathBuf {
    state(app).paths.state_dir.join("map-window.json")
}

fn saved(app: &AppHandle) -> Option<Place> {
    serde_json::from_slice(&std::fs::read(file(app)).ok()?).ok()
}

/// Opens the window or brings it to the front (`focus`).
pub fn open(app: &AppHandle, focus: bool) -> tauri::Result<()> {
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.unminimize();
        w.show()?;
        return if focus { w.set_focus() } else { Ok(()) };
    }
    let area = |m: &tauri::Monitor| {
        let (p, s) = (m.position(), m.size());
        (p.x, p.y, s.width, s.height)
    };
    let monitors: Vec<Area> = app.available_monitors()?.iter().map(area).collect();
    let main = app
        .get_webview_window("main")
        .and_then(|w| w.current_monitor().ok().flatten())
        .map(|m| area(&m));
    let place = choose(saved(app), &monitors, main);
    let w = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("map.html".into()))
        .title(TITLE)
        .inner_size(1100.0, 800.0)
        .min_inner_size(420.0, 360.0)
        .focused(focus)
        .visible(false)
        .build()?;
    if let Some(p) = place {
        w.set_position(PhysicalPosition::new(p.x, p.y))?;
        w.set_size(PhysicalSize::new(p.width, p.height))?;
        if p.maximized {
            w.maximize()?;
        }
    }
    w.show()
}

/// Saves place and size for the next start. Maximized or in full screen, the
/// place still names the monitor; both open maximized again.
pub fn remember(app: &AppHandle) {
    let Some(w) = app.get_webview_window(LABEL) else {
        return;
    };
    let (Ok(pos), Ok(size)) = (w.outer_position(), w.inner_size()) else {
        return;
    };
    if w.is_minimized().unwrap_or(false) || size.width == 0 || size.height == 0 {
        return;
    }
    let place = Place {
        x: pos.x,
        y: pos.y,
        width: size.width,
        height: size.height,
        maximized: w.is_maximized().unwrap_or(false) || w.is_fullscreen().unwrap_or(false),
    };
    let res = serde_json::to_vec(&place)
        .map_err(std::io::Error::other)
        .and_then(|b| std::fs::write(file(app), b));
    if let Err(e) = res {
        tracing::warn!(error = %e, "place of the map window not saved");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEFT: Area = (0, 0, 2560, 1440);
    const RIGHT: Area = (2560, 0, 1920, 1080);

    fn at(x: i32, y: i32) -> Place {
        Place {
            x,
            y,
            width: 1000,
            height: 800,
            maximized: false,
        }
    }

    #[test]
    fn first_start_uses_the_other_monitor() {
        let p = choose(None, &[LEFT, RIGHT], Some(LEFT)).unwrap();
        assert!(p.maximized && p.x >= 2560 && p.x + (p.width as i32) <= 4480);
        let p = choose(None, &[LEFT, RIGHT], Some(RIGHT)).unwrap();
        assert!(p.x < 2560);
        assert_eq!(choose(None, &[LEFT], Some(LEFT)), None);
        assert_eq!(choose(None, &[LEFT], None), None);
        assert_eq!(choose(None, &[], None), None);
    }

    #[test]
    fn remembered_place_only_while_it_is_visible() {
        let p = at(2700, 100);
        assert_eq!(choose(Some(p), &[LEFT, RIGHT], Some(LEFT)), Some(p));
        // the second monitor is gone: not opened out of sight
        assert_eq!(choose(Some(p), &[LEFT], Some(LEFT)), None);
        // only a sliver would be visible
        assert_eq!(choose(Some(at(2500, 0)), &[LEFT], Some(LEFT)), None);
        // monitor left of the primary one
        let p = at(-1500, 0);
        assert_eq!(
            choose(Some(p), &[(-1920, 0, 1920, 1080), LEFT], None),
            Some(p)
        );
    }
}
