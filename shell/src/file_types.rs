//! What can be done with a file by its type: the verbs at the top of its menu, as XP's registry
//! gives them (`HKCR\<type>\shell`), and the programs in Open With.

use gio_unix::prelude::*;
use gtk::gio;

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

/// The programs that open the content type `kind`: its own first, then the others by name.
pub fn programs(kind: &str) -> Vec<gio::AppInfo> {
    let default = gio::AppInfo::default_for_type(kind, false);
    let mut others: Vec<_> = gio::AppInfo::all_for_type(kind)
        .into_iter()
        .filter(|app| app.supports_files() || app.supports_uris())
        .filter(|app| !default.as_ref().is_some_and(|d| d.equal(app)))
        .collect();
    others.sort_by_key(|app| app.name().to_lowercase());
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
    fn viewers_do_not_edit() {
        assert!(draws("Graphics;2DGraphics;RasterGraphics;GTK;"));
        assert!(!draws("GNOME;GTK;Graphics;RasterGraphics;Viewer;"));
        assert!(!draws("Utility;TextEditor;"));
    }
}
