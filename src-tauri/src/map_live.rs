//! Captured and defended bases the moment they happen: a connection to the
//! event stream that only runs while a window shows the map.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use ps2_tracker_core::ess::{self, EssConfig, EssUpdate};
use ps2_tracker_core::events::GameEvent;
use ps2_tracker_core::facility::{FacilityUpdate, Recent};
use ps2_tracker_core::territory::{Owners, WORLDS};
use tauri::{AppHandle, Emitter};
use tokio::sync::{mpsc, watch};

use crate::commands::Territory;
use crate::engine::state;
use crate::state::{lock, now};

/// The views ask every 30 seconds; without a view the connection ends.
const IDLE_SECS: i64 = 120;
const EVENT: &str = "facility-control";
/// The last hour is there: the windows ask for the territory again.
const HISTORY: &str = "facility-history";

#[derive(Default)]
struct Live {
    recent: Recent,
    connected: bool,
    asked: i64,
    /// Owners of the server a window shows, with the captures since.
    owners: Option<(u32, Owners)>,
    /// The running connection and the service ID it uses.
    running: Option<(String, watch::Sender<bool>)>,
    /// Outfit id → tag, `None`: no such outfit.
    outfits: HashMap<u64, Option<String>>,
    /// Servers whose last hour is loaded and continued by the stream.
    history: HashSet<u32>,
}

static LIVE: Mutex<Option<Live>> = Mutex::new(None);

fn with<T>(f: impl FnOnce(&mut Live) -> T) -> T {
    f(lock(&LIVE).get_or_insert_default())
}

/// Adds the events to the answer of Census.
pub fn complete(mut t: Territory) -> Territory {
    with(|l| {
        l.recent.apply(t.world_id, t.fetched_at, &mut t.zones);
        l.owners = Some((t.world_id, t.zones.clone()));
        t.events = l.recent.of(t.world_id, now());
        t.live = l.connected;
    });
    (t.captures, t.reader) = crate::map_reader::now_showing(t.world_id);
    t
}

/// Server and owners of the map that is being looked at; `None` while no
/// window shows one.
pub fn shown() -> Option<(u32, Owners)> {
    with(|l| {
        (now() - l.asked <= IDLE_SECS)
            .then(|| l.owners.clone())
            .flatten()
    })
}

/// A window shows the map: starts the connection unless it runs already with
/// the current service ID.
pub fn keep_running(app: &AppHandle) {
    let sid = state(app)
        .cfg()
        .census
        .resolve()
        .map(|s| s.expose().to_owned())
        .unwrap_or_else(|_| ps2_tracker_core::service_id::EXAMPLE.to_owned());
    let stop = with(|l| {
        l.asked = now();
        if l.running.as_ref().is_some_and(|(s, _)| *s == sid) {
            return None;
        }
        if let Some((_, old)) = l.running.take() {
            let _ = old.send(true);
        }
        let (tx, rx) = watch::channel(false);
        l.connected = false;
        l.running = Some((sid.clone(), tx));
        Some(rx)
    });
    if let Some(stop) = stop {
        tauri::async_runtime::spawn(run(app.clone(), sid, stop));
    }
}

/// What happened on the server before the stream was connected, once per
/// connection.
pub fn load_history(app: &AppHandle, world: u32) {
    if !with(|l| l.connected && l.history.insert(world)) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let after = now() - Recent::KEEP_SECS;
        let rows = match state(&app).census().facility_history(world, after).await {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!(error = %e, world, "last hour of captures not loaded");
                // the next request of the map tries again
                with(|l| l.history.remove(&world));
                return;
            }
        };
        let outfits: HashMap<(u32, i64), u64> = rows
            .iter()
            .filter(|(u, id)| u.captured() && *id != 0)
            .map(|(u, id)| ((u.region, u.at), *id))
            .collect();
        let new = with(|l| l.recent.fill(rows.into_iter().map(|(u, _)| u).collect()));
        if let Err(e) = app.emit(HISTORY, world) {
            tracing::warn!(error = %e, "last hour not announced");
        }
        // newest first: these are at the top of the list
        for u in new.into_iter().rev() {
            if let Some(id) = outfits.get(&(u.region, u.at)) {
                add_outfit(app.clone(), u, *id).await;
            }
        }
    });
}

async fn run(app: AppHandle, sid: String, stop: watch::Receiver<bool>) {
    let (tx, mut rx) = mpsc::channel(64);
    let (_none, characters) = watch::channel(Vec::new());
    let stream = tauri::async_runtime::spawn(ess::run(
        EssConfig::facilities(sid.clone(), &WORLDS),
        tx,
        stop,
        characters,
    ));
    let mut check = tokio::time::interval(std::time::Duration::from_secs(20));
    loop {
        tokio::select! {
            u = rx.recv() => match u {
                // replaced by a connection with another service ID
                None => return,
                Some(EssUpdate::Connected) => {
                    with(|l| {
                        l.connected = true;
                        // fills the gap since the last connection as well
                        l.history.clear();
                    });
                    // the windows ask again, which loads the last hour
                    let _ = app.emit(HISTORY, 0);
                }
                Some(EssUpdate::Disconnected { .. }) => with(|l| l.connected = false),
                Some(EssUpdate::Event(GameEvent::FacilityControl(e))) => {
                    let Some(u) = FacilityUpdate::new(&e) else { continue };
                    let new = with(|l| {
                        if let Some((world, owners)) = &mut l.owners
                            && *world == u.world_id
                            && let Some(of) = owners.get_mut(&u.zone)
                        {
                            of.insert(u.region, u.to);
                        }
                        l.recent.push(u.clone())
                    });
                    crate::map_reader::decided(&app, u.world_id, u.zone, u.region);
                    if new {
                        emit(&app, &u);
                        if u.captured() && e.outfit_id != 0 {
                            tauri::async_runtime::spawn(add_outfit(app.clone(), u, e.outfit_id));
                        }
                    }
                }
                Some(EssUpdate::Event(_)) => {}
            },
            _ = check.tick() => {
                let ended = with(|l| {
                    let idle = now() - l.asked > IDLE_SECS;
                    let mine = l.running.as_ref().is_some_and(|(s, _)| *s == sid);
                    if idle && mine {
                        l.running = None;
                        l.connected = false;
                    }
                    idle && mine
                });
                if ended {
                    stream.abort();
                    tracing::debug!("map closed, stream of captures ended");
                    return;
                }
            }
        }
    }
}

fn emit(app: &AppHandle, u: &FacilityUpdate) {
    if let Err(e) = app.emit(EVENT, u) {
        tracing::warn!(error = %e, "capture not sent to the windows");
    }
}

/// The same update again, with the tag of the outfit.
async fn add_outfit(app: AppHandle, u: FacilityUpdate, id: u64) {
    let known = with(|l| l.outfits.get(&id).cloned());
    let tag = match known {
        Some(t) => t,
        None => match state(&app).census().outfit_tag(id).await {
            Ok(t) => {
                with(|l| l.outfits.insert(id, t.clone()));
                t
            }
            Err(e) => {
                tracing::debug!(error = %e, "outfit of a capture not found");
                return;
            }
        },
    };
    if let Some(tag) = tag
        && let Some(u) = with(|l| l.recent.set_outfit(&u, &tag))
    {
        emit(&app, &u);
    }
}
