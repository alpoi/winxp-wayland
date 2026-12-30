//! Files on the clipboard, cut or copied, as file managers share them: `text/uri-list`, and
//! GNOME's `x-special/gnome-copied-files` ("cut" or "copy", then a URI a line), which says
//! which. file_ops.rs pastes them.

use std::time::Duration;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};

const COPIED: &str = "x-special/gnome-copied-files";
const URI_LIST: &str = "text/uri-list";

/// What the clipboard holds: files, and whether they were cut.
pub struct Files {
    pub cut: bool,
    pub files: Vec<gio::File>,
}

pub fn set(clipboard: &gdk::Clipboard, files: &[gio::File], cut: bool) {
    let uris: Vec<String> = files.iter().map(|f| f.uri().into()).collect();
    let copied = format!("{}\n{}", if cut { "cut" } else { "copy" }, uris.join("\n"));
    let list: String = uris.iter().map(|u| format!("{u}\r\n")).collect();
    let provider = gdk::ContentProvider::new_union(&[
        gdk::ContentProvider::for_bytes(COPIED, &glib::Bytes::from_owned(copied.into_bytes())),
        gdk::ContentProvider::for_bytes(URI_LIST, &glib::Bytes::from_owned(list.into_bytes())),
    ]);
    if let Err(e) = clipboard.set_content(Some(&provider)) {
        log!("cannot set the clipboard: {e}");
    }
}

/// Whether the clipboard holds files, so Paste is enabled.
pub fn has_files(clipboard: &gdk::Clipboard) -> bool {
    let formats = clipboard.formats();
    formats.contain_mime_type(COPIED) || formats.contain_mime_type(URI_LIST)
}

/// The clipboard's files. As a menu closes, the keyboard comes back to the desktop, and with it
/// another program's clipboard anew: until then it reads as empty, so it's read again.
pub async fn read(clipboard: &gdk::Clipboard) -> Option<Files> {
    const TRIES: u32 = 10;
    const PAUSE: Duration = Duration::from_millis(50);
    for _ in 0..TRIES {
        if let Some(files) = read_now(clipboard).await {
            return Some(files);
        }
        glib::timeout_future(PAUSE).await;
    }
    None
}

/// The clipboard's files as they are now.
pub async fn read_now(clipboard: &gdk::Clipboard) -> Option<Files> {
    if !has_files(clipboard) {
        return None;
    }
    let (stream, mime) = clipboard
        .read_future(&[COPIED, URI_LIST], glib::Priority::DEFAULT)
        .await
        .inspect_err(|e| log!("cannot read the clipboard: {e}"))
        .ok()?;
    let out = gio::MemoryOutputStream::new_resizable();
    out.splice_future(
        &stream,
        gio::OutputStreamSpliceFlags::CLOSE_SOURCE | gio::OutputStreamSpliceFlags::CLOSE_TARGET,
        glib::Priority::DEFAULT,
    )
    .await
    .inspect_err(|e| log!("cannot read the clipboard: {e}"))
    .ok()?;
    let bytes = out.steal_as_bytes();
    let text = String::from_utf8_lossy(&bytes);
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    let cut = mime == COPIED && lines.next() == Some("cut");
    let files: Vec<gio::File> = lines
        .filter(|l| !l.starts_with('#'))
        .map(gio::File::for_uri)
        .collect();
    (!files.is_empty()).then_some(Files { cut, files })
}

/// Empty the clipboard, as XP does once cut files are pasted.
pub fn clear(clipboard: &gdk::Clipboard) {
    if let Err(e) = clipboard.set_content(None::<&gdk::ContentProvider>) {
        log!("cannot empty the clipboard: {e}");
    }
}
