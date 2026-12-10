//! Optional video thumbnails through `ffmpegthumbnailer`.
//!
//! The thumbnailer is an optional runtime dependency: when it is on `PATH`,
//! videos get real thumbnails; without it (or when it fails) a video keeps its
//! generic icon. Images never need it, since Rune decodes those itself.

use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

/// The size thumbnails are decoded/generated at, in points. Large enough for
/// the biggest grid zoom on a 2x display, small enough to stay cheap.
pub const THUMB_PT: f32 = 160.0;
pub const THUMB_SCALE: f32 = 2.0;

/// `ffmpegthumbnailer` on `PATH`, looked up once.
pub fn thumbnailer() -> Option<PathBuf> {
    static FOUND: OnceLock<Option<PathBuf>> = OnceLock::new();
    FOUND
        .get_or_init(|| {
            let path = std::env::var_os("PATH")?;
            std::env::split_paths(&path)
                .map(|dir| dir.join("ffmpegthumbnailer"))
                .find(|candidate| candidate.is_file())
        })
        .clone()
}

pub fn cache_dir() -> PathBuf {
    let base = match std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from) {
        Some(dir) if dir.is_absolute() => dir,
        _ => home().join(".cache"),
    };
    base.join("ssfm/thumbnails")
}

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

/// The cache file for a video. The key includes the path, size and
/// modification time, so a changed video gets a fresh thumbnail.
pub fn thumb_path(video: &Path) -> PathBuf {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    video.hash(&mut hasher);
    if let Ok(meta) = std::fs::metadata(video) {
        meta.len().hash(&mut hasher);
        if let Ok(modified) = meta.modified()
            && let Ok(since) = modified.duration_since(std::time::UNIX_EPOCH)
        {
            since.as_secs().hash(&mut hasher);
        }
    }
    cache_dir().join(format!("{:016x}.png", hasher.finish()))
}

/// Runs the thumbnailer for one video. Returns whether `out` now holds a
/// usable thumbnail.
pub fn generate(video: &Path, out: &Path, thumbnailer: &Path) -> bool {
    if let Some(parent) = out.parent()
        && std::fs::create_dir_all(parent).is_err()
    {
        return false;
    }
    let status = Command::new(thumbnailer)
        .arg("-i")
        .arg(video)
        .arg("-o")
        .arg(out)
        .arg("-s")
        .arg("320")
        .arg("-q")
        .arg("6")
        .status();
    let ok = matches!(status, Ok(status) if status.success()) && out.is_file();
    if !ok {
        let _ = std::fs::remove_file(out);
    }
    ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_paths_are_stable_and_under_the_cache_dir() {
        let path = Path::new("/tmp/definitely-not-a-video.mp4");
        let a = thumb_path(path);
        let b = thumb_path(path);
        assert_eq!(a, b);
        assert!(a.starts_with(cache_dir()));
        assert_eq!(a.extension().unwrap(), "png");
        assert_ne!(a, thumb_path(Path::new("/tmp/other.mp4")));
    }

    #[cfg(unix)]
    #[test]
    fn generate_runs_the_thumbnailer_and_keeps_its_output() {
        use std::os::unix::fs::PermissionsExt;

        let dir = std::env::temp_dir().join(format!("ssfm-thumb-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let fake = dir.join("ffmpegthumbnailer");
        std::fs::write(
            &fake,
            "#!/bin/sh\nwhile [ $# -gt 0 ]; do case \"$1\" in -o) out=$2; shift;; esac; shift; done\nprintf fake > \"$out\"\n",
        )
        .unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        let video = dir.join("clip.mp4");
        std::fs::write(&video, "not really a video").unwrap();
        let out = dir.join("thumb.png");
        assert!(generate(&video, &out, &fake));
        assert_eq!(std::fs::read(&out).unwrap(), b"fake");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
