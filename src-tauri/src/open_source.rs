//! Checks a file or folder the app reads on request of the UI (session import,
//! voice packs, custom sounds, crosshair images). The path comes from the open
//! dialog or a drop onto the window; the backend accepts it only if it is an
//! absolute path to an existing regular file with one of the expected
//! extensions (or a folder, where the command takes one), outside the app's
//! own folders. A path the UI made up therefore cannot point the import at
//! the configuration, the session database or arbitrary files.
//! The counterpart for written files is [`crate::save_target`].

use std::path::{Component, Path, PathBuf};

/// What a command accepts.
#[derive(Debug, Clone, Copy)]
pub enum Source<'a> {
    /// A regular file with one of these extensions (lower case, no dot).
    File(&'a [&'a str]),
    /// A folder.
    Dir,
    /// A regular file with one of these extensions, or a folder.
    FileOrDir(&'a [&'a str]),
}

pub const SESSION_FILES: &[&str] = &["json", "xlsx"];
pub const PACK_FILES: &[&str] = &["rtst_vpk", "zip", "rar"];
pub const AUDIO_FILES: &[&str] = ps2_tracker_core::voicepack::AUDIO_EXTENSIONS;
pub const IMAGE_FILES: &[&str] = &["png"];

/// The checked source as a canonical path.
pub fn check(path: &Path, kind: Source<'_>, own_dirs: &[&Path]) -> Result<PathBuf, String> {
    if !path.is_absolute() {
        return Err("choose the file in the dialog".into());
    }
    if path
        .components()
        .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
    {
        return Err("invalid path".into());
    }
    let real = path
        .canonicalize()
        .map_err(|_| "the file or folder does not exist".to_string())?;
    let meta = std::fs::metadata(&real).map_err(|e| e.to_string())?;
    let ext_ok = |exts: &[&str]| {
        // the name the user picked and the real file must both fit
        [path, real.as_path()].iter().all(|p| {
            p.extension()
                .and_then(|x| x.to_str())
                .is_some_and(|x| exts.iter().any(|e| x.eq_ignore_ascii_case(e)))
        })
    };
    let ok = match kind {
        Source::File(exts) => meta.is_file() && ext_ok(exts),
        Source::Dir => meta.is_dir(),
        Source::FileOrDir(exts) => meta.is_dir() || (meta.is_file() && ext_ok(exts)),
    };
    if !ok {
        return Err(match kind {
            Source::File(exts) => format!("only .{} files", exts.join(", .")),
            Source::Dir => "not a folder".into(),
            Source::FileOrDir(exts) => format!("only a folder or .{} files", exts.join(", .")),
        });
    }
    for dir in own_dirs {
        let inside = |d: &Path| real.starts_with(d) || d.starts_with(&real);
        if inside(dir) || dir.canonicalize().is_ok_and(|d| inside(&d)) {
            return Err("not from the app's own folders".into());
        }
    }
    Ok(real)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ps2-open-source-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d.canonicalize().unwrap()
    }

    #[test]
    fn accepts_files_and_folders_of_the_expected_kind() {
        let d = tmp("ok");
        let own = d.join("own");
        std::fs::create_dir_all(&own).unwrap();
        std::fs::write(d.join("s.json"), "{}").unwrap();
        std::fs::write(d.join("Pack.ZIP"), "x").unwrap();
        std::fs::create_dir_all(d.join("pack")).unwrap();
        assert_eq!(
            check(&d.join("s.json"), Source::File(SESSION_FILES), &[&own]).unwrap(),
            d.join("s.json")
        );
        assert!(check(&d.join("Pack.ZIP"), Source::FileOrDir(PACK_FILES), &[&own]).is_ok());
        assert!(check(&d.join("pack"), Source::FileOrDir(PACK_FILES), &[&own]).is_ok());
        assert!(check(&d.join("pack"), Source::Dir, &[&own]).is_ok());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn refuses_other_sources() {
        let d = tmp("bad");
        let own = d.join("own");
        std::fs::create_dir_all(own.join("sub")).unwrap();
        std::fs::write(own.join("config.toml"), "x").unwrap();
        std::fs::write(own.join("sub/s.json"), "{}").unwrap();
        std::fs::write(d.join("key"), "x").unwrap();
        std::fs::write(d.join("a.json"), "{}").unwrap();
        let f = |p: &Path, k| check(p, k, &[&own]);
        // relative, with .. or missing
        assert!(f(Path::new("a.json"), Source::File(SESSION_FILES)).is_err());
        assert!(f(&d.join("own/../a.json"), Source::File(SESSION_FILES)).is_err());
        assert!(f(&d.join("missing.json"), Source::File(SESSION_FILES)).is_err());
        // wrong extension or kind
        assert!(f(&d.join("key"), Source::File(SESSION_FILES)).is_err());
        assert!(f(&d.join("a.json"), Source::File(AUDIO_FILES)).is_err());
        assert!(f(&d.join("a.json"), Source::Dir).is_err());
        assert!(f(&d, Source::File(SESSION_FILES)).is_err());
        // the app's own folders, also a folder that contains them
        assert!(f(&own.join("sub/s.json"), Source::File(SESSION_FILES)).is_err());
        assert!(f(&own.join("sub"), Source::Dir).is_err());
        assert!(f(&d, Source::Dir).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_counts_by_its_target() {
        let d = tmp("link");
        let own = d.join("own");
        std::fs::create_dir_all(&own).unwrap();
        std::fs::write(own.join("config.toml"), "x").unwrap();
        std::fs::write(d.join("secret"), "x").unwrap();
        // a .json name that points into the own folders or at another file
        std::os::unix::fs::symlink(own.join("config.toml"), d.join("in.json")).unwrap();
        std::os::unix::fs::symlink(d.join("secret"), d.join("other.json")).unwrap();
        assert!(check(&d.join("in.json"), Source::File(SESSION_FILES), &[&own]).is_err());
        assert!(check(&d.join("other.json"), Source::File(SESSION_FILES), &[&own]).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
