//! Reading directories into a sorted, display-ready listing, and the small
//! formatting helpers the views share.

use std::cmp::Ordering;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// What an entry is, as far as the file manager cares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Dir,
    File,
    Other,
}

/// A finer classification used only to pick an icon and a thumbnail source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    Dir,
    Image,
    Video,
    Audio,
    Archive,
    Pdf,
    Text,
    Code,
    Other,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub kind: Kind,
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub hidden: bool,
}

impl Entry {
    pub fn file_kind(&self) -> FileKind {
        match self.kind {
            Kind::Dir => FileKind::Dir,
            _ => file_kind(&self.name),
        }
    }
}

/// Reads `dir`, sorted directories first and then naturally by name. Hidden
/// entries (a leading dot) are returned too; the caller decides what to show.
pub fn read_dir(dir: &Path) -> std::io::Result<Vec<Entry>> {
    let mut entries = Vec::new();
    for item in fs::read_dir(dir)? {
        let Ok(item) = item else { continue };
        let name = item.file_name().to_string_lossy().into_owned();
        let path = item.path();
        let Ok(meta) = item.metadata() else { continue };
        let kind = if meta.is_dir() {
            Kind::Dir
        } else if meta.is_file() {
            Kind::File
        } else {
            Kind::Other
        };
        entries.push(Entry {
            hidden: name.starts_with('.'),
            name,
            path,
            kind,
            size: meta.len(),
            modified: meta.modified().ok(),
        });
    }
    entries.sort_by(|a, b| {
        let by_kind = (a.kind != Kind::Dir).cmp(&(b.kind != Kind::Dir));
        by_kind
            .then_with(|| natural_cmp(&a.name, &b.name))
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok(entries)
}

/// Orders `a` before `b`, comparing runs of digits by value so `file2` comes
/// before `file10`. Case-insensitive.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let mut a = a.chars().peekable();
    let mut b = b.chars().peekable();
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let mut n = 0u128;
                while let Some(d) = a.peek().copied().filter(char::is_ascii_digit) {
                    n = n
                        .saturating_mul(10)
                        .saturating_add((d as u8 - b'0') as u128);
                    a.next();
                }
                let mut m = 0u128;
                while let Some(d) = b.peek().copied().filter(char::is_ascii_digit) {
                    m = m
                        .saturating_mul(10)
                        .saturating_add((d as u8 - b'0') as u128);
                    b.next();
                }
                match n.cmp(&m) {
                    Ordering::Equal => continue,
                    other => return other,
                }
            }
            (Some(x), Some(y)) => {
                let (x, y) = (x.to_lowercase().next(), y.to_lowercase().next());
                match x.cmp(&y) {
                    Ordering::Equal => {
                        a.next();
                        b.next();
                    }
                    other => return other,
                }
            }
        }
    }
}

/// A compact, human-readable byte count (1.4 MB, 12 KB, 310 B).
pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if value < 10.0 {
        format!("{value:.1} {}", UNITS[unit])
    } else {
        format!("{value:.0} {}", UNITS[unit])
    }
}

/// Free space on the filesystem holding `path`, in bytes.
pub fn free_space(path: &Path) -> Option<u64> {
    rustix::fs::statvfs(path)
        .ok()
        .map(|stat| (stat.f_bavail as u128 * stat.f_frsize as u128).min(u64::MAX as u128) as u64)
}

/// A short, timezone-free age: "now", "5m ago", "3h ago", "2d ago".
pub fn relative_time(modified: Option<SystemTime>) -> String {
    let Some(modified) = modified else {
        return String::new();
    };
    let age = SystemTime::now()
        .duration_since(modified)
        .unwrap_or(Duration::ZERO);
    let secs = age.as_secs();
    if secs < 60 {
        "now".into()
    } else if secs < 60 * 60 {
        format!("{}m ago", secs / 60)
    } else if secs < 60 * 60 * 24 {
        format!("{}h ago", secs / 3600)
    } else if secs < 60 * 60 * 24 * 365 {
        format!("{}d ago", secs / 86400)
    } else {
        format!("{}y ago", secs / (86400 * 365))
    }
}

fn extension(name: &str) -> String {
    Path::new(name)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

/// Classifies a file name by its extension.
pub fn file_kind(name: &str) -> FileKind {
    let ext = extension(name);
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico" | "avif" | "svg" | "tif"
        | "tiff" | "heic" | "jxl" => FileKind::Image,
        "mp4" | "mkv" | "webm" | "avi" | "mov" | "m4v" | "mpg" | "mpeg" | "ogv" | "wmv" => {
            FileKind::Video
        }
        "mp3" | "ogg" | "opus" | "flac" | "wav" | "m4a" | "aac" => FileKind::Audio,
        "zip" | "tar" | "gz" | "bz2" | "xz" | "zst" | "7z" | "rar" => FileKind::Archive,
        "pdf" => FileKind::Pdf,
        "rs" | "ts" | "tsx" | "js" | "jsx" | "py" | "c" | "h" | "cpp" | "hpp" | "go" | "java"
        | "rb" | "sh" | "bash" | "zsh" | "fish" | "lua" | "nix" | "css" | "html" | "htm"
        | "sql" => FileKind::Code,
        "txt" | "md" | "rst" | "log" | "csv" | "tsv" | "json" | "toml" | "yaml" | "yml" | "ini"
        | "conf" | "cfg" | "xml" => FileKind::Text,
        _ => FileKind::Other,
    }
}

/// Whether a file can bring its own thumbnail: Rune decodes these formats.
pub fn is_thumbnail_image(name: &str) -> bool {
    matches!(
        extension(name).as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico" | "avif" | "svg" | "tif" | "tiff"
    )
}

/// Whether a file is a video, the one kind an external thumbnailer helps with.
pub fn is_video(name: &str) -> bool {
    file_kind(name) == FileKind::Video
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_order_puts_numbers_in_value_order() {
        assert_eq!(natural_cmp("file2", "file10"), Ordering::Less);
        assert_eq!(natural_cmp("File10", "file9"), Ordering::Greater);
        assert_eq!(natural_cmp("a", "a"), Ordering::Equal);
        assert_eq!(natural_cmp("2", "10"), Ordering::Less);
        assert_eq!(natural_cmp("abc", "abd"), Ordering::Less);
    }

    #[test]
    fn sizes_read_as_units() {
        assert_eq!(human_size(0), "0 B");
        assert_eq!(human_size(999), "999 B");
        assert_eq!(human_size(1024), "1.0 KB");
        assert_eq!(human_size(1536), "1.5 KB");
        assert_eq!(human_size(10 * 1024), "10 KB");
        assert_eq!(human_size(5 * 1024 * 1024 * 1024), "5.0 GB");
    }

    #[test]
    fn extensions_classify() {
        assert_eq!(file_kind("photo.PNG"), FileKind::Image);
        assert_eq!(file_kind("clip.mkv"), FileKind::Video);
        assert_eq!(file_kind("main.rs"), FileKind::Code);
        assert_eq!(file_kind("notes.md"), FileKind::Text);
        assert_eq!(file_kind("README"), FileKind::Other);
        assert!(is_thumbnail_image("a.jpeg"));
        assert!(!is_thumbnail_image("a.mp4"));
        assert!(is_video("a.mp4"));
    }

    #[test]
    fn relative_ages_read_naturally() {
        let now = SystemTime::now();
        assert_eq!(relative_time(Some(now)), "now");
        assert_eq!(
            relative_time(Some(now - Duration::from_secs(120))),
            "2m ago"
        );
        assert_eq!(
            relative_time(Some(now - Duration::from_secs(7200))),
            "2h ago"
        );
        assert_eq!(relative_time(None), "");
    }
}
