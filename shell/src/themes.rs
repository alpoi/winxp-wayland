//! Themes, which Display Properties' Themes tab picks from (display_themes.rs): what each sets,
//! read from and written to XP's `.theme` files, and which one is set, kept in
//! `$XDG_STATE_HOME/winxp-wayland/theme`.
//!
//! A theme has the background, the screen saver and the pictures of XP's own icons. As seen in
//! XP, one without a screen saver leaves the one that's set, and none sets Effects or the saver's
//! wait. A file's sounds, pointers and colours but the desktop's are left alone, as there's
//! nothing yet to set them in. Its paths are this system's, or XP's, whose files are looked for by
//! their names, beside the theme and where XP's own are.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use gtk::prelude::*;
use gtk::{gio, glib};

use crate::background::{self, Background, Position};
use crate::own_icons::{self, Picked};
use crate::screen_saver::Saver;

/// What every theme file has (`[MasterThemeSelector]`), or it isn't one.
const MAGIC: &str = "DABJDKT";
pub const SUFFIX: &str = "theme";

/// XP's own icons in a file: their classes, and the key of each picture.
const ICONS: [(&str, &str, &str); 5] = [
    (
        "computer",
        "20D04FE0-3AEA-1069-A2D8-08002B30309D",
        "DefaultValue",
    ),
    (
        "folder-documents",
        "450D8FBA-AD25-11D0-98A8-0800361B1103",
        "DefaultValue",
    ),
    (
        "network-workgroup",
        "208D2C60-3AEA-1069-A2D7-08002B30309D",
        "DefaultValue",
    ),
    (
        "user-trash-full",
        "645FF040-5081-101B-9F08-00AA002F954E",
        "full",
    ),
    (
        "user-trash",
        "645FF040-5081-101B-9F08-00AA002F954E",
        "empty",
    ),
];

/// The savers' programs in XP.
const SAVERS: [(Saver, &str); 2] = [
    (Saver::Blank, "scrnsave.scr"),
    (Saver::WindowsXp, "logon.scr"),
];

/// The icons' pictures: what was picked for each, or its own.
pub type Pictures = Vec<(&'static str, Option<Picked>)>;

#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub background: Background,
    /// Without one, the one that's set stays.
    pub saver: Option<Saver>,
    pub pictures: Pictures,
}

impl Theme {
    /// Luna.theme's.
    pub fn windows_xp() -> Self {
        Self {
            background: Background::first(),
            saver: Some(Saver::WindowsXp),
            pictures: ICONS.map(|(name, ..)| (name, None)).to_vec(),
        }
    }

    /// The theme in a file, unless it isn't one's.
    pub fn read(path: &Path) -> Option<Self> {
        let bytes = std::fs::read(path)
            .inspect_err(|e| log!("cannot read {}: {e}", path.display()))
            .ok()?;
        let beside = path.parent().unwrap_or(Path::new("/"));
        Self::parse(&text(&bytes), |value| find(value, beside))
    }

    /// `find` gives the file a path in it is.
    fn parse(text: &str, find: impl Fn(&str) -> Option<PathBuf>) -> Option<Self> {
        let keys = keys(text);
        let value = |section: &str, key: &str| {
            let at = (section.to_lowercase(), key.to_lowercase());
            keys.get(&at).copied().filter(|value| !value.is_empty())
        };
        if value("MasterThemeSelector", "MTSM") != Some(MAGIC) {
            return None;
        }
        let desktop = |key: &str| value(r"Control Panel\Desktop", key);
        let mut background = Background {
            picture: desktop("Wallpaper").and_then(&find),
            position: if desktop("WallpaperStyle") == Some("2") {
                Position::Stretch
            } else if desktop("TileWallpaper") == Some("1") {
                Position::Tile
            } else {
                Position::Center
            },
            ..Background::default()
        };
        if let Some(color) = value(r"Control Panel\Colors", "Background").and_then(color) {
            background.color = color;
        }
        let saver = value("boot", "SCRNSAVE.EXE").and_then(|program| {
            let program = file_name(program).to_lowercase();
            (SAVERS.iter().find(|(_, own)| *own == program)).map(|(saver, _)| *saver)
        });
        let pictures = ICONS.map(|(name, class, key)| {
            let picked = value(&format!(r"CLSID\{{{class}}}\DefaultIcon"), key).and_then(|icon| {
                let (path, index) = icon.rsplit_once(',').unwrap_or((icon, "0"));
                let index = index.trim().parse().ok()?;
                let path = find(path)?;
                Some(Picked { path, index })
            });
            // Its own needn't be picked.
            let own = own_icons::own_source(name);
            (name, picked.filter(|p| *p != own))
        });
        Some(Self {
            background,
            saver,
            pictures: pictures.to_vec(),
        })
    }

    fn text(&self) -> String {
        let mut text = String::from("[Theme]\r\n");
        let mut section = |name: &str, keys: &[(&str, String)]| {
            text += &format!("\r\n[{name}]\r\n");
            for (key, value) in keys {
                text += &format!("{key}={value}\r\n");
            }
        };
        let icon = |name: &str| {
            let picked = self.pictures.iter().find(|(n, _)| *n == name);
            let Picked { path, index } = (picked.and_then(|(_, picked)| picked.clone()))
                .unwrap_or_else(|| own_icons::own_source(name));
            format!("{},{index}", path.display())
        };
        for group in ICONS.chunk_by(|a, b| a.1 == b.1) {
            let keys: Vec<(&str, String)> =
                (group.iter().map(|(name, _, key)| (*key, icon(name)))).collect();
            section(&format!(r"CLSID\{{{}}}\DefaultIcon", group[0].1), &keys);
        }
        let Background {
            picture,
            position,
            color: [r, g, b],
        } = &self.background;
        section(
            r"Control Panel\Colors",
            &[("Background", format!("{r} {g} {b}"))],
        );
        let picture = picture.as_deref().unwrap_or(Path::new(""));
        let on = |on: bool, value: &str| if on { value } else { "0" }.to_owned();
        section(
            r"Control Panel\Desktop",
            &[
                ("Wallpaper", picture.display().to_string()),
                ("TileWallpaper", on(*position == Position::Tile, "1")),
                ("WallpaperStyle", on(*position == Position::Stretch, "2")),
            ],
        );
        let saver = SAVERS.iter().find(|(saver, _)| Some(*saver) == self.saver);
        let saver = saver.map_or(String::new(), |(_, program)| {
            format!(r"%WinDir%system32\{program}")
        });
        section("boot", &[("SCRNSAVE.EXE", saver)]);
        section("MasterThemeSelector", &[("MTSM", MAGIC.to_owned())]);
        text
    }

    pub fn write(&self, path: &Path) -> Result<(), glib::Error> {
        if let Some(folder) = path.parent() {
            // If it can't be, neither can the file, which says why.
            let _ = std::fs::create_dir_all(folder);
        }
        glib::file_set_contents(path, self.text().as_bytes())
    }
}

/// What a theme's file calls it, or else its own name. XP's own two name theirs by themeui.dll's
/// texts.
pub fn name(path: &Path) -> String {
    let bytes = std::fs::read(path).unwrap_or_default();
    named(&text(&bytes)).unwrap_or_else(|| background::name(path))
}

fn named(text: &str) -> Option<String> {
    let at = ("theme".to_owned(), "displayname".to_owned());
    match *keys(text).get(&at)? {
        "@themeui.dll,-2017" => Some("Windows XP".to_owned()),
        "@themeui.dll,-2016" => Some("Windows Classic".to_owned()),
        name => Some(name.to_owned()).filter(|name| !name.is_empty() && !name.starts_with('@')),
    }
}

/// A file's text: XP writes them in its code page or in UTF-16.
fn text(bytes: &[u8]) -> String {
    match bytes.strip_prefix(&[0xff, 0xfe]) {
        Some(wide) => {
            let units: Vec<u16> = (wide.as_chunks::<2>().0.iter())
                .map(|unit| u16::from_le_bytes(*unit))
                .collect();
            String::from_utf16_lossy(&units)
        }
        None => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// Its values by their sections and keys, both in lower case.
fn keys(text: &str) -> HashMap<(String, String), &str> {
    let mut keys = HashMap::new();
    let mut section = String::new();
    for line in text.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name.to_lowercase();
        } else if let Some((key, value)) = line.split_once('=').filter(|_| !line.starts_with(';')) {
            let at = (section.clone(), key.trim().to_lowercase());
            keys.entry(at).or_insert(value.trim());
        }
    }
    keys
}

/// A colour's three numbers.
fn color(value: &str) -> Option<[u8; 3]> {
    let parts: Option<Vec<u8>> = value.split_whitespace().map(|n| n.parse().ok()).collect();
    parts?.try_into().ok()
}

/// The end of a path, XP's or this system's. `%WinDir%` has its \ in it.
fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/', '%']).next().unwrap_or(path)
}

/// The file a path in a theme that's in `beside` is, if there is one.
fn find(path: &str, beside: &Path) -> Option<PathBuf> {
    if path.starts_with('/') {
        return Some(PathBuf::from(path)).filter(|path| path.is_file());
    }
    let name = file_name(path);
    let same = |at: &PathBuf| {
        let at = at.file_name().unwrap_or_default().to_string_lossy();
        at.eq_ignore_ascii_case(name)
    };
    let files = std::fs::read_dir(beside).into_iter().flatten();
    (files.flatten().map(|file| file.path()).find(same))
        .or_else(|| own_icons::program(&name.to_lowercase()))
        .or_else(|| {
            // By its name alone, as Bliss may be the CD's .jpg.
            let name = background::name(Path::new(name)).to_lowercase();
            let mut pictures = background::pictures().into_iter();
            pictures.find(|at| background::name(at).to_lowercase() == name)
        })
}

/// My Current Theme's file, which has what was set as Display Properties last opened on a theme
/// that was modified.
pub fn current_file() -> PathBuf {
    crate::state_path("My Current Theme.theme")
}

/// My Documents' themes, by name.
pub fn saved() -> Vec<PathBuf> {
    let folder = crate::desktop::documents_dir().path();
    let files = folder.and_then(|folder| std::fs::read_dir(folder).ok());
    let mut files: Vec<PathBuf> = (files.into_iter().flatten().flatten())
        .map(|file| file.path())
        .filter(|path| is_theme(path) && path.is_file())
        .collect();
    files.sort_by_key(|path| background::name(path).to_lowercase());
    files
}

pub fn is_theme(path: &Path) -> bool {
    path.extension()
        .is_some_and(|suffix| suffix.eq_ignore_ascii_case(SUFFIX))
}

/// Delete a theme's file.
pub fn delete(path: &Path) -> Result<(), glib::Error> {
    gio::File::for_path(path).delete(gio::Cancellable::NONE)
}

/// Which theme is set.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Set {
    /// Its file, or none for Windows XP.
    pub file: Option<PathBuf>,
    /// What it's called since something was changed in it.
    pub modified: Option<String>,
}

fn path() -> PathBuf {
    crate::state_path("theme")
}

impl Set {
    pub fn kept() -> Self {
        Self::parse(&std::fs::read_to_string(path()).unwrap_or_default())
    }

    fn parse(text: &str) -> Self {
        let mut kept = Self::default();
        for (name, value) in text.lines().filter_map(|line| line.split_once('\t')) {
            match name {
                "file" if !value.is_empty() => kept.file = Some(value.into()),
                "modified" if !value.is_empty() => kept.modified = Some(value.to_owned()),
                _ => {}
            }
        }
        kept
    }

    fn text(&self) -> String {
        format!(
            "file\t{}\nmodified\t{}\n",
            self.file.as_deref().unwrap_or(Path::new("")).display(),
            self.modified.as_deref().unwrap_or("")
        )
    }

    pub fn keep(&self) {
        crate::save_state(&path(), &self.text());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn there(path: &str) -> Option<PathBuf> {
        Some(path.into())
    }

    #[test]
    fn a_file_has_what_was_written() {
        let theme = Theme {
            background: Background {
                picture: Some("/home/a b/c=d.png".into()),
                position: Position::Tile,
                color: [0xff, 0, 0x80],
            },
            saver: Some(Saver::Blank),
            pictures: ICONS
                .map(|(name, ..)| {
                    let picked = Picked {
                        path: "/icons/a,b.ico".into(),
                        index: 3,
                    };
                    (name, (name == "user-trash").then_some(picked))
                })
                .to_vec(),
        };
        assert_eq!(Theme::parse(&theme.text(), there), Some(theme.clone()));
        let none = Theme {
            background: Background::default(),
            saver: None,
            ..theme
        };
        assert_eq!(Theme::parse(&none.text(), there), Some(none));
    }

    #[test]
    fn reads_xps() {
        let text = "; Copyright\r\n[Theme]\r\nDisplayName=@themeui.dll,-2016\r\n\
            [Control Panel\\Colors]\r\nBackground=58 110 165\r\n\
            [Control Panel\\Desktop]\r\nWallpaper=\r\nTileWallpaper=0\r\nWallpaperStyle=2\r\n\
            [boot]\r\nSCRNSAVE.EXE=%WinDir%\\System32\\logon.scr\r\n\
            [MasterThemeSelector]\r\nMTSM=DABJDKT\r\n";
        let theme = Theme::parse(text, there).unwrap();
        assert_eq!(theme.background.picture, None);
        assert_eq!(named(text).as_deref(), Some("Windows Classic"));
        assert_eq!(named("[Theme]\nDisplayName=@a.dll,-1\n"), None);
        assert_eq!(theme.background.color, [58, 110, 165]);
        assert_eq!(theme.saver, Some(Saver::WindowsXp));
        let wide: Vec<u8> = ([0xff, 0xfe].into_iter())
            .chain(text.encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        assert_eq!(super::text(&wide), text);
        assert_eq!(Theme::parse("[Theme]\nMTSM=DABJDKT\n", there), None);
    }

    #[test]
    fn a_paths_name_is_its_end() {
        assert_eq!(file_name(r"%WinDir%explorer.exe"), "explorer.exe");
        assert_eq!(file_name(r"%WinDir%\web\wallpaper\Bliss.bmp"), "Bliss.bmp");
        assert_eq!(file_name("/a/b.png"), "b.png");
    }

    #[test]
    fn keeps_which_is_set() {
        let set = Set {
            file: Some("/home/a b/c.theme".into()),
            modified: Some("c (Modified)".to_owned()),
        };
        assert_eq!(Set::parse(&set.text()), set);
        assert_eq!(Set::parse(""), Set::default());
    }
}
