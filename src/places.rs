//! The pinned places shown in the left panel. The list persists as one path per
//! line in `$XDG_CONFIG_HOME/ssfm/places`, so starring a folder survives restarts.

use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub name: String,
    pub path: PathBuf,
}

#[derive(Clone, Debug, Default)]
pub struct Places {
    pub items: Vec<Place>,
}

impl Places {
    /// Loads the pinned places, falling back to the usual XDG folders when
    /// nothing has been pinned yet.
    pub fn load() -> Places {
        let Some(file) = config_file() else {
            return Places { items: defaults() };
        };
        let mut places = Places::load_from(&file);
        if places.items.is_empty() && !file.exists() {
            places.items = defaults();
        }
        places
    }

    pub fn load_from(file: &Path) -> Places {
        let Ok(text) = std::fs::read_to_string(file) else {
            return Places::default();
        };
        let mut items = Vec::new();
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let path = PathBuf::from(line);
            // Compare places to the canonical current folder, so a symlinked
            // home or downloads folder still highlights.
            let path = std::fs::canonicalize(&path).unwrap_or(path);
            if items.iter().any(|p: &Place| p.path == path) {
                continue;
            }
            items.push(Place {
                name: name_of(&path),
                path,
            });
        }
        Places { items }
    }

    pub fn save(&self) {
        let Some(file) = config_file() else { return };
        let _ = self.save_to(&file);
    }

    pub fn save_to(&self, file: &Path) -> std::io::Result<()> {
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut text = String::new();
        for place in &self.items {
            text.push_str(&place.path.to_string_lossy());
            text.push('\n');
        }
        std::fs::write(file, text)
    }

    pub fn contains(&self, path: &Path) -> bool {
        self.items.iter().any(|p| p.path == path)
    }

    /// Pins `path` or unpins it when already pinned. Returns whether it is now
    /// pinned.
    pub fn toggle(&mut self, path: &Path) -> bool {
        if let Some(index) = self.items.iter().position(|p| p.path == path) {
            self.items.remove(index);
            false
        } else {
            self.items.push(Place {
                name: name_of(path),
                path: path.to_path_buf(),
            });
            true
        }
    }
}

fn name_of(path: &Path) -> String {
    if path == home() {
        return "Home".into();
    }
    if path == Path::new("/") {
        return "Root".into();
    }
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| path.display().to_string())
}

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

fn config_file() -> Option<PathBuf> {
    let base = match std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from) {
        Some(dir) if dir.is_absolute() => dir,
        _ => home().join(".config"),
    };
    Some(base.join("ssfm/places"))
}

/// Home first, then the standard user folders that exist, then the root.
fn defaults() -> Vec<Place> {
    let home = home();
    let mut items = vec![Place {
        name: "Home".into(),
        path: home.clone(),
    }];
    for (dir, label) in [
        ("Desktop", "Desktop"),
        ("Documents", "Documents"),
        ("Downloads", "Downloads"),
        ("Pictures", "Pictures"),
        ("Music", "Music"),
        ("Videos", "Videos"),
    ] {
        let path = home.join(dir);
        if path.is_dir() {
            items.push(Place {
                name: label.into(),
                path,
            });
        }
    }
    items.push(Place {
        name: "Root".into(),
        path: PathBuf::from("/"),
    });
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggling_pins_and_unpins() {
        let mut places = Places::default();
        let path = PathBuf::from("/tmp/somewhere");
        assert!(places.toggle(&path));
        assert!(places.contains(&path));
        assert!(!places.toggle(&path));
        assert!(!places.contains(&path));
    }

    #[test]
    fn round_trips_through_the_bookmarks_file() {
        let dir = std::env::temp_dir().join(format!("ssfm-places-{}", std::process::id()));
        let file = dir.join("places");
        let places = Places {
            items: vec![
                Place {
                    name: "Home".into(),
                    path: PathBuf::from("/home/x"),
                },
                Place {
                    name: "Code".into(),
                    path: PathBuf::from("/home/x/code"),
                },
            ],
        };
        places.save_to(&file).unwrap();
        let loaded = Places::load_from(&file);
        let paths: Vec<_> = loaded.items.iter().map(|p| p.path.clone()).collect();
        assert_eq!(
            paths,
            vec![PathBuf::from("/home/x"), PathBuf::from("/home/x/code")]
        );
        // Names are derived from the paths, so a renamed folder shows its new name.
        assert_eq!(loaded.items[0].name, "x");
        assert_eq!(loaded.items[1].name, "code");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn duplicate_lines_load_once() {
        let dir = std::env::temp_dir().join(format!("ssfm-places-dup-{}", std::process::id()));
        let file = dir.join("places");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&file, "/a\n/a\n/b\n").unwrap();
        let loaded = Places::load_from(&file);
        assert_eq!(loaded.items.len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
