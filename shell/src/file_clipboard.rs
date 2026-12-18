//! Files on the clipboard, cut or copied, as file managers share them: `text/uri-list`, and
//! GNOME's `x-special/gnome-copied-files` ("cut" or "copy", then a URI a line), which says
//! which. And pasting them into a folder as XP's Explorer does.

use gtk::prelude::*;
use gtk::{gdk, gio, glib};

const COPIED: &str = "x-special/gnome-copied-files";
const URI_LIST: &str = "text/uri-list";

/// What the clipboard holds: files, and whether they were cut.
pub struct Files {
    pub cut: bool,
    pub files: Vec<gio::File>,
}

/// Put `files` on the clipboard, cut or copied.
pub fn set(clipboard: &gdk::Clipboard, files: &[gio::File], cut: bool) {
    let uris: Vec<String> = files.iter().map(|f| f.uri().into()).collect();
    let copied = format!("{}\n{}", if cut { "cut" } else { "copy" }, uris.join("\n"));
    let list: String = uris.iter().map(|u| format!("{u}\r\n")).collect();
    let provider = gdk::ContentProvider::new_union(&[
        gdk::ContentProvider::for_bytes(COPIED, &glib::Bytes::from_owned(copied.into_bytes())),
        gdk::ContentProvider::for_bytes(URI_LIST, &glib::Bytes::from_owned(list.into_bytes())),
    ]);
    if let Err(e) = clipboard.set_content(Some(&provider)) {
        eprintln!("winxp-shell: cannot set the clipboard: {e}");
    }
}

/// Whether the clipboard holds files, so Paste is enabled.
pub fn has_files(clipboard: &gdk::Clipboard) -> bool {
    let formats = clipboard.formats();
    formats.contain_mime_type(COPIED) || formats.contain_mime_type(URI_LIST)
}

/// The files on the clipboard, if it holds any.
pub async fn read(clipboard: &gdk::Clipboard) -> Option<Files> {
    if !has_files(clipboard) {
        return None;
    }
    let (stream, mime) = clipboard
        .read_future(&[COPIED, URI_LIST], glib::Priority::DEFAULT)
        .await
        .inspect_err(|e| eprintln!("winxp-shell: cannot read the clipboard: {e}"))
        .ok()?;
    let out = gio::MemoryOutputStream::new_resizable();
    out.splice_future(
        &stream,
        gio::OutputStreamSpliceFlags::CLOSE_SOURCE | gio::OutputStreamSpliceFlags::CLOSE_TARGET,
        glib::Priority::DEFAULT,
    )
    .await
    .inspect_err(|e| eprintln!("winxp-shell: cannot read the clipboard: {e}"))
    .ok()?;
    let bytes = out.steal_as_bytes();
    let text = String::from_utf8_lossy(&bytes);
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    let cut = mime == COPIED && lines.next() == Some("cut");
    let files = lines
        .filter(|l| !l.starts_with('#'))
        .map(gio::File::for_uri)
        .collect();
    Some(Files { cut, files })
}

/// Empty the clipboard, as XP does once cut files are pasted.
pub fn clear(clipboard: &gdk::Clipboard) {
    if let Err(e) = clipboard.set_content(None::<&gdk::ContentProvider>) {
        eprintln!("winxp-shell: cannot empty the clipboard: {e}");
    }
}

/// Where dropped or pasted files go.
#[derive(Clone)]
pub enum Target {
    Folder(gio::File),
    Trash,
}

/// Paste `files` into `into`, in a thread: cut ones are moved (those already there stay),
/// copied ones copied, folders with all they hold, named "Copy of …", "Copy (2) of …" as XP
/// names them when they're copied into their own folder. Files go to the Recycle Bin either
/// way. Gives the names they have in the folder, of those that got there; errors are logged
/// (XP explains them in dialogs).
pub async fn paste(files: Vec<gio::File>, cut: bool, into: Target) -> Vec<String> {
    let pasted = gio::spawn_blocking(move || {
        files
            .iter()
            .filter_map(|file| {
                paste_one(file, cut, &into)
                    .inspect_err(|e| eprintln!("winxp-shell: cannot paste {}: {e}", file.uri()))
                    .ok()
                    .flatten()
            })
            .collect()
    })
    .await;
    pasted.unwrap_or_default()
}

fn paste_one(file: &gio::File, cut: bool, into: &Target) -> Result<Option<String>, glib::Error> {
    let none = None::<&gio::Cancellable>;
    let dir = match into {
        Target::Trash => return file.trash(none).map(|()| None),
        Target::Folder(dir) => dir,
    };
    let name = file
        .basename()
        .ok_or_else(|| glib::Error::new(gio::IOErrorEnum::InvalidFilename, "no name"))?;
    let name = name.to_string_lossy().into_owned();
    if file.equal(dir) || dir.has_prefix(file) {
        return Err(glib::Error::new(
            gio::IOErrorEnum::InvalidArgument,
            "the destination folder is the source folder or inside it",
        ));
    }
    let home = file.parent().is_some_and(|p| p.equal(dir));
    if cut {
        if !home {
            file.move_(
                &dir.child(&name),
                gio::FileCopyFlags::NOFOLLOW_SYMLINKS,
                none,
                None,
            )?;
        }
        return Ok(Some(name));
    }
    let name = if home {
        (1..)
            .map(|n| match n {
                1 => format!("Copy of {name}"),
                n => format!("Copy ({n}) of {name}"),
            })
            .find(|n| !dir.child(n).query_exists(none))
            .unwrap_or(name)
    } else {
        name
    };
    copy_tree(file, &dir.child(&name))?;
    Ok(Some(name))
}

/// Copy a file, or a folder and all it holds, keeping times and permissions.
fn copy_tree(from: &gio::File, to: &gio::File) -> Result<(), glib::Error> {
    let none = None::<&gio::Cancellable>;
    let kind = from.query_file_type(gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS, none);
    if kind != gio::FileType::Directory {
        let flags = gio::FileCopyFlags::NOFOLLOW_SYMLINKS | gio::FileCopyFlags::ALL_METADATA;
        return from.copy(to, flags, none, None);
    }
    to.make_directory(none)?;
    for info in from.enumerate_children(
        "standard::name",
        gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS,
        none,
    )? {
        let name = info?.name();
        copy_tree(&from.child(&name), &to.child(&name))?;
    }
    // Its times last, as copying into it changed them.
    let info = from.query_info(
        "time::modified,time::modified-usec,time::access,time::access-usec,unix::mode",
        gio::FileQueryInfoFlags::NONE,
        none,
    )?;
    to.set_attributes_from_info(&info, gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS, none)
}
