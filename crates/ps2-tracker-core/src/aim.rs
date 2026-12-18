//! Aim evaluation: shots fired and hits per weapon.
//!
//! The Event Streaming Service reports kills and headshots, but no shots. Shots
//! fired and hits come only from the Census collection `characters_weapon_stat`
//! (stat names `weapon_fire_count` and `weapon_hit_count`, lifetime counters per
//! weapon and vehicle). A session's shots are the difference between those
//! counters at the session start (the *baseline*) and a later reading.
//!
//! Census updates the counters only when the game saves the character's stats,
//! so the values of a running session lag behind and catch up after the
//! logout. Shotguns count every pellet that hits, so their hits can exceed the
//! shots fired (accuracy above 100 %); the values are shown as Census reports
//! them.
//!
//! Nothing here touches the game: these are public Census values.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Shots fired and hits of one weapon.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShotCounts {
    pub fired: u64,
    pub hits: u64,
}

impl ShotCounts {
    /// Hits per shot fired; `None` without shots.
    pub fn accuracy(&self) -> Option<f64> {
        (self.fired > 0).then(|| self.hits as f64 / self.fired as f64)
    }

    fn add(&mut self, o: ShotCounts) {
        self.fired = self.fired.saturating_add(o.fired);
        self.hits = self.hits.saturating_add(o.hits);
    }
}

/// Stat names requested from `characters_weapon_stat`.
pub const FIRE_COUNT: &str = "weapon_fire_count";
pub const HIT_COUNT: &str = "weapon_hit_count";

/// Most weapons kept per session (a character owns a few hundred at most).
pub const MAX_WEAPONS: usize = 10_000;

/// Rows of `characters_weapon_stat` (`item_id`, `stat_name`, `value`) summed
/// per weapon; the same weapon on several vehicles (`vehicle_id`) is one entry.
/// Rows without a weapon (`item_id` 0) or with an unknown stat are skipped.
pub fn parse_shot_counts(rows: &[Value]) -> BTreeMap<u32, ShotCounts> {
    let num = |v: &Value, k: &str| -> Option<u64> {
        match v.get(k)? {
            Value::String(s) => s.parse().ok(),
            Value::Number(n) => n.as_u64(),
            _ => None,
        }
    };
    let mut out: BTreeMap<u32, ShotCounts> = BTreeMap::new();
    for r in rows {
        let Some(id) = num(r, "item_id").and_then(|i| u32::try_from(i).ok()) else {
            continue;
        };
        if id == 0 {
            continue;
        }
        let value = num(r, "value").unwrap_or(0);
        let c = match r.get("stat_name").and_then(Value::as_str) {
            Some(FIRE_COUNT) => ShotCounts {
                fired: value,
                hits: 0,
            },
            Some(HIT_COUNT) => ShotCounts {
                fired: 0,
                hits: value,
            },
            _ => continue,
        };
        if out.len() >= MAX_WEAPONS && !out.contains_key(&id) {
            continue;
        }
        out.entry(id).or_default().add(c);
    }
    out
}

/// Shots of a session: the current counters minus the baseline, only weapons
/// that were fired since. A counter below the baseline (Census reset or a
/// different character) counts as 0.
pub fn session_delta(
    baseline: &BTreeMap<u32, ShotCounts>,
    current: &BTreeMap<u32, ShotCounts>,
) -> BTreeMap<u32, ShotCounts> {
    current
        .iter()
        .filter_map(|(id, c)| {
            let b = baseline.get(id).copied().unwrap_or_default();
            let d = ShotCounts {
                fired: c.fired.saturating_sub(b.fired),
                hits: c.hits.saturating_sub(b.hits),
            };
            (d.fired > 0).then_some((*id, d))
        })
        .collect()
}

/// Sum over all weapons.
pub fn total<'a>(counts: impl IntoIterator<Item = &'a ShotCounts>) -> ShotCounts {
    let mut t = ShotCounts::default();
    for c in counts {
        t.add(*c);
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn c(fired: u64, hits: u64) -> ShotCounts {
        ShotCounts { fired, hits }
    }

    #[test]
    fn parses_and_sums_vehicles() {
        let rows = vec![
            json!({"item_id":"80","stat_name":"weapon_fire_count","value":"1000","vehicle_id":"0"}),
            json!({"item_id":"80","stat_name":"weapon_hit_count","value":"300","vehicle_id":"0"}),
            json!({"item_id":"4000","stat_name":"weapon_fire_count","value":"50","vehicle_id":"1"}),
            json!({"item_id":"4000","stat_name":"weapon_fire_count","value":"25","vehicle_id":"2"}),
            json!({"item_id":"4000","stat_name":"weapon_hit_count","value":10,"vehicle_id":"2"}),
            json!({"item_id":"0","stat_name":"weapon_fire_count","value":"9"}),
            json!({"item_id":"81","stat_name":"weapon_score","value":"9"}),
            json!({"stat_name":"weapon_fire_count","value":"9"}),
        ];
        let m = parse_shot_counts(&rows);
        assert_eq!(m.len(), 2);
        assert_eq!(m[&80], c(1000, 300));
        assert_eq!(m[&4000], c(75, 10));
        assert_eq!(m[&80].accuracy(), Some(0.3));
        assert_eq!(ShotCounts::default().accuracy(), None);
    }

    #[test]
    fn delta_only_fired_weapons() {
        let base = BTreeMap::from([(80, c(1000, 300)), (81, c(10, 1)), (82, c(500, 50))]);
        let now = BTreeMap::from([
            (80, c(1200, 360)),
            (81, c(10, 1)),
            // counter went backwards: no shots, never a wrap-around
            (82, c(400, 40)),
            // new weapon after the start: everything counts
            (90, c(30, 40)),
        ]);
        let d = session_delta(&base, &now);
        assert_eq!(d, BTreeMap::from([(80, c(200, 60)), (90, c(30, 40)),]));
        let t = total(d.values());
        assert_eq!(t, c(230, 100));
    }
}
