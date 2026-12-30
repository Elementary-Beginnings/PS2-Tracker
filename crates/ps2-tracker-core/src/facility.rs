//! Bases that were just captured or defended (`FacilityControl` of the event
//! stream), in terms of the map: region instead of facility.

use std::collections::{HashMap, VecDeque};
use std::sync::LazyLock;

use serde::Serialize;

use crate::events::FacilityControl;
use crate::territory::{Owners, WORLDS};

const WARPGATE: u32 = 7;

/// facility id → (zone, map region, facility type). From Census `map_region`,
/// the same bases as in the map data of the interface (a test compares them).
static FACILITIES: LazyLock<HashMap<u32, (u32, u32, u32)>> = LazyLock::new(|| {
    include_str!("facilities.csv")
        .lines()
        .filter_map(|l| {
            let mut n = l.split(',').map(|x| x.parse::<u32>().ok());
            let mut next = || n.next().flatten();
            Some((next()?, (next()?, next()?, next()?)))
        })
        .collect()
});

/// One base that changed hands or was held (`from == to`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FacilityUpdate {
    pub world_id: u32,
    pub zone: u32,
    pub region: u32,
    pub from: u8,
    pub to: u8,
    /// Unix seconds.
    pub at: i64,
    /// Tag of the outfit that captured the base, once it is looked up.
    pub outfit: Option<String>,
}

impl FacilityUpdate {
    /// `None` for anything that is not on the map: other servers and zones,
    /// bases without an owner (a continent opens) and warpgates.
    pub fn new(e: &FacilityControl) -> Option<Self> {
        let &(zone, region, kind) = FACILITIES.get(&e.facility_id)?;
        let faction = |f: u32| u8::try_from(f).ok().filter(|f| (1..=4).contains(f));
        // instanced zones carry their definition in the low 16 bits
        if kind == WARPGATE || e.zone_id & 0xFFFF != zone || !WORLDS.contains(&e.world_id) {
            return None;
        }
        Some(Self {
            world_id: e.world_id,
            zone,
            region,
            from: faction(e.old_faction_id)?,
            to: faction(e.new_faction_id)?,
            at: e.timestamp,
            outfit: None,
        })
    }

    /// From a row of Census `world_event` (type `FACILITY`), with the id of
    /// the outfit.
    pub fn from_history(row: &serde_json::Value) -> Option<(Self, u64)> {
        let num = |k: &str| row.get(k)?.as_str()?.parse::<u64>().ok();
        let small = |k: &str| u32::try_from(num(k)?).ok();
        let e = FacilityControl {
            timestamp: i64::try_from(num("timestamp")?).ok()?,
            world_id: small("world_id")?,
            zone_id: small("zone_id")?,
            facility_id: small("facility_id")?,
            new_faction_id: small("faction_new")?,
            old_faction_id: small("faction_old")?,
            outfit_id: num("outfit_id").unwrap_or(0),
        };
        Some((Self::new(&e)?, e.outfit_id))
    }

    pub fn captured(&self) -> bool {
        self.from != self.to
    }
}

/// The updates of the last hour, newest last.
#[derive(Debug, Default)]
pub struct Recent(VecDeque<FacilityUpdate>);

impl Recent {
    pub const KEEP_SECS: i64 = 3600;
    /// More than four servers produce in an hour (400 on a busy one).
    const MAX: usize = 3000;
    /// Census may still name the old owner for a while after a capture.
    const CENSUS_LAG: i64 = 180;

    fn knows(&self, u: &FacilityUpdate) -> bool {
        self.0
            .iter()
            .any(|x| (x.world_id, x.region, x.at, x.to) == (u.world_id, u.region, u.at, u.to))
    }

    /// Adds what happened before the stream was connected; the new ones.
    pub fn fill(&mut self, older: Vec<FacilityUpdate>) -> Vec<FacilityUpdate> {
        let mut new = older;
        new.retain(|u| !self.knows(u));
        self.0.extend(new.iter().cloned());
        self.0.make_contiguous().sort_by_key(|x| x.at);
        new
    }

    /// `false`: known already (the stream repeats events after a reconnect).
    pub fn push(&mut self, u: FacilityUpdate) -> bool {
        if self.knows(&u) {
            return false;
        }
        while self.0.len() >= Self::MAX
            || self
                .0
                .front()
                .is_some_and(|x| x.at < u.at - Self::KEEP_SECS)
        {
            self.0.pop_front();
        }
        self.0.push_back(u);
        true
    }

    /// Adds the outfit tag; the changed update, if it is still kept.
    pub fn set_outfit(&mut self, u: &FacilityUpdate, tag: &str) -> Option<FacilityUpdate> {
        let x = self.0.iter_mut().find(|x| *x == u)?;
        x.outfit = Some(tag.to_owned());
        Some(x.clone())
    }

    pub fn of(&self, world: u32, now: i64) -> Vec<FacilityUpdate> {
        self.0
            .iter()
            .filter(|x| x.world_id == world && x.at > now - Self::KEEP_SECS)
            .cloned()
            .collect()
    }

    /// Puts captures that Census may not know yet into its answer.
    pub fn apply(&self, world: u32, fetched_at: i64, owners: &mut Owners) {
        for x in &self.0 {
            if x.world_id == world
                && x.at > fetched_at - Self::CENSUS_LAG
                && let Some(zone) = owners.get_mut(&x.zone)
            {
                zone.insert(x.region, x.to);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    fn ev(facility_id: u32, old: u32, new: u32, timestamp: i64) -> FacilityControl {
        FacilityControl {
            timestamp,
            world_id: 10,
            zone_id: 2,
            facility_id,
            new_faction_id: new,
            old_faction_id: old,
            outfit_id: 0,
        }
    }

    #[test]
    fn same_bases_as_the_map_of_the_interface() {
        let raw: serde_json::Value =
            serde_json::from_str(include_str!("../../../src/lib/map/regions.json")).unwrap();
        let mut map = BTreeSet::new();
        for (zone, c) in raw.as_object().unwrap() {
            for r in c["regions"].as_array().unwrap() {
                let kind = r["t"].as_u64().unwrap();
                if kind != 0 {
                    let zone: u32 = zone.parse().unwrap();
                    map.insert((zone, r["id"].as_u64().unwrap() as u32, kind as u32));
                }
            }
        }
        let table: BTreeSet<_> = FACILITIES.values().copied().collect();
        assert_eq!(table, map);
        assert_eq!(FACILITIES.len(), map.len());
        assert!(
            table
                .iter()
                .all(|(z, ..)| crate::territory::ZONES.contains(z))
        );
    }

    #[test]
    fn only_what_is_on_the_map() {
        let u = FacilityUpdate::new(&ev(201, 1, 3, 50)).unwrap();
        assert_eq!((u.zone, u.region, u.from, u.to), (2, 2402, 1, 3));
        assert!(u.captured());
        assert!(!FacilityUpdate::new(&ev(201, 3, 3, 50)).unwrap().captured());
        // continent opens, unknown base, instance of another zone, other server
        assert_eq!(FacilityUpdate::new(&ev(201, 0, 3, 50)), None);
        assert_eq!(FacilityUpdate::new(&ev(1, 1, 3, 50)), None);
        let mut e = ev(201, 1, 3, 50);
        e.zone_id = 4;
        assert_eq!(FacilityUpdate::new(&e), None);
        e.zone_id = (9 << 16) | 2;
        assert!(FacilityUpdate::new(&e).is_some());
        e.world_id = 17;
        assert_eq!(FacilityUpdate::new(&e), None);
        let gate = FACILITIES.iter().find(|(_, v)| v.2 == WARPGATE && v.0 == 2);
        assert_eq!(FacilityUpdate::new(&ev(*gate.unwrap().0, 1, 3, 50)), None);
    }

    #[test]
    fn an_hour_without_repeats() {
        let mut r = Recent::default();
        let u = |at| FacilityUpdate::new(&ev(201, 1, 3, at)).unwrap();
        assert!(r.push(u(1000)));
        assert!(!r.push(u(1000)));
        assert!(r.push(u(1010)));
        assert_eq!(r.of(10, 1020).len(), 2);
        assert!(r.of(1, 1020).is_empty());
        assert_eq!(
            r.set_outfit(&u(1010), "ELME").unwrap().outfit.as_deref(),
            Some("ELME")
        );
        assert_eq!(r.set_outfit(&u(7), "ELME"), None);
        // the tag does not make a repeated event new
        assert!(!r.push(u(1010)));
        assert!(r.push(u(1005 + Recent::KEEP_SECS)));
        assert_eq!(r.0.len(), 2, "the first one is older than an hour");
    }

    #[test]
    fn history_of_census() {
        let row = serde_json::json!({"facility_id": "201", "faction_old": "1", "faction_new": "3",
            "duration_held": "364", "objective_id": "0", "timestamp": "900", "zone_id": "2",
            "world_id": "10", "event_type": "FacilityControl", "outfit_id": "42"});
        let (old, outfit) = FacilityUpdate::from_history(&row).unwrap();
        assert_eq!(
            (old.region, old.from, old.to, old.at, outfit),
            (2402, 1, 3, 900, 42)
        );
        assert_eq!(
            FacilityUpdate::from_history(&serde_json::json!({"facility_id": "201"})),
            None
        );
        // the stream was faster: older ones go before, known ones are left out
        let mut r = Recent::default();
        let now = FacilityUpdate::new(&ev(201, 3, 3, 1000)).unwrap();
        r.push(now.clone());
        assert_eq!(r.fill(vec![now.clone(), old.clone()]), vec![old.clone()]);
        assert_eq!(r.of(10, 1100), vec![old.clone(), now]);
        assert!(r.fill(vec![old]).is_empty());
    }

    #[test]
    fn census_may_lag_behind() {
        let mut r = Recent::default();
        r.push(FacilityUpdate::new(&ev(201, 1, 3, 1000)).unwrap());
        let census = || Owners::from([(2, BTreeMap::from([(2402, 1), (2403, 2)]))]);
        let mut o = census();
        r.apply(10, 1100, &mut o);
        assert_eq!(o[&2], BTreeMap::from([(2402, 3), (2403, 2)]));
        // later the answer of Census counts, and other servers are not touched
        for (world, at) in [(10, 2000), (1, 1100)] {
            let mut o = census();
            r.apply(world, at, &mut o);
            assert_eq!(o, census());
        }
    }
}
