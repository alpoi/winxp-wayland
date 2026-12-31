//! What can be done with a file by its type: the verbs at the top of its menu, as XP's registry
//! gives them (`HKCR\<type>\shell`), and the programs in Open With.

use std::path::Path;

use gio_unix::prelude::*;
use gtk::{gio, glib};

/// The types XP warns about before opening one, by their extensions (`NoOpen` in its registry),
/// and what it calls them. Those without a name are only "BIN File".
const GUARDED: [(&str, Option<&str>); 13] = [
    ("bin", None),
    ("chk", Some("Recovered File Fragments")),
    ("ctt", Some("Messenger Contact List")),
    ("dat", None),
    ("db", Some("Data Base File")),
    ("dll", Some("Application Extension")),
    ("dos", None),
    ("drv", Some("Device driver")),
    ("nls", None),
    ("ocx", Some("ActiveX Control")),
    ("psw", Some("Password Backup")),
    ("sys", Some("System file")),
    ("wmdb", Some("Windows Media Library")),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Verb {
    Edit,
    Print,
}

/// The verbs of a type.
#[derive(Debug, PartialEq)]
pub struct Verbs {
    /// What its menu calls Open.
    pub open: &'static str,
    /// The verbs after it, in XP's order.
    pub others: &'static [Verb],
    /// Whether a line comes between them and Open With, as after a picture's.
    pub apart: bool,
}

/// The verbs of the content type `kind`. Print is only on what the print system takes itself:
/// text, pictures and PDF.
pub fn verbs(kind: &str) -> Verbs {
    let is = |what: &str| gio::content_type_is_a(kind, what);
    let any = |kinds: &[&'static str]| kinds.iter().any(|what| is(what));
    let (open, others): (_, &[Verb]) = if kind.starts_with("image/") {
        ("Pre_view", &[Verb::Edit, Verb::Print])
    } else if kind.starts_with("audio/") || kind.starts_with("video/") || is("application/ogg") {
        ("_Play", &[])
    } else if any(&["text/html", "application/xhtml+xml", "text/css"]) {
        ("_Open", &[Verb::Edit])
    } else if any(&["application/xml", "text/xml"]) {
        ("_Open", &[])
    } else if any(&["application/pdf", "text/x-log"]) {
        ("_Open", &[Verb::Print])
    } else if any(&[
        "application/x-shellscript",
        "application/javascript",
        "text/javascript",
        "application/x-bat",
        "text/x-ms-regedit",
    ]) {
        ("_Open", &[Verb::Edit, Verb::Print])
    } else if is("text/plain") {
        ("_Open", &[Verb::Print, Verb::Edit])
    } else {
        ("_Open", &[])
    };
    Verbs {
        open,
        others,
        apart: kind.starts_with("image/"),
    }
}

/// Whether the content type `kind` is a ZIP file's: not one of the many that are ZIP files inside,
/// as documents are.
pub fn is_zip(kind: &str) -> bool {
    gio::content_type_equals(kind, "application/zip")
}

/// The content type of `file`. An empty file's goes by its name, as GIO calls it a zero-size
/// one, and so does that of one that's gone.
pub fn kind(file: &gio::File) -> String {
    file.query_info(
        "standard::content-type",
        gio::FileQueryInfoFlags::NONE,
        gio::Cancellable::NONE,
    )
    .ok()
    .and_then(|info| info.content_type())
    .filter(|kind| kind != "application/x-zerosize")
    .unwrap_or_else(|| gio::content_type_guess(file.basename(), None::<&[u8]>).0)
    .into()
}

/// What `file`'s type is called: one nobody knows by its extension, as XP's "XYZ File".
pub fn type_name(file: &gio::File) -> String {
    let kind = kind(file);
    if !gio::content_type_is_unknown(&kind) {
        return gio::content_type_get_description(&kind).into();
    }
    extension(file).map_or("File".to_owned(), |e| format!("{} File", e.to_uppercase()))
}

/// The program that opens `file`.
pub fn default_program(file: &gio::File) -> Option<gio::AppInfo> {
    gio::AppInfo::default_for_type(&kind(file), false)
}

/// The extension of `file`'s name, in lower case.
pub fn extension(file: &gio::File) -> Option<String> {
    let name = file.basename()?;
    let (_, extension) = name.to_str()?.rsplit_once('.')?;
    Some(extension.to_lowercase()).filter(|e| !e.is_empty())
}

/// The content type `file`'s name alone tells, if it's a known one's.
pub fn named(file: &gio::File) -> Option<String> {
    let (kind, uncertain) = gio::content_type_guess(file.basename(), None::<&[u8]>);
    (!uncertain && !gio::content_type_is_unknown(&kind)).then(|| kind.into())
}

/// What the type of `file` is called, if XP warns before opening it: one of the system's, until
/// a program is chosen for it. Its name counts, not what's in it, which is often like text.
pub fn guarded(file: &gio::File) -> Option<String> {
    let extension = extension(file)?;
    let (_, name) = GUARDED.iter().find(|(guarded, _)| *guarded == extension)?;
    let chosen = named(file).and_then(|kind| gio::AppInfo::default_for_type(&kind, false));
    chosen.is_none().then(|| match name {
        Some(name) => (*name).to_owned(),
        None => format!("{} File", extension.to_uppercase()),
    })
}

/// The program a file is: a desktop entry's, or an executable file.
pub fn program_at(path: &Path) -> Option<gio::AppInfo> {
    if path.extension().is_some_and(|e| e == "desktop") {
        return gio_unix::DesktopAppInfo::from_filename(path).map(Cast::upcast);
    }
    if !crate::dialogs::is_executable_file(path) {
        return None;
    }
    let name = glib::filename_display_name(path.file_name()?);
    // In a desktop entry, % begins a field.
    let command = glib::shell_quote(path).into_string().ok()?;
    let command = command.replace('%', "%%");
    gio::AppInfo::create_from_commandline(command, Some(&name), gio::AppInfoCreateFlags::NONE)
        .inspect_err(|e| log!("cannot run {}: {e}", path.display()))
        .ok()
}

/// Have `app` among the programs of `file`'s type, first after the default. A type without a
/// default gets none by it, as GIO would make it.
pub fn add_program(file: &gio::File, app: &gio::AppInfo) -> Result<(), glib::Error> {
    let kind = kind(file);
    let Some(default) = gio::AppInfo::default_for_type(&kind, false) else {
        return Ok(());
    };
    if default.equal(app) {
        return Ok(());
    }
    // One that wasn't chosen is only the first of the type's programs, which `app` becomes.
    default.set_as_default_for_type(&kind)?;
    app.set_as_last_used_for_type(&kind)
}

/// Open `file`'s type in `app` from now on. An extension nobody knows becomes a type, called
/// `description`.
pub async fn set_default(
    file: &gio::File,
    app: &gio::AppInfo,
    description: &str,
) -> Result<(), glib::Error> {
    let kind = match (named(file), extension(file)) {
        (None, Some(extension)) => define(&extension, description, &kind(file)).await?,
        _ => kind(file),
    };
    app.set_as_default_for_type(&kind)
}

/// Make `extension` a content type, a kind of `parent`, what its files seem to be, and give its
/// name: the one GIO makes for an extension's programs.
async fn define(extension: &str, description: &str, parent: &str) -> Result<String, glib::Error> {
    let kind = format!("application/x-extension-{extension}");
    let mime = glib::user_data_dir().join("mime");
    let packages = mime.join("packages");
    let file = packages.join(format!("winxp-extension-{extension}.xml"));
    let failed = |e: std::io::Error| glib::Error::new(gio::IOErrorEnum::Failed, &e.to_string());
    std::fs::create_dir_all(&packages).map_err(failed)?;
    std::fs::write(&file, package(extension, &kind, description, parent)).map_err(failed)?;
    let command = ["update-mime-database".as_ref(), mime.as_os_str()];
    gio::Subprocess::newv(&command, gio::SubprocessFlags::STDERR_SILENCE)?
        .wait_check_future()
        .await?;
    Ok(kind)
}

/// The shared MIME database's file for such a type.
fn package(extension: &str, kind: &str, description: &str, parent: &str) -> String {
    let description = match description {
        "" => format!("{} File", extension.to_uppercase()),
        description => description.to_owned(),
    };
    // In a glob these stand for others.
    let glob: String = extension
        .chars()
        .flat_map(|c| match c {
            '*' | '?' | '[' => vec!['[', c, ']'],
            c => vec![c],
        })
        .collect();
    let [kind, description, parent, glob] =
        [kind, &description, parent, &glob].map(glib::markup_escape_text);
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <mime-info xmlns=\"http://www.freedesktop.org/standards/shared-mime-info\">\n  \
         <mime-type type=\"{kind}\">\n    \
         <comment>{description}</comment>\n    \
         <sub-class-of type=\"{parent}\"/>\n    \
         <glob pattern=\"*.{glob}\"/>\n  \
         </mime-type>\n\
         </mime-info>\n"
    )
}

/// The desktop IDs of the programs the user has chosen for the content type `kind`, the last
/// chosen first, as GIO keeps them.
fn chosen(kind: &str) -> Vec<glib::GString> {
    let list = glib::KeyFile::new();
    let path = glib::user_config_dir().join("mimeapps.list");
    if list.load_from_file(path, glib::KeyFileFlags::NONE).is_err() {
        return Vec::new();
    }
    list.string_list("Added Associations", kind)
        .map(|ids| ids.iter().map(|id| id.to_owned().into()).collect())
        .unwrap_or_default()
}

/// The programs that open the content type `kind`: its own first, then those the user chose,
/// the last chosen first, then the others by name.
pub fn programs(kind: &str) -> Vec<gio::AppInfo> {
    let default = gio::AppInfo::default_for_type(kind, false);
    let chosen = chosen(kind);
    let mut others: Vec<_> = gio::AppInfo::all_for_type(kind)
        .into_iter()
        .filter(|app| app.supports_files() || app.supports_uris())
        .filter(|app| !default.as_ref().is_some_and(|d| d.equal(app)))
        .collect();
    others.sort_by_key(|app| {
        let place = chosen.iter().position(|id| app.id().as_ref() == Some(id));
        (place.unwrap_or(chosen.len()), app.name().to_lowercase())
    });
    default.into_iter().chain(others).collect()
}

/// The program that Edit opens the content type `kind` in: for a picture, the first that isn't
/// only a viewer (XP's Paint), and for the rest the text editor (Notepad).
pub fn editor(kind: &str) -> Option<gio::AppInfo> {
    if !kind.starts_with("image/") {
        return gio::AppInfo::default_for_type("text/plain", false);
    }
    programs(kind).into_iter().find(|app| {
        app.downcast_ref::<gio_unix::DesktopAppInfo>()
            .and_then(|app| app.categories())
            .is_some_and(|categories| draws(&categories))
    })
}

/// Whether a program of these categories (a desktop entry's) draws pictures.
fn draws(categories: &str) -> bool {
    let has = |what| categories.split(';').any(|c| c == what);
    has("Graphics") && !has("Viewer")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verbs_by_type() {
        let picture = verbs("image/png");
        assert_eq!(picture.open, "Pre_view");
        assert_eq!(picture.others, [Verb::Edit, Verb::Print]);
        assert!(picture.apart);
        assert_eq!(verbs("audio/x-wav").open, "_Play");
        assert_eq!(verbs("text/plain").others, [Verb::Print, Verb::Edit]);
        assert_eq!(verbs("text/html").others, [Verb::Edit]);
        assert_eq!(verbs("application/pdf").others, [Verb::Print]);
        assert!(verbs("application/zip").others.is_empty());
        assert!(!verbs("text/plain").apart);
        assert!(is_zip("application/zip"));
        assert!(!is_zip("application/epub+zip"));
    }

    #[test]
    fn extensions_by_name() {
        let extension = |name| extension(&gio::File::for_path(format!("/x.y/{name}")));
        assert_eq!(extension("a.TXT").as_deref(), Some("txt"));
        assert_eq!(extension("a.tar.gz").as_deref(), Some("gz"));
        assert_eq!(extension("a"), None);
        assert_eq!(extension("a."), None);
    }

    #[test]
    fn packages_are_escaped() {
        let made = package("x*", "application/x-extension-x*", "A & B", "text/plain");
        assert!(made.contains("<comment>A &amp; B</comment>"));
        assert!(made.contains("<glob pattern=\"*.x[*]\"/>"));
        assert!(package("xyz", "k", "", "p").contains("<comment>XYZ File</comment>"));
    }

    #[test]
    fn viewers_do_not_edit() {
        assert!(draws("Graphics;2DGraphics;RasterGraphics;GTK;"));
        assert!(!draws("GNOME;GTK;Graphics;RasterGraphics;Viewer;"));
        assert!(!draws("Utility;TextEditor;"));
    }
}
