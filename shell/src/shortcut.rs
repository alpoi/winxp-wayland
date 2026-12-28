//! Shortcuts, XP's `.lnk` files, as what serves for them here:
//!
//! - a file's or a folder's is a symbolic link, which every program follows;
//! - a program's is its launcher (a desktop entry), so a shortcut to one is a copy of it;
//! - one to a place without a path, such as the Recycle Bin, is a desktop entry of type Link.
//!
//! As XP does, a shortcut to a shortcut leads where that one does, never to it.

use gtk::prelude::*;
use gtk::{gio, glib};

use crate::desktop::{self, documents_dir};
use crate::own_names::{self, MY_COMPUTER, MY_DOCUMENTS};

const GROUP: &str = "Desktop Entry";
const NONE: Option<&gio::Cancellable> = None;
const NOFOLLOW: gio::FileQueryInfoFlags = gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS;

/// A desktop entry, as a file of the desktop.
pub enum Entry {
    Program(gio_unix::DesktopAppInfo),
    Link {
        name: String,
        icon: gio::Icon,
        uri: String,
    },
}

impl Entry {
    /// The entry in a file, if it's one that shows as a shortcut.
    pub fn read(file: &gio::File, info: &gio::FileInfo) -> Option<Entry> {
        if info.file_type() == gio::FileType::Directory
            || info.name().extension().is_none_or(|e| e != "desktop")
        {
            return None;
        }
        let path = file.path()?;
        if let Some(app) = gio_unix::DesktopAppInfo::from_filename(&path) {
            return Some(Entry::Program(app));
        }
        let entry = glib::KeyFile::new();
        entry.load_from_file(&path, glib::KeyFileFlags::NONE).ok()?;
        if entry.string(GROUP, "Type").ok()? != "Link" {
            return None;
        }
        Some(Entry::Link {
            name: entry.locale_string(GROUP, "Name", None).ok()?.into(),
            icon: entry
                .string(GROUP, "Icon")
                .ok()
                .and_then(|icon| gio::Icon::for_string(&icon).ok())
                .unwrap_or_else(|| desktop::themed("application-x-generic")),
            uri: entry.string(GROUP, "URL").ok()?.into(),
        })
    }

    pub fn name(&self) -> String {
        match self {
            Entry::Program(app) => app.name().into(),
            Entry::Link { name, .. } => name.clone(),
        }
    }

    pub fn icon(&self) -> gio::Icon {
        match self {
            Entry::Program(app) => app
                .icon()
                .unwrap_or_else(|| desktop::themed("application-x-executable")),
            Entry::Link { icon, .. } => icon.clone(),
        }
    }
}

/// What a shortcut is made to.
#[derive(Clone)]
pub enum Source {
    File(gio::File),
    /// My Computer or the Recycle Bin: its name, its icon's, and where it leads.
    Place {
        name: String,
        icon: &'static str,
        uri: &'static str,
    },
}

/// How XP names a new shortcut.
#[derive(Clone, Copy, PartialEq)]
pub enum Naming {
    /// Create Shortcut and Paste Shortcut: "Shortcut to NAME", "Shortcut (2) to NAME" ...
    ShortcutTo,
    /// Dropped on a folder: "NAME", "NAME (2)" ...
    Plain,
}

/// Make a shortcut to `source` in the folder `dir`, and give its file's name. A shortcut to a
/// shortcut is named after it: "NAME (2)" beside it.
pub fn create(source: &Source, dir: &gio::File, naming: Naming) -> Result<String, glib::Error> {
    let file = match source {
        Source::Place { name, icon, uri } => {
            // A folder's shortcut is a link, for other programs to follow.
            if let Some(path) = gio::File::for_uri(uri).path() {
                let key = free_name(dir, name, "", naming, 1);
                dir.child(&key).make_symbolic_link(path, NONE)?;
                return Ok(key);
            }
            return link_entry(dir, name, icon, uri, naming);
        }
        Source::File(file) => file,
    };
    let info = file.query_info("standard::*", NOFOLLOW, NONE)?;
    let beside = file.parent().is_some_and(|parent| parent.equal(dir));
    let first = if beside { 2 } else { 1 };
    if let Some(entry) = Entry::read(file, &info) {
        // A launcher's name needn't be its file's.
        let name = entry.name().replace('/', "_");
        let key = free_name(dir, &name, ".desktop", Naming::Plain, first);
        let shown = key.trim_end_matches(".desktop");
        save_entry_as(file, &dir.child(&key), shown)?;
        return Ok(key);
    }
    let name = if file.equal(&documents_dir()) {
        own_names::name(MY_DOCUMENTS)
    } else {
        info.display_name().into()
    };
    let Some(path) = file.path() else {
        return link_entry(dir, &name, "application-x-generic", &file.uri(), naming);
    };
    let folder =
        file.query_file_type(gio::FileQueryInfoFlags::NONE, NONE) == gio::FileType::Directory;
    // Numbered before its extension, which programs know its type by.
    let (stem, ext) = match name.rfind('.') {
        Some(dot) if dot > 0 && !folder => name.split_at(dot),
        _ => (name.as_str(), ""),
    };
    let target = info.is_symlink().then(|| info.symlink_target()).flatten();
    let (path, key) = match target {
        Some(target) => (
            path.parent().map_or(target.clone(), |p| p.join(&target)),
            free_name(dir, stem, ext, Naming::Plain, first),
        ),
        None => (path, free_name(dir, stem, ext, naming, 1)),
    };
    dir.child(&key).make_symbolic_link(path, NONE)?;
    Ok(key)
}

/// The first of XP's names that's free in `dir`, from the `first` on.
fn free_name(dir: &gio::File, stem: &str, ext: &str, naming: Naming, first: u32) -> String {
    let name = |n: u32| match (naming, n) {
        (Naming::ShortcutTo, 1) => format!("Shortcut to {stem}{ext}"),
        (Naming::ShortcutTo, n) => format!("Shortcut ({n}) to {stem}{ext}"),
        (Naming::Plain, 1) => format!("{stem}{ext}"),
        (Naming::Plain, n) => format!("{stem} ({n}){ext}"),
    };
    (first..)
        .map(name)
        .find(|n| dir.child(n).query_file_type(NOFOLLOW, NONE) == gio::FileType::Unknown)
        .expect("a free name")
}

/// A desktop entry of type Link, to what has no path.
fn link_entry(
    dir: &gio::File,
    name: &str,
    icon: &str,
    uri: &str,
    naming: Naming,
) -> Result<String, glib::Error> {
    let key = free_name(dir, name, ".desktop", naming, 1);
    let entry = glib::KeyFile::new();
    entry.set_string(GROUP, "Type", "Link");
    entry.set_string(GROUP, "Name", key.trim_end_matches(".desktop"));
    entry.set_string(GROUP, "Icon", icon);
    entry.set_string(GROUP, "URL", uri);
    dir.child(&key).replace_contents(
        entry.to_data().as_bytes(),
        None,
        false,
        gio::FileCreateFlags::NONE,
        NONE,
    )?;
    Ok(key)
}

/// Write the desktop entry in `from` to `to` (which may be the same file), named `name` in every
/// language. It's written anew, so what a link points at, such as a program's own launcher, stays
/// as it is.
pub fn save_entry_as(from: &gio::File, to: &gio::File, name: &str) -> Result<(), glib::Error> {
    let mode = from
        .query_info("unix::mode", gio::FileQueryInfoFlags::NONE, NONE)?
        .attribute_uint32("unix::mode");
    let (text, _) = from.load_contents(NONE)?;
    let entry = glib::KeyFile::new();
    entry.load_from_bytes(
        &glib::Bytes::from(&text[..]),
        glib::KeyFileFlags::KEEP_COMMENTS | glib::KeyFileFlags::KEEP_TRANSLATIONS,
    )?;
    for key in entry.keys(GROUP)?.iter().filter(|k| k.starts_with("Name[")) {
        entry.remove_key(GROUP, key)?;
    }
    entry.set_string(GROUP, "Name", name);
    to.replace_contents(
        entry.to_data().as_bytes(),
        None,
        false,
        gio::FileCreateFlags::REPLACE_DESTINATION,
        NONE,
    )?;
    // As it was (a launcher may be marked executable), but the user's to write.
    to.set_attribute_uint32(
        "unix::mode",
        mode & 0o777 | 0o200,
        gio::FileQueryInfoFlags::NONE,
        NONE,
    )
}

/// Which of XP's own places a link leads to, if it's one of them, by its icon's key.
pub fn place(target: &gio::File) -> Option<&'static str> {
    if target.equal(&gio::File::for_path("/")) {
        Some(MY_COMPUTER)
    } else if target.equal(&documents_dir()) {
        Some(MY_DOCUMENTS)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("winxp-{name}-{}", std::process::id()));
            fs::create_dir_all(dir.join("folder")).unwrap();
            Scratch(dir)
        }
        fn make(&self, name: &str, dir: &str, naming: Naming) -> String {
            let source = Source::File(gio::File::for_path(self.0.join(name)));
            create(&source, &gio::File::for_path(self.0.join(dir)), naming).unwrap()
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// The names XP gave them.
    #[test]
    fn named_as_xps() {
        use Naming::{Plain, ShortcutTo};
        let s = Scratch::new("shortcut-names");
        fs::write(s.0.join("t.txt"), "hi").unwrap();
        assert_eq!(s.make("t.txt", "", ShortcutTo), "Shortcut to t.txt");
        assert_eq!(s.make("t.txt", "", ShortcutTo), "Shortcut (2) to t.txt");
        assert_eq!(s.make("folder", "", ShortcutTo), "Shortcut to folder");
        assert_eq!(s.make("t.txt", "folder", Plain), "t.txt");
        assert_eq!(s.make("t.txt", "folder", Plain), "t (2).txt");
        // To a shortcut: where that one leads.
        let again = s.make("Shortcut to folder", "", ShortcutTo);
        assert_eq!(again, "Shortcut to folder (2)");
        assert_eq!(fs::read_link(s.0.join(again)).unwrap(), s.0.join("folder"));
    }

    #[test]
    fn launchers_are_copied() {
        let s = Scratch::new("shortcut-launchers");
        let text = "[Desktop Entry]\nType=Application\nName=Notepad\nName[de]=Editor\nExec=true\n";
        fs::write(s.0.join("notepad.desktop"), text).unwrap();
        let key = s.make("notepad.desktop", "", Naming::ShortcutTo);
        assert_eq!(key, "Notepad (2).desktop");
        let copy = fs::read_to_string(s.0.join(key)).unwrap();
        assert!(copy.contains("Name=Notepad (2)") && !copy.contains("Name[de]"));
    }

    #[test]
    fn places_without_a_path_are_entries() {
        let s = Scratch::new("shortcut-places");
        let bin = Source::Place {
            name: "Recycle Bin".into(),
            icon: "user-trash",
            uri: "trash:///",
        };
        let dir = gio::File::for_path(&s.0);
        let key = create(&bin, &dir, Naming::ShortcutTo).unwrap();
        assert_eq!(key, "Shortcut to Recycle Bin.desktop");
        let file = dir.child(&key);
        let info = file.query_info("standard::*", NOFOLLOW, NONE).unwrap();
        match Entry::read(&file, &info) {
            Some(Entry::Link { name, uri, .. }) => {
                assert_eq!(
                    (name.as_str(), uri.as_str()),
                    ("Shortcut to Recycle Bin", "trash:///")
                );
            }
            _ => panic!("not a link"),
        }
    }
}
