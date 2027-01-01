//! What a shortcut's Properties shows of it and changes (shortcut_properties.rs), read from and
//! written to its file (shortcut.rs):
//!
//! - a program's launcher has it all: its command line, Path, Comment and Icon;
//! - a link has no room for a comment, an icon of its own or how it opens (shortcut_start.rs), so
//!   given one it becomes a desktop entry of type Link, and a link again once it has none;
//! - given another kind of target, it becomes that kind's file.
//!
//! An icon picked is kept as a picture (own_icons.rs), with the file it's from in the entry's
//! `X-WinXP-Icon-File` and `X-WinXP-Icon-Index`, for Change Icon to begin at.

use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use gtk::prelude::*;
use gtk::{gio, glib};

use crate::hot_key::HotKey;
use crate::own_icons::{self, Picked};
use crate::own_names::{self, MY_COMPUTER, MY_DOCUMENTS, MY_NETWORK_PLACES};
use crate::shortcut::{self, ENTRY, GROUP, NOFOLLOW, NONE, Source};
use crate::shortcut_start::{HOT_KEY, RUN, RUN_AS, Run, Start};
use crate::{desktop, file_types, recycle_bin, usage};

const ICON_FILE: &str = "X-WinXP-Icon-File";
const ICON_INDEX: &str = "X-WinXP-Icon-Index";

/// What a shortcut leads to.
#[derive(Clone, Debug, PartialEq)]
enum Lead {
    /// A program's command line, with its field codes.
    Program(String),
    Path(PathBuf),
    Uri(String),
}

/// A shortcut, as its Properties shows it.
pub struct Shown {
    /// Target type, Target location and Target.
    pub kind: String,
    pub location: String,
    pub target: String,
    /// Whether it leads to one of XP's own places, whose target can't be changed.
    pub fixed: bool,
    /// Whether it leads to one of them at all, My Documents too, which XP has on its desktop.
    pub own: bool,
    /// Whether it's an Internet shortcut.
    pub web: bool,
    pub program: bool,
    /// What General calls what it leads to, or none for the shortcut's own name.
    pub description: Option<String>,
    pub start_in: String,
    pub comment: String,
    pub start: Start,
    /// Where its icon is from.
    pub icon: Picked,
    /// The file it leads to, if it's there.
    pub found: Option<PathBuf>,
}

/// What to change of a shortcut.
#[derive(Default)]
pub struct Change {
    pub target: Option<String>,
    pub start_in: Option<String>,
    pub comment: Option<String>,
    /// The hot key, or none.
    pub hot_key: Option<Option<HotKey>>,
    pub run: Option<Run>,
    pub run_as: Option<bool>,
    pub icon: Option<Picked>,
}

impl Change {
    pub fn is_empty(&self) -> bool {
        self.target.is_none()
            && self.start_in.is_none()
            && self.comment.is_none()
            && self.hot_key.is_none()
            && self.run.is_none()
            && self.run_as.is_none()
            && self.icon.is_none()
    }
}

/// Why a shortcut can't be changed.
#[derive(Debug)]
pub enum Refused {
    /// There's no such target: what there isn't.
    Target(String),
    /// There's no such folder to start in.
    StartIn(String),
    File(glib::Error),
}

impl From<glib::Error> for Refused {
    fn from(e: glib::Error) -> Self {
        Refused::File(e)
    }
}

fn has_key(entry: &glib::KeyFile, key: &str) -> bool {
    entry.has_key(GROUP, key).unwrap_or(false)
}

fn string(entry: &glib::KeyFile, key: &str) -> String {
    (entry.locale_string(GROUP, key, None)).map_or_else(|_| String::new(), Into::into)
}

/// Set a key in every language, or with nothing, take it away.
fn set(entry: &glib::KeyFile, key: &str, value: &str) {
    let translated = format!("{key}[");
    for old in entry.keys(GROUP).iter().flat_map(|keys| keys.iter()) {
        if old == key || old.starts_with(&translated) {
            let _ = entry.remove_key(GROUP, old);
        }
    }
    if !value.is_empty() {
        entry.set_string(GROUP, key, value);
    }
}

/// Where a shortcut leads, and its desktop entry if it's one.
fn lead(file: &gio::File) -> Option<(Lead, Option<glib::KeyFile>)> {
    let path = file.path()?;
    if path.extension().is_some_and(|e| e == "desktop") {
        let entry = glib::KeyFile::new();
        let flags = glib::KeyFileFlags::KEEP_COMMENTS | glib::KeyFileFlags::KEEP_TRANSLATIONS;
        entry.load_from_file(&path, flags).ok()?;
        let lead = if string(&entry, "Type") == "Link" {
            let uri = string(&entry, "URL");
            match gio::File::for_uri(&uri).path() {
                Some(path) if uri.starts_with("file:") => Lead::Path(path),
                _ => Lead::Uri(uri),
            }
        } else {
            Lead::Program(string(&entry, "Exec"))
        };
        return Some((lead, Some(entry)));
    }
    let target = std::fs::read_link(&path).ok()?;
    Some((Lead::Path(path.parent()?.join(target)), None))
}

/// A command line without its field codes, and those that stand for files.
fn without_codes(exec: &str) -> (String, String) {
    let (mut command, mut files) = (String::new(), String::new());
    let mut chars = exec.chars();
    while let Some(c) = chars.next() {
        match c {
            '%' => match chars.next() {
                Some('%') => command.push('%'),
                Some(code @ ('f' | 'F' | 'u' | 'U')) => files = format!(" %{code}"),
                _ => {}
            },
            c => command.push(c),
        }
    }
    (command.trim_end().to_owned(), files)
}

fn program(command: &str) -> Option<PathBuf> {
    glib::shell_parse_argv(command)
        .ok()?
        .into_iter()
        .next()
        .map(PathBuf::from)
}

fn name_of(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

fn location_of(path: &Path) -> String {
    path.parent().map(name_of).unwrap_or_default()
}

pub fn read(file: &gio::File) -> Option<Shown> {
    let (lead, entry) = lead(file)?;
    Some(shown(file, lead, entry.as_ref()))
}

/// Where a shortcut's icon would be from if it led to the target typed, there or not.
pub fn icon_led_to(file: &gio::File, target: &str) -> Option<Picked> {
    let (was, old) = lead(file)?;
    Some(match shortcut::locate(target) {
        Ok((source, _)) => {
            let (lead, entry) = led_to(source, &was, old);
            shown(file, lead, Some(&entry)).icon
        }
        // shell32's first, an unknown file's.
        Err(_) => old
            .as_ref()
            .and_then(picked)
            .or_else(|| own_icons::program("shell32.dll").map(|path| Picked { path, index: 0 }))?,
    })
}

fn shown(file: &gio::File, lead: Lead, entry: Option<&glib::KeyFile>) -> Shown {
    let said = |key| entry.map_or_else(String::new, |entry| string(entry, key));
    let picked = entry.and_then(picked);
    let start = entry.map(Start::of_entry).unwrap_or_default();
    let own = |kind: String, icon: &str| Shown {
        target: kind.clone(),
        description: None,
        kind,
        location: "Desktop".to_owned(),
        fixed: true,
        own: true,
        web: false,
        program: false,
        start_in: String::new(),
        comment: said("Comment"),
        start,
        icon: picked.clone().unwrap_or_else(|| own_icons::source(icon)),
        found: None,
    };
    match lead {
        Lead::Program(exec) => {
            let (command, _) = without_codes(&exec);
            let found = program(&command).and_then(glib::find_program_in_path);
            let app = (file.path()).and_then(gio_unix::DesktopAppInfo::from_filename);
            let installed = app.and_then(|app| usage::installed(&app));
            let icon = match said("Icon") {
                icon if icon.is_empty() => "application-x-executable".to_owned(),
                icon => icon,
            };
            Shown {
                kind: "Application".to_owned(),
                location: found.as_deref().map(location_of).unwrap_or_default(),
                target: command,
                fixed: false,
                own: false,
                web: false,
                program: true,
                description: Some(installed.map_or_else(|| said("Name"), |app| app.name().into())),
                start_in: said("Path"),
                comment: said("Comment"),
                start,
                icon: picked.unwrap_or_else(|| theme_icon(gio::Icon::for_string(&icon).ok())),
                found,
            }
        }
        Lead::Path(path) => {
            let to = gio::File::for_path(&path);
            let place = shortcut::place(&to);
            if place == Some(MY_COMPUTER) {
                return own(own_names::name(MY_COMPUTER), "computer");
            }
            // My Documents' is a folder's, but for its name and icon.
            let documents = place.is_some();
            let folder = path.is_dir();
            // XP's folders have shell32's icon.
            let shell = (own_icons::program("shell32.dll")).filter(|_| folder);
            let icon = picked.unwrap_or_else(|| match shell {
                _ if documents => own_icons::source("folder-documents"),
                Some(path) => Picked { path, index: 3 },
                None => theme_icon(Some(shortcut::icon_of(&path))),
            });
            Shown {
                kind: if folder {
                    "File Folder".to_owned()
                } else {
                    file_types::type_name(&to)
                },
                location: location_of(&path),
                target: shortcut::quoted(&path),
                fixed: false,
                own: documents,
                web: false,
                program: false,
                description: Some(match place {
                    Some(place) => own_names::name(place),
                    None => name_of(&path),
                }),
                start_in: String::new(),
                comment: said("Comment"),
                start,
                icon,
                found: path.exists().then_some(path),
            }
        }
        Lead::Uri(uri) if uri == recycle_bin::URI => {
            own("Recycle Bin".to_owned(), recycle_bin::icon())
        }
        Lead::Uri(uri) if uri == desktop::NETWORK => {
            own(own_names::name(MY_NETWORK_PLACES), "network-workgroup")
        }
        Lead::Uri(uri) => Shown {
            kind: "Internet Shortcut".to_owned(),
            location: String::new(),
            description: None,
            target: uri,
            fixed: false,
            own: false,
            web: true,
            program: false,
            start_in: String::new(),
            comment: said("Comment"),
            start,
            icon: picked.unwrap_or_else(|| match own_icons::program("url.dll") {
                Some(path) => Picked { path, index: 0 },
                None => theme_icon(gio::Icon::for_string("text-html").ok()),
            }),
            found: None,
        },
    }
}

/// The icon picked for an entry, if one was.
fn picked(entry: &glib::KeyFile) -> Option<Picked> {
    Some(Picked {
        path: entry.string(GROUP, ICON_FILE).ok()?.as_str().into(),
        index: entry.integer(GROUP, ICON_INDEX).ok()?.try_into().ok()?,
    })
}

fn theme_icon(icon: Option<gio::Icon>) -> Picked {
    Picked {
        path: icon
            .and_then(|i| own_icons::file_of(&i))
            .unwrap_or_default(),
        index: 0,
    }
}

/// An entry with nothing but what stays with a shortcut whose target changes.
fn fresh(old: Option<&glib::KeyFile>, kind: &str) -> glib::KeyFile {
    let entry = glib::KeyFile::new();
    entry.set_string(GROUP, "Type", kind);
    if let Some(old) = old {
        for key in ["Comment", HOT_KEY, RUN, RUN_AS] {
            set(&entry, key, &string(old, key));
        }
        if has_key(old, ICON_FILE) {
            for key in ["Icon", ICON_FILE, ICON_INDEX] {
                set(&entry, key, &string(old, key));
            }
        }
    }
    entry
}

/// The entry of a shortcut led to `source`, and where that is.
fn led_to(source: Source, was: &Lead, old: Option<glib::KeyFile>) -> (Lead, glib::KeyFile) {
    // A launcher's shortcut is one to its program.
    let source = match source {
        Source::File(file) => match shortcut::program_of(&file) {
            Some(program) => program,
            None => Source::File(file),
        },
        source => source,
    };
    match source {
        Source::Program { command, icon } => {
            // With other arguments alone, it's still the program's launcher.
            let (entry, files) = match (was, old) {
                (Lead::Program(exec), Some(old)) if program(exec) == program(&command) => {
                    (old, without_codes(exec).1)
                }
                (_, old) => (fresh(old.as_ref(), "Application"), String::new()),
            };
            let exec = format!("{command}{files}");
            entry.set_string(GROUP, "Exec", &exec);
            set(&entry, "TryExec", "");
            if !has_key(&entry, "Icon") {
                entry.set_string(GROUP, "Icon", &icon);
            }
            (Lead::Program(exec), entry)
        }
        Source::File(file) => {
            let entry = fresh(old.as_ref(), "Link");
            entry.set_string(GROUP, "URL", &file.uri());
            let lead = file.path().map(Lead::Path);
            (lead.unwrap_or_else(|| Lead::Uri(file.uri().into())), entry)
        }
        Source::Address(uri) => linked_to(&uri, "text-html", old.as_ref()),
        Source::Place { icon, uri, .. } => linked_to(uri, icon, old.as_ref()),
    }
}

fn linked_to(uri: &str, icon: &str, old: Option<&glib::KeyFile>) -> (Lead, glib::KeyFile) {
    let entry = fresh(old, "Link");
    entry.set_string(GROUP, "URL", uri);
    if !has_key(&entry, "Icon") {
        entry.set_string(GROUP, "Icon", icon);
    }
    (Lead::Uri(uri.to_owned()), entry)
}

/// Change a shortcut, and give its file, which may be another. Nothing is changed if something
/// can't be.
pub fn save(file: &gio::File, change: &Change) -> Result<gio::File, Refused> {
    let gone = || glib::Error::new(gio::IOErrorEnum::NotFound, "No such shortcut");
    let (was, old) = lead(file).ok_or_else(gone)?;
    // Emptied, the target stays.
    let target = change.target.as_deref().filter(|t| !t.trim().is_empty());
    let source = match target {
        Some(target) => Some(shortcut::locate(target).map_err(Refused::Target)?.0),
        None => None,
    };
    let start_in = match &change.start_in {
        Some(text) => {
            let dir = shortcut::from_home(text.trim().trim_matches('"'));
            if !text.trim().is_empty() && !(dir.is_absolute() && dir.is_dir()) {
                return Err(Refused::StartIn(text.clone()));
            }
            Some(dir.to_string_lossy().into_owned())
        }
        None => None,
    };
    let info = file.query_info("standard::*,access::can-write", NOFOLLOW, NONE)?;
    if info.file_type() == gio::FileType::Regular && !info.boolean("access::can-write") {
        let e = glib::Error::new(gio::IOErrorEnum::PermissionDenied, "It's read-only");
        return Err(e.into());
    }
    let name = match &old {
        Some(entry) => string(entry, "Name"),
        None => info.display_name().into(),
    };

    let (lead, entry) = match (source, old) {
        (Some(source), old) => led_to(source, &was, old),
        (None, Some(old)) => (was, old),
        (None, None) => {
            let entry = fresh(None, "Link");
            if let Lead::Path(path) = &was {
                entry.set_string(GROUP, "URL", &gio::File::for_path(path).uri());
            }
            (was, entry)
        }
    };
    if let (Lead::Program(_), Some(dir)) = (&lead, &start_in) {
        set(&entry, "Path", dir);
    }
    if let Lead::Program(_) = lead {
        // Started over D-Bus, a program gets neither arguments nor a folder.
        set(&entry, "DBusActivatable", "");
    }
    if let Some(comment) = &change.comment {
        set(&entry, "Comment", comment);
    }
    if let Some(hot_key) = change.hot_key {
        let code = hot_key.and_then(HotKey::code);
        set(&entry, HOT_KEY, &code.unwrap_or_default());
    }
    if let Some(run) = change.run {
        let word = if run == Run::Normal { "" } else { run.word() };
        set(&entry, RUN, word);
    }
    if let Some(run_as) = change.run_as {
        set(&entry, RUN_AS, if run_as { "true" } else { "" });
    }
    if let Some(picked) = &change.icon {
        let kept = own_icons::keep_picked(picked)
            .map_err(|e| glib::Error::new(gio::IOErrorEnum::Failed, &e))?;
        set(&entry, "Icon", &kept);
        set(&entry, ICON_FILE, &picked.path.to_string_lossy());
        entry.set_integer(GROUP, ICON_INDEX, i32::try_from(picked.index).unwrap_or(0));
    }
    set(&entry, "Name", &name);

    let dir = file.parent().ok_or_else(gone)?;
    let plain = !["Comment", ICON_FILE, HOT_KEY, RUN, RUN_AS]
        .iter()
        .any(|key| has_key(&entry, key));
    match lead {
        Lead::Path(to) if plain => {
            let link = match info.is_symlink() && !is_entry(file) {
                true => file.clone(),
                false => dir.child(name.replace('/', "_")),
            };
            replace(file, &link, |new| {
                // Beside it first: a link can't be written over.
                let new = new.path().ok_or_else(gone)?;
                let beside = new.with_file_name(format!(".{}.new", name_of(&new)));
                symlink(&to, &beside)
                    .and_then(|()| std::fs::rename(&beside, &new))
                    .map_err(|e| glib::Error::new(gio::IOErrorEnum::Failed, &e.to_string()))
            })?;
            Ok(link)
        }
        _ => {
            let kept = match is_entry(file) {
                true => file.clone(),
                false => dir.child(format!("{}{ENTRY}", name.replace('/', "_"))),
            };
            let mode = (is_entry(file))
                .then(|| file.query_info("unix::mode", gio::FileQueryInfoFlags::NONE, NONE))
                .transpose()?
                .map(|info| info.attribute_uint32("unix::mode"));
            replace(file, &kept, |new| shortcut::write_entry(&entry, new, mode))?;
            Ok(kept)
        }
    }
}

fn is_entry(file: &gio::File) -> bool {
    (file.basename()).is_some_and(|name| name.extension().is_some_and(|e| e == "desktop"))
}

/// Write `new` in place of `old`, which may be the same file, but not over another.
fn replace(
    old: &gio::File,
    new: &gio::File,
    write: impl FnOnce(&gio::File) -> Result<(), glib::Error>,
) -> Result<(), glib::Error> {
    let moves = !new.equal(old);
    if moves && shortcut::is_there(new) {
        return Err(glib::Error::new(gio::IOErrorEnum::Exists, "File exists"));
    }
    write(new)?;
    if moves {
        old.delete(NONE)?;
    }
    Ok(())
}

/// Which of XP's own places a file leads to, by its icon's name, if it's one with a path.
pub fn place_icon(place: &str) -> Option<&'static str> {
    match place {
        MY_COMPUTER => Some("computer"),
        MY_DOCUMENTS => Some("folder-documents"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn scratch() -> PathBuf {
        let dir = glib::mkdtemp(std::env::temp_dir().join("winxp-fields-XXXXXX")).unwrap();
        fs::create_dir(dir.join("d")).unwrap();
        fs::write(dir.join("a.txt"), "a").unwrap();
        fs::write(dir.join("b.txt"), "b").unwrap();
        symlink(dir.join("a.txt"), dir.join("link")).unwrap();
        dir
    }

    fn target(text: &str) -> Change {
        Change {
            target: Some(text.to_owned()),
            ..Change::default()
        }
    }

    fn comment(text: &str) -> Change {
        Change {
            comment: Some(text.to_owned()),
            ..Change::default()
        }
    }

    #[test]
    fn codes_are_left_out() {
        let codes = |exec| without_codes(exec);
        assert_eq!(codes("foot"), ("foot".into(), String::new()));
        assert_eq!(codes("gimp %U"), ("gimp".into(), " %U".into()));
        assert_eq!(codes("a %i 5%% -x"), ("a  5% -x".into(), String::new()));
    }

    #[test]
    fn a_link_with_a_comment_is_an_entry() {
        let dir = scratch();
        let link = gio::File::for_path(dir.join("link"));
        let shown = read(&link).unwrap();
        assert_eq!(shown.location, name_of(&dir));
        assert_eq!(
            (shown.description.as_deref(), shown.own),
            (Some("a.txt"), false)
        );

        let entry = save(&link, &comment("Hello")).unwrap();
        assert_eq!(entry.basename().unwrap(), Path::new("link.desktop"));
        assert!(!shortcut::is_there(&link));
        let shown = read(&entry).unwrap();
        assert_eq!((shown.comment.as_str(), shown.program), ("Hello", false));
        assert_eq!(shown.found, Some(dir.join("a.txt")));
        // It follows its target as a link does.
        let other = save(&entry, &target(&dir.join("b.txt").to_string_lossy())).unwrap();
        assert!(other.equal(&entry));
        assert_eq!(read(&other).unwrap().comment, "Hello");

        let back = save(&other, &comment("")).unwrap();
        assert!(back.equal(&link) && !shortcut::is_there(&entry));
        assert_eq!(fs::read_link(dir.join("link")).unwrap(), dir.join("b.txt"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_link_that_opens_otherwise_is_an_entry() {
        let dir = scratch();
        let link = gio::File::for_path(dir.join("link"));
        let changed = Change {
            hot_key: Some(HotKey::parse("C-A-k")),
            run: Some(Run::Maximized),
            ..Change::default()
        };
        let entry = save(&link, &changed).unwrap();
        let start = read(&entry).unwrap().start;
        assert_eq!((start.run, start.run_as), (Run::Maximized, false));
        assert_eq!(start.hot_key, HotKey::parse("C-A-k"));
        // It keeps them with another target, and is a link again without them.
        let other = save(&entry, &target(&dir.join("b.txt").to_string_lossy())).unwrap();
        assert_eq!(read(&other).unwrap().start, start);
        let none = Change {
            hot_key: Some(None),
            run: Some(Run::Normal),
            ..Change::default()
        };
        assert!(save(&other, &none).unwrap().equal(&link));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn launchers_keep_what_is_not_changed() {
        let dir = scratch();
        let path = dir.join("p.desktop");
        let text = "[Desktop Entry]\nType=Application\nName=P\nExec=sh -c x %F\nIcon=i\n\
                    Comment=C\nComment[de]=D\nCategories=Q;\nDBusActivatable=true\n";
        fs::write(&path, text).unwrap();
        let file = gio::File::for_path(&path);
        assert_eq!(read(&file).unwrap().target, "sh -c x");

        let changed = Change {
            start_in: Some(dir.to_string_lossy().into_owned()),
            ..target("sh -c y")
        };
        assert!(save(&file, &changed).unwrap().equal(&file));
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("Exec=sh -c y %F\n") && text.contains("Categories=Q;"));
        assert!(text.contains(&format!("Path={}\n", dir.display())));
        assert!(!text.contains("DBusActivatable"));
        // Another program's has none of it but the comment.
        save(&file, &target("env")).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("Exec=env\n") && text.contains("Comment="));
        assert!(!text.contains("Categories") && !text.contains("Icon=i\n"));
        // A file's is a link, without one.
        let both = Change {
            comment: Some(String::new()),
            ..target(&dir.join("d").to_string_lossy())
        };
        let link = save(&file, &both).unwrap();
        assert_eq!(link.basename().unwrap(), Path::new("P"));
        assert_eq!(read(&link).unwrap().kind, "File Folder");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn what_is_not_there_is_refused() {
        let dir = scratch();
        let link = gio::File::for_path(dir.join("link"));
        let refused = |change: &Change| save(&link, change).unwrap_err();
        assert!(matches!(refused(&target("/no/x")), Refused::Target(t) if t == "/no/x"));
        let folder = Change {
            start_in: Some("/no".into()),
            ..Change::default()
        };
        assert!(matches!(refused(&folder), Refused::StartIn(t) if t == "/no"));
        // Nor over another file.
        fs::write(dir.join("link.desktop"), "").unwrap();
        assert!(matches!(refused(&comment("x")), Refused::File(_)));
        assert!(save(&link, &target("  ")).unwrap().equal(&link));
        assert_eq!(fs::read_link(dir.join("link")).unwrap(), dir.join("a.txt"));
        fs::remove_dir_all(dir).unwrap();
    }
}
