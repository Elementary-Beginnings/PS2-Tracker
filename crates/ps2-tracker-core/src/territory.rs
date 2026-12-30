//! Territory control of the continents (Census `map`): which faction holds
//! which map region.

use std::collections::BTreeMap;

use serde_json::Value;

/// Continents of the map: Indar, Hossin, Amerish, Esamir, Oshur.
pub const ZONES: [u32; 5] = [2, 4, 6, 8, 344];

/// Servers with a map in Census: Wainwright, Osprey, SolTech, Jaeger.
pub const WORLDS: [u32; 4] = [10, 1, 40, 19];

/// Zone id → region id → faction (1 VS, 2 NC, 3 TR, 4 NSO).
pub type Owners = BTreeMap<u32, BTreeMap<u32, u8>>;

/// Census sends numbers as strings, sometimes as numbers.
fn num(v: Option<&Value>) -> Option<u32> {
    match v? {
        Value::String(s) => s.parse().ok(),
        Value::Number(n) => n.as_u64().and_then(|n| u32::try_from(n).ok()),
        _ => None,
    }
}

/// Reads the rows of `map_list`. Regions without an owner (faction 0) and
/// zones that are not on the map are left out.
pub fn parse_owners(zones: &[Value]) -> Owners {
    let mut out = Owners::new();
    for zone in zones {
        // instanced zones carry their definition in the low 16 bits
        let Some(id) = num(zone.get("ZoneId")).map(|z| z & 0xFFFF) else {
            continue;
        };
        if !ZONES.contains(&id) {
            continue;
        }
        let regions = out.entry(id).or_default();
        let rows = zone.pointer("/Regions/Row").and_then(Value::as_array);
        for row in rows.into_iter().flatten() {
            let region = num(row.pointer("/RowData/RegionId"));
            let faction = num(row.pointer("/RowData/FactionId"));
            if let (Some(r), Some(f @ 1..=4)) = (region, faction) {
                regions.insert(r, f as u8);
            }
        }
    }
    out
}

#[cfg(feature = "app")]
impl crate::CensusClient {
    /// Territory control of all [`ZONES`] on one server, in one request.
    pub async fn territory(&self, world: u32) -> Result<Owners, crate::census::CensusError> {
        let zones = ZONES.map(|z| z.to_string()).join(",");
        let rows = self
            .get(
                "map",
                &[("world_id", world.to_string()), ("zone_ids", zones)],
            )
            .await?;
        let owners = parse_owners(&rows);
        if owners.values().all(BTreeMap::is_empty) {
            return Err(crate::census::CensusError::Shape(
                "map: no regions in the answer".into(),
            ));
        }
        Ok(owners)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn owners_per_zone() {
        let rows = json!([
            {"ZoneId": "2", "Regions": {"IsList": "1", "Row": [
                {"RowData": {"RegionId": "2101", "FactionId": "3"}},
                {"RowData": {"RegionId": "2102", "FactionId": "0"}},
                {"RowData": {"RegionId": "2103", "FactionId": "4"}},
                {"RowData": {"RegionId": "x", "FactionId": "1"}}]}},
            {"ZoneId": "96", "Regions": {"Row": [{"RowData": {"RegionId": "1", "FactionId": "1"}}]}},
            {"ZoneId": (7 << 16) | 344, "Regions": {"Row": [{"RowData": {"RegionId": 18300, "FactionId": 2}}]}},
            {"Regions": {}}
        ]);
        let o = parse_owners(rows.as_array().unwrap());
        assert_eq!(o.len(), 2, "the VR training zone is not on the map");
        assert_eq!(o[&2], BTreeMap::from([(2101, 3), (2103, 4)]));
        assert_eq!(o[&344][&18300], 2, "instanced zone, JSON numbers");
        assert!(parse_owners(&[]).is_empty());
    }
}
