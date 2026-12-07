//! Weapon pictures for the kill symbol, loaded at runtime from Census and
//! cached locally (like the class icons, see [`crate::class_icons`]).
//!
//! No Daybreak graphic is part of the repository or the packages. On first use
//! of a weapon the app asks Census for its `image_id` (one small request
//! through the shared rate limiter), downloads
//! `https://census.daybreakgames.com/files/ps2/images/static/<image_id>.png`
//! (no service ID in the path), checks it (real PNG, at most 256×256 pixels
//! and 64 KB) and keeps it in the cache folder
//! (`$XDG_CACHE_HOME/ps2-tracker/weapon-icons/`). The UI gets it as a data
//! URL, so the content security policy needs no image host. Without network
//! the UI keeps its own weapon symbol.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::census::CensusClient;
use crate::class_icons::{MAX_BYTES, check_png};

/// Cache folder for the pictures (created on demand).
pub fn cache_dir() -> Option<PathBuf> {
    crate::class_icons::cache_dir().map(|d| d.with_file_name("weapon-icons"))
}

fn file(dir: &Path, image_id: u32) -> PathBuf {
    // the name is built from the number only
    dir.join(format!("{image_id}.png"))
}

/// Cached picture, if present and valid.
pub fn cached(dir: &Path, image_id: u32) -> Option<Vec<u8>> {
    let p = file(dir, image_id);
    let meta = std::fs::symlink_metadata(&p).ok()?;
    if !meta.is_file() || meta.len() > MAX_BYTES as u64 {
        return None;
    }
    let b = std::fs::read(p).ok()?;
    check_png(&b).ok()?;
    Some(b)
}

/// `image_id` of an item row (`None` if the item has no picture).
pub fn parse_image_id(rows: &[Value]) -> Option<u32> {
    let v = rows.first()?.get("image_id")?;
    match v {
        Value::String(s) => s.parse().ok(),
        Value::Number(n) => n.as_u64().and_then(|n| u32::try_from(n).ok()),
        _ => None,
    }
    .filter(|id| *id != 0)
}

/// The picture of a weapon: image ID from Census, then the PNG from the
/// cache or Census (stored in the cache). `Ok(None)`: the item has no picture.
pub async fn load(
    census: &CensusClient,
    dir: &Path,
    item_id: u32,
) -> Result<Option<Vec<u8>>, String> {
    let rows = census
        .get(
            "item",
            &[
                ("item_id", item_id.to_string()),
                ("c:show", "item_id,image_id".into()),
            ],
        )
        .await
        .map_err(|e| e.to_string())?;
    let Some(image_id) = parse_image_id(&rows) else {
        return Ok(None);
    };
    if let Some(b) = cached(dir, image_id) {
        return Ok(Some(b));
    }
    let bytes = census
        .static_image(image_id, MAX_BYTES)
        .await
        .map_err(|e| e.to_string())?;
    check_png(&bytes)?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let p = file(dir, image_id);
    let tmp = p.with_extension("png.tmp");
    std::fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &p).map_err(|e| e.to_string())?;
    Ok(Some(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn image_id_from_census_rows() {
        // shape as Census answered on 2026-12-07 (item 7214)
        let rows = vec![json!({"item_id": "7214", "image_id": "9715"})];
        assert_eq!(parse_image_id(&rows), Some(9715));
        assert_eq!(parse_image_id(&[json!({"item_id": "1"})]), None);
        assert_eq!(parse_image_id(&[json!({"image_id": "0"})]), None);
        assert_eq!(parse_image_id(&[]), None);
    }

    #[test]
    fn cache_reads_only_valid_pngs() {
        let dir = std::env::temp_dir().join(format!("ps2t-wi-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("5.png"), b"not a png").unwrap();
        assert!(cached(&dir, 5).is_none());
        assert!(cached(&dir, 6).is_none());
        let _ = std::fs::remove_dir_all(dir);
        assert!(cache_dir().is_none_or(|d| d.ends_with("weapon-icons")));
    }
}
