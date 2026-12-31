//! The programs pinned to the Start menu, from a shortcut's menu on the desktop. As XP's, a pin is
//! a copy of the shortcut, so it stays as it was when that is renamed or deleted, and it's known
//! by the shortcut's place: another shortcut to the same program can be pinned too.
//!
//! They're desktop entries in `$XDG_STATE_HOME/winxp-wayland/pinned/`, numbered in the order they
//! were pinned, each with the path of its shortcut in a key of its own.

use std::path::{Path, PathBuf};

use gtk::glib;

const GROUP: &str = "Desktop Entry";
const SHORTCUT: &str = "X-WinXP-Shortcut";

fn dir() -> PathBuf {
    crate::state_path("pinned")
}

/// The pins in `dir`, in order: their numbers and files.
fn pins(dir: &Path) -> Vec<(u32, PathBuf)> {
    let mut pins: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            let number = path.file_name()?.to_str()?.strip_suffix(".desktop")?;
            Some((number.parse().ok()?, path))
        })
        .collect();
    pins.sort();
    pins
}

/// The pin of `shortcut` in `dir`.
fn pin_of(dir: &Path, shortcut: &Path) -> Option<PathBuf> {
    pins(dir).into_iter().map(|(_, pin)| pin).find(|pin| {
        let entry = glib::KeyFile::new();
        entry.load_from_file(pin, glib::KeyFileFlags::NONE).is_ok()
            && (entry.string(GROUP, SHORTCUT)).is_ok_and(|path| Path::new(&path) == shortcut)
    })
}

fn pin(dir: &Path, shortcut: &Path) -> Result<(), String> {
    let entry = glib::KeyFile::new();
    let keep = glib::KeyFileFlags::KEEP_COMMENTS | glib::KeyFileFlags::KEEP_TRANSLATIONS;
    entry
        .load_from_file(shortcut, keep)
        .map_err(|e| e.to_string())?;
    let path = shortcut.to_str().ok_or("its path isn't UTF-8")?;
    entry.set_string(GROUP, SHORTCUT, path);
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let number = pins(dir).last().map_or(1, |(last, _)| last + 1);
    entry
        .save_to_file(dir.join(format!("{number}.desktop")))
        .map_err(|e| e.to_string())
}

/// The programs pinned, in order.
pub fn programs() -> Vec<gio_unix::DesktopAppInfo> {
    pins(&dir())
        .iter()
        .filter_map(|(_, pin)| gio_unix::DesktopAppInfo::from_filename(pin))
        .collect()
}

pub fn is_pinned(shortcut: &Path) -> bool {
    pin_of(&dir(), shortcut).is_some()
}

/// Pin `shortcut`, or unpin it.
pub fn toggle(shortcut: &Path) {
    let dir = dir();
    let done = match pin_of(&dir, shortcut) {
        Some(pin) => std::fs::remove_file(pin).map_err(|e| e.to_string()),
        None => pin(&dir, shortcut),
    };
    if let Err(e) = done {
        log!("cannot pin or unpin {}: {e}", shortcut.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// As XP did with Notepad's: renamed, it could be pinned again; put back, it was pinned.
    #[test]
    fn known_by_place() {
        let dir = std::env::temp_dir().join(format!("winxp-pins-{}", std::process::id()));
        let pinned = dir.join("pinned");
        fs::create_dir_all(&dir).unwrap();
        let (a, b) = (dir.join("a.desktop"), dir.join("b.desktop"));
        fs::write(&a, "[Desktop Entry]\nName=A\nName[de]=Ä\n").unwrap();
        pin(&pinned, &a).unwrap();
        fs::rename(&a, &b).unwrap();
        assert!(pin_of(&pinned, &b).is_none());
        pin(&pinned, &b).unwrap();
        let first = pin_of(&pinned, &a).unwrap();
        assert_eq!(first, pinned.join("1.desktop"));
        assert!(fs::read_to_string(&first).unwrap().contains("Name[de]=Ä"));
        assert_eq!(pins(&pinned).len(), 2);
        fs::remove_file(first).unwrap();
        pin(&pinned, &b).unwrap();
        // The newest is last, by number and not by name.
        assert_eq!(pins(&pinned).last().unwrap().0, 3);
        fs::remove_dir_all(dir).unwrap();
    }
}
