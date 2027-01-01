//! The pictures of XP's own icons, which Desktop Items' Change Icon (change_icon.rs) replaces:
//! My Computer's, My Documents', My Network Places' and the Recycle Bin's two, by their names in
//! the icon theme. They show wherever the icons do: on the desktop, on shortcuts to them, in the
//! Start menu and in Browse For Folder.
//!
//! `$XDG_STATE_HOME/winxp-wayland/own-icons/picked` has a line per icon picked: its name, which
//! of the file's icons, and the file, with tabs between. The pictures are kept beside it, as the
//! file may go, in a folder the icon theme looks in, under names of their own.

use std::path::{Path, PathBuf};

use gtk::gdk_pixbuf::Pixbuf;
use gtk::prelude::*;
use gtk::{gdk, gio, glib};

use crate::desktop::{pixbuf, themed};
use crate::icon_file;

/// The icons, and the names their pictures picked are kept under.
const OWN: [(&str, &str); 5] = [
    ("computer", "winxp-own-computer"),
    ("folder-documents", "winxp-own-documents"),
    ("network-workgroup", "winxp-own-network"),
    ("user-trash-full", "winxp-own-bin-full"),
    ("user-trash", "winxp-own-bin"),
];

/// The sizes they're shown at.
const SIZES: [i32; 4] = [16, 24, 32, 48];

/// One of a file's icons.
#[derive(Clone, Debug, PartialEq)]
pub struct Picked {
    pub path: PathBuf,
    pub index: usize,
}

fn state(name: &str) -> PathBuf {
    crate::state_path("own-icons").join(name)
}

/// Where a picture is kept: in the theme every other falls back to.
fn picture(kept: &str, size: i32) -> PathBuf {
    state(&format!("hicolor/{size}x{size}/apps/{kept}.png"))
}

/// Have the icon theme look among the pictures kept, again if they changed.
pub fn look_here() {
    let Some(display) = gdk::Display::default() else {
        return;
    };
    let theme = gtk::IconTheme::for_display(&display);
    let mut paths = theme.search_path();
    let own = state("");
    if !paths.contains(&own) {
        paths.push(own);
    }
    let paths: Vec<&Path> = paths.iter().map(PathBuf::as_path).collect();
    theme.set_search_path(&paths);
}

fn parse(text: &str) -> Vec<(String, Picked)> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.splitn(3, '\t');
            let name = fields.next()?.to_owned();
            let index = fields.next()?.parse().ok()?;
            let path = fields.next()?.into();
            Some((name, Picked { path, index }))
        })
        .collect()
}

fn all() -> Vec<(String, Picked)> {
    parse(&std::fs::read_to_string(state("picked")).unwrap_or_default())
}

/// What was picked for the icon, if anything was.
fn picked(name: &str) -> Option<Picked> {
    all().into_iter().find(|(n, _)| n == name).map(|(_, p)| p)
}

/// The name the icon theme has the icon under: what was picked, or its own.
pub fn name(name: &'static str) -> &'static str {
    match OWN.iter().find(|(own, _)| *own == name) {
        Some((_, kept)) if picked(name).is_some() => kept,
        _ => name,
    }
}

pub fn icon(name: &'static str) -> gio::Icon {
    themed(self::name(name))
}

/// The file of XP's that `name` is one of the icons of, if it's extracted.
pub fn program(name: &str) -> Option<PathBuf> {
    std::iter::once(glib::user_data_dir())
        .chain(glib::system_data_dirs())
        .map(|dir| dir.join("winxp/icons").join(name))
        .find(|path| path.is_file())
}

/// Where the icon is from, for Change Icon to begin at: what was picked, or else XP's own, or
/// without its files, the icon theme's.
pub fn source(name: &str) -> Picked {
    picked(name).unwrap_or_else(|| own_source(name))
}

/// `source` of its own picture.
pub fn own_source(name: &str) -> Picked {
    let (file, index) = match name {
        "computer" => ("explorer.exe", 0),
        "folder-documents" => ("mydocs.dll", 0),
        "network-workgroup" => ("shell32.dll", 17),
        "user-trash-full" => ("shell32.dll", 32),
        _ => ("shell32.dll", 31),
    };
    match program(file) {
        Some(path) => Picked { path, index },
        None => Picked {
            path: theme_file(name).unwrap_or_default(),
            index: 0,
        },
    }
}

/// What was picked for each icon, or none.
pub fn pictures() -> crate::themes::Pictures {
    OWN.map(|(name, _)| (name, picked(name))).to_vec()
}

fn theme_file(name: &str) -> Option<PathBuf> {
    file_of(&themed(name))
}

/// The file the icon theme has an icon in.
pub fn file_of(icon: &gio::Icon) -> Option<PathBuf> {
    let theme = gtk::IconTheme::for_display(&gdk::Display::default()?);
    let flags = gtk::IconLookupFlags::empty();
    let found = theme.lookup_by_gicon(icon, 32, 1, gtk::TextDirection::None, flags);
    found.file()?.path()
}

/// Give icons the pictures picked, or with none, their own back.
pub fn pick(changes: &[(&str, Option<Picked>)]) {
    let mut all = all();
    for (name, picked) in changes {
        let Some((_, kept)) = OWN.iter().find(|(own, _)| own == name) else {
            continue;
        };
        if let Err(e) = keep(kept, picked.as_ref()) {
            log!("cannot keep {name}'s icon: {e}");
            continue;
        }
        all.retain(|(n, _)| n != name);
        all.extend(picked.clone().map(|p| ((*name).to_owned(), p)));
    }
    let text: String = all
        .iter()
        .map(|(name, p)| format!("{name}\t{}\t{}\n", p.index, p.path.display()))
        .collect();
    crate::save_state(&state("picked"), &text);
    look_here();
}

/// Keep the picture picked for a shortcut where every program finds it, in the user's own icons,
/// as its desktop entry goes by its name, which this gives.
pub fn keep_picked(picked: &Picked) -> Result<String, String> {
    let from = format!("{}\n{}", picked.index, picked.path.display());
    let sum = glib::compute_checksum_for_string(glib::ChecksumType::Sha1, &from);
    let name = format!("winxp-picked-{}", sum.ok_or("no checksum")?);
    let icons = icon_file::read(&picked.path);
    for size in SIZES {
        let folder = glib::user_data_dir().join(format!("icons/hicolor/{size}x{size}/apps"));
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        if let Some(pixbuf) = shown(icons.get(picked.index), size) {
            let file = folder.join(format!("{name}.png"));
            pixbuf.savev(file, "png", &[]).map_err(|e| e.to_string())?;
        }
    }
    look_here();
    Ok(name)
}

/// Keep a picture's sizes, or with none, throw them away.
fn keep(kept: &str, picked: Option<&Picked>) -> Result<(), String> {
    let icons = picked.map(|picked| icon_file::read(&picked.path));
    for size in SIZES {
        let file = picture(kept, size);
        let Some((icons, picked)) = icons.as_ref().zip(picked) else {
            // There are none if it had none.
            let _ = std::fs::remove_file(file);
            continue;
        };
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        }
        if let Some(pixbuf) = shown(icons.get(picked.index), size) {
            pixbuf.savev(file, "png", &[]).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// A file's icon at `size`, or where it has none, a program's without one, as XP shows.
fn shown(icon: Option<&icon_file::Icon>, size: i32) -> Option<Pixbuf> {
    icon.and_then(|icon| icon.at(size))
        .or_else(|| from_theme("application-x-executable", size))
}

fn from_theme(name: &str, size: i32) -> Option<Pixbuf> {
    let theme = gtk::IconTheme::for_display(&gdk::Display::default()?);
    pixbuf(&theme, &themed(name), size)
}

/// How a picture picked looks.
pub fn look(picked: &Picked, size: i32) -> Option<Pixbuf> {
    shown(icon_file::read(&picked.path).get(picked.index), size)
}

/// How an icon will look with a picture picked, or with none, its own.
pub fn preview(name: &str, picked: Option<&Picked>, size: i32) -> Option<Pixbuf> {
    match picked {
        Some(picked) => look(picked, size),
        None => from_theme(name, size),
    }
}

/// Whether two paths are one file's, whatever leads to it.
pub fn same_file(a: &Path, b: &Path) -> bool {
    a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_has_its_path_last() {
        let picked = parse("computer\t21\t/a\tb/shell32.dll\nbroken\nuser-trash\tx\t/c\n");
        let expected = Picked {
            path: "/a\tb/shell32.dll".into(),
            index: 21,
        };
        assert_eq!(picked, [("computer".to_owned(), expected)]);
    }
}
