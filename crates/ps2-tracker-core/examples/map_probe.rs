//! Reads the timers from pictures of the in-game map (binary PPM), to check the
//! recognition: `map_probe owners.txt picture.ppm…`; `owners.txt`: one line
//! "<region> <faction>" per region (all continents are tried with it).
use std::collections::BTreeMap;
use std::time::Instant;

use ps2_tracker_core::hud;
use ps2_tracker_core::map_screen::{Frame, Owners, Timer, locate, read};

fn ppm(path: &str) -> Option<Frame> {
    let b = std::fs::read(path).ok()?;
    let (mut head, mut at) = (Vec::new(), 0);
    while head.len() < 4 {
        let end = at + b[at..].iter().position(u8::is_ascii_whitespace)?;
        head.push(std::str::from_utf8(&b[at..end]).ok()?.to_owned());
        at = end + 1;
    }
    let (w, h) = (head[1].parse().ok()?, head[2].parse().ok()?);
    let rgb = b[at..].to_vec();
    (head[0] == "P6" && rgb.len() == 3 * w * h).then_some(Frame { w, h, rgb })
}

fn main() {
    let mut args = std::env::args().skip(1);
    let own: Owners = std::fs::read_to_string(args.next().unwrap_or_default())
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once(' '))
        .filter_map(|(r, f)| Some((r.parse().ok()?, f.trim().parse().ok()?)))
        .collect();
    let zones: BTreeMap<u32, Owners> = [2, 4, 6, 8, 344].map(|z| (z, own.clone())).into();
    for path in args {
        let Some(f) = ppm(&path) else {
            println!("== {path}: not a binary PPM");
            continue;
        };
        let start = Instant::now();
        // the part around the minimap, as the app reads it with the map closed
        let (w, h) = hud::part(f.w, f.h);
        let low = Frame {
            w,
            h,
            rgb: (f.h - h..f.h)
                .flat_map(|y| f.rgb[3 * y * f.w..3 * (y * f.w + w)].iter().copied())
                .collect(),
        };
        for zone in zones.keys() {
            let l = hud::lines(&low, f.h, *zone);
            if l.region.is_some() || l.secs.is_some() || l.bar.is_some() {
                println!("beside the minimap, continent {zone}: {l:?}");
                println!("  taken over: {:?}", l.reading(*zone, &zones));
            }
        }
        println!("minimap read in {:?}", start.elapsed());
        let start = Instant::now();
        let fit = locate(&f, &zones, None);
        let found = start.elapsed();
        println!("== {path} {fit:?}");
        let Some(fit) = fit else { continue };
        for r in read(&f, &fit, &own) {
            if r.state != Timer::None {
                println!("{r:?}");
            }
        }
        println!("located in {found:?}, all in {:?}", start.elapsed());
    }
}
