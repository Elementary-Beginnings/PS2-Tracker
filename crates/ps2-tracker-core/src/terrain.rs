//! Terrain pictures behind the map, loaded at runtime and cached locally (like
//! the class icons, see [`crate::class_icons`]).
//!
//! No Daybreak graphic is part of the repository or the packages. The first
//! time a continent is shown with terrain, the app downloads its picture from
//! the ELME player guide ([`BASE`], the same one the web map uses), checks it
//! and keeps it in the cache folder. Without network the map stays plain.

use std::path::{Path, PathBuf};
use std::time::Duration;

/// Folder of the pictures; the path carries nothing about the user.
pub const BASE: &str = "https://playerguide.elme.games/assets/images/maps";
const MAX_BYTES: usize = 2 * 1024 * 1024;
const MAX_PIXELS: u32 = 4096;

/// Zone id → file name. Each picture covers the 8192 m square of the continent.
fn name(zone: u32) -> Option<&'static str> {
    Some(match zone {
        2 => "indar",
        4 => "hossin",
        6 => "amerish",
        8 => "esamir",
        344 => "oshur",
        _ => return None,
    })
}

/// Cache folder for the pictures (created on demand).
pub fn cache_dir() -> Option<PathBuf> {
    crate::class_icons::cache_dir().map(|d| d.with_file_name("map-terrain"))
}

/// Accepts a complete lossy WebP file of a square picture, nothing else.
pub fn check_webp(b: &[u8]) -> Result<(), String> {
    let err = |m: &str| Err(format!("terrain picture: {m}"));
    if b.len() > MAX_BYTES {
        return err("too large");
    }
    if b.len() < 30 || &b[..4] != b"RIFF" || &b[8..16] != b"WEBPVP8 " {
        return err("not a lossy WebP file");
    }
    let riff = u32::from_le_bytes([b[4], b[5], b[6], b[7]]) as usize;
    if riff.checked_add(8) != Some(b.len()) {
        return err("incomplete");
    }
    // key frame start code, then width and height (14 bits each)
    if b[23..26] != [0x9d, 0x01, 0x2a] {
        return err("no key frame");
    }
    let side = |i: usize| u32::from(u16::from_le_bytes([b[i], b[i + 1]]) & 0x3FFF);
    let (w, h) = (side(26), side(28));
    if w == 0 || w != h || w > MAX_PIXELS {
        return err("unexpected size");
    }
    Ok(())
}

/// Cached picture, if present and valid.
fn cached(path: &Path) -> Option<Vec<u8>> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_BYTES as u64 {
        return None;
    }
    let b = std::fs::read(path).ok()?;
    check_webp(&b).ok()?;
    Some(b)
}

async fn download(url: &str) -> Result<Vec<u8>, String> {
    let e = |e: reqwest::Error| e.to_string();
    let resp = reqwest::Client::builder()
        .user_agent(concat!("ps2-tracker/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(45))
        // the picture comes from this host or not at all
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(e)?
        .get(url)
        .send()
        .await
        .map_err(e)?;
    if resp.status() != reqwest::StatusCode::OK {
        return Err(format!("terrain picture: HTTP {}", resp.status()));
    }
    let b = crate::census::read_limited(resp, MAX_BYTES)
        .await
        .map_err(|e| e.to_string())?;
    check_webp(&b)?;
    Ok(b)
}

/// The picture of a continent from the cache, else from [`BASE`].
pub async fn load(dir: &Path, zone: u32) -> Result<Vec<u8>, String> {
    load_from(BASE, dir, zone).await
}

async fn load_from(base: &str, dir: &Path, zone: u32) -> Result<Vec<u8>, String> {
    let name = name(zone).ok_or_else(|| format!("no terrain for zone {zone}"))?;
    let path = dir.join(format!("{name}.webp"));
    if let Some(b) = cached(&path) {
        return Ok(b);
    }
    let b = download(&format!("{base}/{name}.webp")).await?;
    let store = || {
        std::fs::create_dir_all(dir)?;
        let tmp = path.with_extension("webp.tmp");
        std::fs::write(&tmp, &b)?;
        std::fs::rename(&tmp, &path)
    };
    // a read-only cache costs a download per start, not the picture
    if let Err(e) = store() {
        tracing::warn!(error = %e, "terrain picture not cached");
    }
    Ok(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn webp(w: u16, h: u16) -> Vec<u8> {
        let mut b = b"RIFF\0\0\0\0WEBPVP8 \x0a\0\0\0\0\0\0\x9d\x01\x2a".to_vec();
        b.extend(w.to_le_bytes());
        b.extend(h.to_le_bytes());
        let n = (b.len() - 8) as u32;
        b[4..8].copy_from_slice(&n.to_le_bytes());
        b
    }

    #[test]
    fn accepts_only_complete_square_webp() {
        assert_eq!(check_webp(&webp(2048, 2048)), Ok(()));
        assert!(check_webp(&webp(2048, 1024)).is_err());
        assert!(check_webp(&webp(8192, 8192)).is_err());
        assert!(check_webp(&webp(0, 0)).is_err());
        let mut cut = webp(2048, 2048);
        cut.pop();
        assert!(check_webp(&cut).is_err());
        let mut long = webp(2048, 2048);
        long.push(0);
        assert!(check_webp(&long).is_err());
        assert!(check_webp(b"<html>not found</html>, and some more text").is_err());
        assert!(check_webp(b"").is_err());
    }

    /// Answers one request with `body` and returns the address.
    async fn serve(status: &'static str, body: Vec<u8>) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut s, _) = l.accept().await.unwrap();
            let _ = s.read(&mut [0; 2048]).await;
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nLocation: /x\r\nConnection: close\r\n\r\n",
                body.len()
            );
            s.write_all(head.as_bytes()).await.unwrap();
            s.write_all(&body).await.unwrap();
        });
        format!("http://{addr}")
    }

    #[tokio::test]
    async fn downloads_once_then_uses_the_cache() {
        let dir = std::env::temp_dir().join(format!("ps2t-terrain-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let base = serve("302 Found", webp(2048, 2048)).await;
        assert!(load_from(&base, &dir, 2).await.is_err(), "no redirects");
        let base = serve("200 OK", b"<html></html>".to_vec()).await;
        assert!(load_from(&base, &dir, 2).await.is_err());
        assert!(!dir.exists(), "a refused answer is not stored");

        let base = serve("200 OK", webp(2048, 2048)).await;
        assert_eq!(load_from(&base, &dir, 2).await.unwrap(), webp(2048, 2048));
        // the server is gone: this one comes from the cache
        assert_eq!(load_from(&base, &dir, 2).await.unwrap(), webp(2048, 2048));
        assert!(load_from(&base, &dir, 4).await.is_err());
        assert!(load_from(&base, &dir, 96).await.is_err(), "unknown zone");
        let _ = std::fs::remove_dir_all(dir);
    }
}
