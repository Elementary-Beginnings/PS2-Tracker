//! Reads the capture timers from the in-game map while a window of the app shows
//! the map and the option is on (off by default). Every two seconds a few rows
//! of the game window tell whether the in-game map is open; only then the whole
//! picture is read. With the in-game map closed the lines around the minimap
//! give the capture of the own base (`hud`). Pictures are neither stored nor
//! sent.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use ps2_tracker_core::hud;
use ps2_tracker_core::map_screen::{self, Capture, Fit, Timer, Timers};
use ps2_tracker_core::territory::Owners;
use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::engine::{current_snapshot, state};
use crate::focus::GameMatch;
use crate::map_live;
use crate::screen::Source;
use crate::state::{lock, now};

const EVERY: Duration = Duration::from_secs(2);
/// Searching all continents takes about a second of one core.
const SEARCH_ALL: Duration = Duration::from_secs(8);
/// Less of the picture in the colours of the factions: no map.
const MIN_COLOURED: f32 = 0.12;
const EVENT: &str = "map-timers";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    #[default]
    Off,
    /// No game window (Windows: not in the foreground).
    NoGame,
    /// The game window gives no usable picture.
    NoPicture,
    /// Waiting for the in-game map to be opened.
    Waiting,
    Reading,
}

#[derive(Default)]
struct Reader {
    status: Status,
    world: u32,
    timers: Timers,
    sent: Vec<Capture>,
}

static READER: Mutex<Option<Reader>> = Mutex::new(None);

fn with<T>(f: impl FnOnce(&mut Reader) -> T) -> T {
    f(lock(&READER).get_or_insert_default())
}

#[derive(Clone, Serialize)]
struct Update {
    world_id: u32,
    captures: Vec<Capture>,
    reader: Status,
}

/// For a window that opens the map.
pub fn now_showing(world: u32) -> (Vec<Capture>, Status) {
    with(|r| {
        let list = if r.world == world {
            r.timers.list(now())
        } else {
            Vec::new()
        };
        (list, r.status)
    })
}

/// Census reports a capture or a defence.
pub fn decided(app: &AppHandle, world: u32, zone: u32, region: u32) {
    if with(|r| r.world == world && r.timers.decided(zone, region)) {
        send(app, None);
    }
}

/// Tells the windows what changed.
fn send(app: &AppHandle, status: Option<Status>) {
    let update = with(|r| {
        let list = r.timers.list(now());
        let status = status.unwrap_or(r.status);
        if status == r.status && list == r.sent {
            return None;
        }
        if status != r.status {
            tracing::info!(?status, "reader of the in-game map");
        }
        r.status = status;
        r.sent.clone_from(&list);
        Some(Update {
            world_id: r.world,
            captures: list,
            reader: status,
        })
    });
    if let Some(u) = update
        && let Err(e) = app.emit(EVENT, u)
    {
        tracing::warn!(error = %e, "timers not sent to the windows");
    }
}

/// What is kept from picture to picture.
#[derive(Default)]
struct Search {
    before: Option<Fit>,
    all: Option<Instant>,
    error: String,
    hud: Seen,
}

/// What was read around the minimap last: base, time, bar, taken over.
type Seen = (Option<u32>, bool, Option<hud::Bar>, bool);

pub fn spawn(app: &AppHandle) {
    let app = app.clone();
    let r = std::thread::Builder::new()
        .name("map-reader".into())
        .spawn(move || {
            let mut search = Search::default();
            loop {
                std::thread::sleep(EVERY);
                let status = look(&app, &mut search);
                send(&app, Some(status));
            }
        });
    if let Err(e) = r {
        tracing::warn!(error = %e, "reader of the in-game map not started");
    }
}

fn look(app: &AppHandle, search: &mut Search) -> Status {
    let st = state(app);
    let (on, game) = {
        let c = st.cfg();
        (c.ui.map_read_screen, GameMatch::from_cfg(&c))
    };
    if !on {
        with(|r| r.timers = Timers::default());
        *search = Search::default();
        return Status::Off;
    }
    let Some((world, owners)) = map_live::shown() else {
        return Status::Waiting;
    };
    let session = current_snapshot(&st);
    let own = session.as_ref().and_then(|s| s.world_id);
    if own.is_some_and(|w| w != world) {
        // the map shows another server than the game
        return Status::Waiting;
    }
    let zone = session.and_then(|s| s.zone_id).map(|z| z & 0xffff);
    match picture(&game, &owners, zone, search) {
        Ok(None) => Status::NoGame,
        Ok(Some(None)) => Status::Waiting,
        Ok(Some(Some((zone, readings)))) => {
            with(|r| {
                if r.world != world {
                    r.world = world;
                    r.timers = Timers::default();
                }
                r.timers.update(zone, &readings, now());
            });
            Status::Reading
        }
        Err(e) => {
            if e != search.error {
                tracing::warn!(error = %e, "in-game map not readable");
                search.error = e;
            }
            Status::NoPicture
        }
    }
}

type Found = Option<Option<(u32, Vec<map_screen::Reading>)>>;

/// `None`: no game window; `Some(None)`: the in-game map is not open.
fn picture(
    game: &GameMatch,
    owners: &Owners,
    zone: Option<u32>,
    search: &mut Search,
) -> Result<Found, String> {
    let hud_seen = &mut search.hud;
    let Some(mut source) = Source::open(game)? else {
        return Ok(None);
    };
    let grid = source.grid()?;
    // the base the player is at, while the in-game map is closed
    let mut own_base = |source: &Source| -> Result<Found, String> {
        let Some(zone) = zone else {
            return Ok(Some(None));
        };
        let (low, height) = source.low()?;
        let lines = hud::lines(&low, height, zone);
        let reading = lines.reading(zone, owners);
        // for bug reports: which part could not be read
        let seen = (
            lines.region,
            lines.secs.is_some(),
            lines.bar,
            reading.is_some(),
        );
        if seen != *hud_seen {
            *hud_seen = seen;
            tracing::info!(?lines, taken = seen.3, "lines around the minimap");
        }
        Ok(Some(reading.map(|r| (zone, vec![r]))))
    };
    if grid.coloured() < MIN_COLOURED {
        return own_base(&source);
    }
    let one = |z: u32| -> Owners { owners.get(&z).map(|o| (z, o.clone())).into_iter().collect() };
    let found = search
        .before
        .and_then(|b| grid.near(owners, b))
        .or_else(|| zone.and_then(|z| grid.locate(&one(z))))
        .or_else(|| {
            // another continent than the own one is rarely looked at
            if search.all.is_some_and(|t| t.elapsed() < SEARCH_ALL) {
                return None;
            }
            search.all = Some(Instant::now());
            grid.locate(owners)
        });
    let Some(found) = found else {
        return own_base(&source);
    };
    let frame = source.frame()?;
    let Some(fit) = map_screen::locate(&frame, &one(found.zone), Some(found)) else {
        return own_base(&source);
    };
    let Some(held) = owners.get(&fit.zone) else {
        return Ok(Some(None));
    };
    let readings = map_screen::read(&frame, &fit, held);
    // nothing recognised: measure place and size again with the next picture
    let lost = readings.iter().all(|r| r.state == Timer::Hidden);
    search.before = (!lost).then_some(fit);
    search.error.clear();
    if lost {
        // colours of the landscape can look like the map
        return own_base(&source);
    }
    Ok(Some(Some((fit.zone, readings))))
}
