//! Shortcuts, XP's `.lnk` files, as what serves for them here:
//!
//! - a file's or a folder's is a symbolic link, which every program follows;
//! - a program's is its launcher (a desktop entry), so a shortcut to one is a copy of it;
//! - one to a place without a path, such as the Recycle Bin, is a desktop entry of type Link.
//!
//! As XP does, a shortcut to a shortcut leads where that one does, never to it.

use std::path::{Path, PathBuf};

use gtk::prelude::*;
use gtk::{gio, glib};

use crate::browse::Location;
use crate::desktop::{self, documents_dir};
use crate::dialogs;
use crate::own_icons;
use crate::own_names::{self, MY_COMPUTER, MY_DOCUMENTS};

pub const GROUP: &str = "Desktop Entry";
pub const NONE: Option<&gio::Cancellable> = None;
/// A desktop entry's extension.
pub const ENTRY: &str = ".desktop";
/// The wizard's name for an Internet address's.
const INTERNET_SHORTCUT: &str = "New Internet Shortcut";
pub const NOFOLLOW: gio::FileQueryInfoFlags = gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS;

/// A desktop entry, as a file of the desktop.
pub enum Entry {
    Program(gio_unix::DesktopAppInfo),
    Link {
        name: String,
        icon: gio::Icon,
        uri: String,
    },
    /// A program's launcher, the program gone: its name in `program`.
    Gone {
        name: String,
        icon: gio::Icon,
        program: String,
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
        match entry.string(GROUP, "Type").ok()?.as_str() {
            "Link" => {}
            "Application" => {
                let program = missing_program(&entry)?;
                let icon = entry.string(GROUP, "Icon").ok();
                let names: Vec<&str> = icon
                    .as_deref()
                    .into_iter()
                    .chain(["application-x-executable"])
                    .collect();
                return Some(Entry::Gone {
                    name: entry.locale_string(GROUP, "Name", None).ok()?.into(),
                    icon: gio::ThemedIcon::from_names(&names).upcast(),
                    program,
                });
            }
            _ => return None,
        }
        let uri: String = entry.string(GROUP, "URL").ok()?.into();
        Some(Entry::Link {
            name: entry.locale_string(GROUP, "Name", None).ok()?.into(),
            icon: entry
                .string(GROUP, "Icon")
                .ok()
                .and_then(|icon| gio::Icon::for_string(&icon).ok())
                .unwrap_or_else(|| match linked_path(&uri) {
                    Some(path) => icon_of(&path),
                    None => desktop::themed("application-x-generic"),
                }),
            uri,
        })
    }

    pub fn name(&self) -> String {
        match self {
            Entry::Program(app) => app.name().into(),
            Entry::Link { name, .. } | Entry::Gone { name, .. } => name.clone(),
        }
    }

    pub fn icon(&self) -> gio::Icon {
        match self {
            Entry::Program(app) => app
                .icon()
                .unwrap_or_else(|| desktop::themed("application-x-executable")),
            Entry::Link { icon, .. } | Entry::Gone { icon, .. } => icon.clone(),
        }
    }
}

/// The path of the file that an entry's address is of, if it is.
pub fn linked_path(uri: &str) -> Option<PathBuf> {
    let file = gio::File::for_uri(uri);
    file.path().filter(|_| uri.starts_with("file:"))
}

/// The icon a shortcut to a file has: the file's or the place's own, by its own name, as the
/// shortcut's may be without the extension. Gone, it keeps the icon of its type, which only its
/// name tells.
pub fn icon_of(path: &Path) -> gio::Icon {
    let to = path.canonicalize().ok().map(gio::File::for_path);
    let place = to.as_ref().and_then(place);
    if let Some(own) = place.and_then(crate::shortcut_fields::place_icon) {
        return own_icons::icon(own);
    }
    let icon = to.and_then(|to| {
        let flags = gio::FileQueryInfoFlags::NONE;
        to.query_info("standard::icon", flags, NONE).ok()?.icon()
    });
    desktop::file_icon(icon.unwrap_or_else(|| {
        let (kind, _) = gio::content_type_guess(path.file_name(), None::<&[u8]>);
        gio::content_type_get_icon(&kind)
    }))
}

/// The program of a launcher that GIO refuses, if that's because it isn't there: TryExec's, or
/// Exec's.
fn missing_program(entry: &glib::KeyFile) -> Option<String> {
    let command = entry.string(GROUP, "Exec").ok()?;
    let exec = glib::shell_parse_argv(&command).ok()?.into_iter().next()?;
    let tried = entry
        .string(GROUP, "TryExec")
        .ok()
        .map(|t| t.as_str().into());
    let program = tried
        .into_iter()
        .chain([exec])
        .find(|program| glib::find_program_in_path(program).is_none())?;
    let name = Path::new(&program).file_name()?;
    Some(name.to_string_lossy().into_owned())
}

/// The name of what a shortcut leads to, if that's no longer there.
pub fn gone(shortcut: &gio::File) -> Option<String> {
    let info = shortcut.query_info("standard::*", NOFOLLOW, NONE).ok()?;
    if info.is_symlink() {
        if shortcut.path()?.try_exists().ok()? {
            return None;
        }
        let target = info.symlink_target()?;
        return Some(target.file_name()?.to_string_lossy().into_owned());
    }
    match Entry::read(shortcut, &info)? {
        Entry::Gone { program, .. } => Some(program),
        Entry::Link { uri, .. } => {
            let path = linked_path(&uri)?;
            let there = path.try_exists().ok()?;
            (!there).then(|| path.file_name().map(|n| n.to_string_lossy().into_owned()))?
        }
        Entry::Program(_) => None,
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
    /// A command line, and its program's icon's name.
    Program {
        command: String,
        icon: String,
    },
    /// An Internet address.
    Address(String),
}

/// How XP names a new shortcut.
#[derive(Clone, Copy, PartialEq)]
pub enum Naming<'a> {
    /// Create Shortcut and Paste Shortcut: "Shortcut to NAME", "Shortcut (2) to NAME" ...
    ShortcutTo,
    /// Dropped on a folder: "NAME", "NAME (2)" ...
    Plain,
    /// As the user says, who has been asked about what has the name already.
    As(&'a str),
}

/// Make a shortcut to `source` in the folder `dir`, and give its file's name. A shortcut to a
/// shortcut is named after it: "NAME (2)" beside it.
pub fn create(source: &Source, dir: &gio::File, naming: Naming) -> Result<String, glib::Error> {
    let to_shortcut = match naming {
        Naming::As(_) => naming,
        _ => Naming::Plain,
    };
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
        // Without its own name, as it has none.
        Source::Address(uri) => {
            return link_entry(dir, INTERNET_SHORTCUT, "text-html", uri, naming);
        }
        Source::Program { command, icon } => {
            let fields = [
                ("Type", "Application"),
                ("Exec", command.as_str()),
                ("Icon", icon),
            ];
            return save_entry(dir, &program_name(command), naming, &fields);
        }
        Source::File(file) => file,
    };
    let info = file.query_info("standard::*", NOFOLLOW, NONE)?;
    let beside = file.parent().is_some_and(|parent| parent.equal(dir));
    let first = if beside { 2 } else { 1 };
    if let Some(entry) = Entry::read(file, &info) {
        // A launcher's name needn't be its file's.
        let name = entry.name().replace('/', "_");
        let key = free_name(dir, &name, ".desktop", to_shortcut, first);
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
            free_name(dir, stem, ext, to_shortcut, first),
        ),
        None => (path, free_name(dir, stem, ext, naming, 1)),
    };
    dir.child(&key).make_symbolic_link(path, NONE)?;
    Ok(key)
}

/// The first of XP's names that's free in `dir`, from the `first` on. The user's own is taken as
/// it is, for a link without an extension.
fn free_name(dir: &gio::File, stem: &str, ext: &str, naming: Naming, first: u32) -> String {
    if let Naming::As(name) = naming {
        return format!("{name}{}", if ext == ENTRY { ENTRY } else { "" });
    }
    let name = |n: u32| match (naming, n) {
        (Naming::ShortcutTo, 1) => format!("Shortcut to {stem}{ext}"),
        (Naming::ShortcutTo, n) => format!("Shortcut ({n}) to {stem}{ext}"),
        (_, 1) => format!("{stem}{ext}"),
        (_, n) => format!("{stem} ({n}){ext}"),
    };
    (first..)
        .map(name)
        .find(|n| !is_there(&dir.child(n)))
        .expect("a free name")
}

/// Whether there's such a file, be it a link that leads nowhere.
pub fn is_there(file: &gio::File) -> bool {
    file.query_file_type(NOFOLLOW, NONE) != gio::FileType::Unknown
}

/// A desktop entry of type Link, to what has no path.
fn link_entry(
    dir: &gio::File,
    name: &str,
    icon: &str,
    uri: &str,
    naming: Naming,
) -> Result<String, glib::Error> {
    let fields = [("Type", "Link"), ("Icon", icon), ("URL", uri)];
    save_entry(dir, name, naming, &fields)
}

/// A new desktop entry with these fields, and the name its file has.
fn save_entry(
    dir: &gio::File,
    name: &str,
    naming: Naming,
    fields: &[(&str, &str)],
) -> Result<String, glib::Error> {
    let key = free_name(dir, name, ENTRY, naming, 1);
    let entry = glib::KeyFile::new();
    entry.set_string(GROUP, "Name", key.strip_suffix(ENTRY).unwrap_or(&key));
    for (field, value) in fields {
        entry.set_string(GROUP, field, value);
    }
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
    write_entry(&entry, to, Some(mode))
}

/// Write a desktop entry, with the `mode` it had if it's a file's that was there.
pub fn write_entry(
    entry: &glib::KeyFile,
    to: &gio::File,
    mode: Option<u32>,
) -> Result<(), glib::Error> {
    to.replace_contents(
        entry.to_data().as_bytes(),
        None,
        false,
        gio::FileCreateFlags::REPLACE_DESTINATION,
        NONE,
    )?;
    let Some(mode) = mode else {
        return Ok(());
    };
    // As it was (a launcher may be marked executable), but the user's to write.
    to.set_attribute_uint32(
        "unix::mode",
        mode & 0o777 | 0o200,
        gio::FileQueryInfoFlags::NONE,
        NONE,
    )
}

/// What a location typed in the Create Shortcut wizard is, and the name XP offers for its
/// shortcut; or if there's no such file, which one isn't there. As XP, an address is one with a
/// scheme or beginning "www."; what's there as a whole is a file or folder, quoted or not; and
/// anything else is a command line, its program sought on the path.
pub fn locate(text: &str) -> Result<(Source, String), String> {
    let text = text.trim();
    let address = |uri: String| Ok((Source::Address(uri), INTERNET_SHORTCUT.to_owned()));
    if glib::Uri::peek_scheme(text).is_some() {
        return address(text.to_owned());
    }
    if text.to_ascii_lowercase().starts_with("www.") {
        return address(format!("http://{text}/"));
    }
    let whole = from_home(text.trim_matches('"'));
    if whole.is_absolute() && whole.exists() {
        return Ok(at_path(&whole, &[]));
    }
    let words: Vec<PathBuf> = glib::shell_parse_argv(text)
        .map_err(|_| text.trim_matches('"').to_owned())?
        .into_iter()
        .map(PathBuf::from)
        .collect();
    let (first, arguments) = words.split_first().ok_or_else(|| text.to_owned())?;
    let program = from_home(&first.to_string_lossy());
    if program.is_absolute() && program.exists() {
        return Ok(at_path(&program, arguments));
    }
    if first.components().count() == 1 && glib::find_program_in_path(first).is_some() {
        return Ok(program_source(first, arguments));
    }
    Err(first.to_string_lossy().into_owned())
}

/// Where Browse For Folder opens for a location typed in the wizard.
pub fn browsed(text: &str) -> Location {
    let text = text.trim();
    let path = from_home(text.trim_matches('"'));
    if text.is_empty() {
        Location::None
    } else if path.is_absolute() && path.exists() {
        // Without a slash at its end.
        Location::File(gio::File::for_path(path))
    } else {
        Location::Missing
    }
}

/// A path as XP's Browse writes it in the wizard: quoted if it has spaces.
pub fn quoted(path: &Path) -> String {
    let path = path.to_string_lossy();
    if path.contains(' ') {
        format!("\"{path}\"")
    } else {
        path.into_owned()
    }
}

/// A path as typed, `~` being the home folder.
pub fn from_home(text: &str) -> PathBuf {
    match text.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => {
            glib::home_dir().join(rest.trim_start_matches('/'))
        }
        _ => PathBuf::from(text),
    }
}

/// What's at a path, and its shortcut's name. Only a program takes arguments.
fn at_path(path: &Path, arguments: &[PathBuf]) -> (Source, String) {
    if dialogs::is_executable_file(path) {
        return program_source(path, arguments);
    }
    let file = gio::File::for_path(path);
    let entry = file
        .query_info("standard::*", NOFOLLOW, NONE)
        .ok()
        .and_then(|info| Entry::read(&file, &info));
    let name = if let Some(key) = place(&file) {
        own_names::name(key)
    } else if let Some(entry) = entry {
        entry.name().replace('/', "_")
    } else {
        let name = path.file_name().unwrap_or(path.as_os_str());
        let name = name.to_string_lossy();
        if path.is_dir() {
            name.into_owned()
        } else {
            without_extension(&name).to_owned()
        }
    };
    (Source::File(file), name)
}

fn program_source(program: &Path, arguments: &[PathBuf]) -> (Source, String) {
    let words = std::iter::once(program).chain(arguments.iter().map(PathBuf::as_path));
    let command = words
        .map(|word| exec_word(&word.to_string_lossy()))
        .collect::<Vec<_>>()
        .join(" ");
    let icon = program_icon(program);
    let name = program_name(&command);
    (Source::Program { command, icon }, name)
}

/// What a launcher runs, if `file` is one.
pub fn program_of(file: &gio::File) -> Option<Source> {
    let info = file.query_info("standard::*", NOFOLLOW, NONE).ok()?;
    match Entry::read(file, &info)? {
        Entry::Program(app) => Some(Source::Program {
            command: app.commandline()?.to_str()?.to_owned(),
            icon: app
                .icon()
                .and_then(|icon| IconExt::to_string(&icon))
                .map_or_else(|| "application-x-executable".to_owned(), Into::into),
        }),
        _ => None,
    }
}

/// A word of a desktop entry's Exec, quoted if it must be; `%` would start a field code.
fn exec_word(word: &str) -> String {
    let word = word.replace('%', "%%");
    let plain = |c: char| c.is_alphanumeric() || "/._-+=:,@%".contains(c);
    if !word.is_empty() && word.chars().all(plain) {
        return word;
    }
    let mut quoted = String::from('"');
    for c in word.chars() {
        if "\"`$\\".contains(c) {
            quoted.push('\\');
        }
        quoted.push(c);
    }
    quoted.push('"');
    quoted
}

/// The name of a command line's program.
fn program_name(command: &str) -> String {
    let program = glib::shell_parse_argv(command)
        .ok()
        .and_then(|words| words.into_iter().next())
        .map(PathBuf::from)
        .unwrap_or_default();
    let name = program.file_name().unwrap_or_default().to_string_lossy();
    without_extension(&name).to_owned()
}

/// A file's name as XP shows it, less its extension. What has no letter isn't one: python3.12.
fn without_extension(name: &str) -> &str {
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && ext.contains(char::is_alphabetic) => stem,
        _ => name,
    }
}

/// The icon a program has in the menus: that of the launcher with the shortest command line that
/// runs it.
fn program_icon(program: &Path) -> String {
    gio::AppInfo::all()
        .into_iter()
        .filter(|app| {
            let runs = app.executable();
            app.should_show() && runs.is_some_and(|runs| runs.file_name() == program.file_name())
        })
        .min_by_key(|app| app.commandline().map(|c| c.as_os_str().len()))
        .and_then(|app| app.icon())
        .and_then(|icon| IconExt::to_string(&icon))
        .map_or_else(|| "application-x-executable".to_owned(), Into::into)
}

/// The files that show as `name` in `dir`, whose names shortcuts named so would have.
fn named(dir: &gio::File, name: &str) -> impl Iterator<Item = gio::File> {
    [name.to_owned(), format!("{name}{ENTRY}")]
        .map(|key| dir.child(key))
        .into_iter()
        .filter(is_there)
}

/// The name the wizard offers: "NAME", or while that's taken, "NAME (2)" ...
pub fn offered_name(dir: &gio::File, name: &str) -> String {
    let numbered = |n: u32| match n {
        1 => name.to_owned(),
        n => format!("{name} ({n})"),
    };
    (1..)
        .map(numbered)
        .find(|name| named(dir, name).next().is_none())
        .expect("a free name")
}

/// What has a shortcut's name already.
#[derive(Debug, PartialEq)]
pub enum Taken {
    No,
    /// Shortcuts, which one may replace.
    Shortcut,
    /// Another file, which XP's could be beside, as `.lnk` is part of its name.
    File,
}

/// What in `dir` is called `name`, other than the wizard's own `placeholder`.
pub fn taken(dir: &gio::File, name: &str, placeholder: &gio::File) -> Taken {
    let mut taken = Taken::No;
    for file in named(dir, name).filter(|file| !file.equal(placeholder)) {
        let shortcut = file
            .query_info("standard::*", NOFOLLOW, NONE)
            .is_ok_and(|info| info.is_symlink() || Entry::read(&file, &info).is_some());
        if !shortcut {
            return Taken::File;
        }
        taken = Taken::Shortcut;
    }
    taken
}

/// Make the wizard's shortcut, called `name`, in place of the `placeholder` and of what's called
/// so, and give its file's name.
pub fn create_as(
    source: &Source,
    dir: &gio::File,
    name: &str,
    placeholder: &gio::File,
) -> Result<String, glib::Error> {
    for file in named(dir, name) {
        file.delete(NONE)?;
    }
    let key = create(source, dir, Naming::As(name))?;
    if is_there(placeholder) && !placeholder.equal(&dir.child(&key)) {
        placeholder.delete(NONE)?;
    }
    Ok(key)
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

    /// What the wizard made of each location in XP, and the names it offered.
    #[test]
    fn located_as_xps() {
        let s = Scratch::new("shortcut-locations");
        fs::write(s.0.join("win.ini"), "").unwrap();
        fs::create_dir(s.0.join("Program Files")).unwrap();
        let at = |rest: &str| format!("{}/{rest}", s.0.display());
        let name = |text: &str| locate(text).map(|(_, name)| name);
        assert_eq!(name(&at("win.ini")).unwrap(), "win");
        assert_eq!(name(&at("win.ini foo")).unwrap(), "win");
        assert_eq!(name(&format!("  {}  ", at("folder"))).unwrap(), "folder");
        assert_eq!(name(&at("Program Files")).unwrap(), "Program Files");
        let quoted = format!("\"{}\"", at("Program Files"));
        assert_eq!(name(&quoted).unwrap(), "Program Files");
        for address in [
            "http://example.com/a/b.html",
            "www.example.com",
            "mailto:a@b.c",
        ] {
            assert_eq!(name(address).unwrap(), "New Internet Shortcut");
        }
        assert_eq!(name("zzz foo bar").unwrap_err(), "zzz");
        assert_eq!(name("\"zzz foo\" bar").unwrap_err(), "zzz foo");
        assert_eq!(name("example.com").unwrap_err(), "example.com");
        assert_eq!(name(&at("Nowhere/a b")).unwrap_err(), at("Nowhere/a"));
        match locate("sh -c 'echo 5%'").unwrap() {
            (Source::Program { command, .. }, name) => {
                assert_eq!(
                    (command.as_str(), name.as_str()),
                    ("sh -c \"echo 5%%\"", "sh")
                );
            }
            _ => panic!("not a program"),
        }
    }

    #[test]
    fn the_wizard_replaces_only_shortcuts() {
        let s = Scratch::new("shortcut-wizard");
        let dir = gio::File::for_path(&s.0);
        let placeholder = dir.child("New Shortcut");
        fs::write(s.0.join("New Shortcut"), "").unwrap();
        fs::write(s.0.join("win.ini"), "").unwrap();
        let (source, name) = locate(&s.0.join("win.ini").to_string_lossy()).unwrap();
        assert_eq!(offered_name(&dir, &name), "win");
        assert_eq!(taken(&dir, "New Shortcut", &placeholder), Taken::No);
        assert_eq!(
            create_as(&source, &dir, "win", &placeholder).unwrap(),
            "win"
        );
        assert_eq!(fs::read_link(s.0.join("win")).unwrap(), s.0.join("win.ini"));
        assert!(!s.0.join("New Shortcut").exists());
        assert_eq!(offered_name(&dir, "win"), "win (2)");
        assert_eq!(taken(&dir, "win", &placeholder), Taken::Shortcut);
        assert_eq!(taken(&dir, "folder", &placeholder), Taken::File);
        // An address's takes the link's place, though its file has another name.
        let address = Source::Address("http://example.com".into());
        let key = create_as(&address, &dir, "win", &placeholder).unwrap();
        assert_eq!(key, "win.desktop");
        assert!(!s.0.join("win").exists());
        assert_eq!(taken(&dir, "win", &placeholder), Taken::Shortcut);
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
    fn missing_targets_are_named() {
        let s = Scratch::new("shortcut-gone");
        let gone = |name: &str| super::gone(&gio::File::for_path(s.0.join(name)));
        fs::write(s.0.join("there"), "").unwrap();
        std::os::unix::fs::symlink(s.0.join("there"), s.0.join("whole")).unwrap();
        std::os::unix::fs::symlink(s.0.join("no/a.txt"), s.0.join("broken")).unwrap();
        assert_eq!(gone("there"), None);
        assert_eq!(gone("whole"), None);
        assert_eq!(gone("broken").as_deref(), Some("a.txt"));
        let launcher = |name: &str, exec: &str| {
            let text = format!("[Desktop Entry]\nType=Application\nName=N\nExec={exec}\n");
            fs::write(s.0.join(name), text).unwrap();
        };
        launcher("a.desktop", "true %U");
        launcher("b.desktop", "/nowhere/winxp-no-such %U");
        assert_eq!(gone("a.desktop"), None);
        assert_eq!(gone("b.desktop").as_deref(), Some("winxp-no-such"));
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
