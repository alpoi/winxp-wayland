//! The Recycle Bin: gvfs's `trash:///`, every drive's trash and not only the home folder's.

use std::time::Instant;

use gtk::prelude::*;
use gtk::{gio, glib};

use crate::file_ops::{self, Recycled};
use crate::message_box::{self, Answer, Deleted, Question};
use crate::{desktop, spawn};

pub const URI: &str = "trash:///";

/// How many items XP no longer counts when it asks whether to delete them.
const MANY: usize = 100;

pub fn dir() -> gio::File {
    gio::File::for_uri(URI)
}

/// Its icon, empty or full.
pub fn icon() -> &'static str {
    if is_full() {
        "user-trash-full"
    } else {
        "user-trash"
    }
}

/// Whether it holds anything, as gvfs counts it.
pub fn is_full() -> bool {
    match dir().query_info(
        "trash::item-count",
        gio::FileQueryInfoFlags::NONE,
        None::<&gio::Cancellable>,
    ) {
        Ok(info) => info.attribute_uint32("trash::item-count") > 0,
        Err(e) => {
            log!("cannot count {URI}: {e}");
            false
        }
    }
}

/// Empty Recycle Bin: delete all it holds for good, once the user says yes. XP asks about a lone
/// item as a file, even if it's a folder or read-only. Its sound comes last, also when it was
/// cancelled partway; the time the question took doesn't bring the progress dialog sooner.
pub async fn empty(window: &gtk::Window) {
    let items = match gio::spawn_blocking(items).await {
        Ok(Ok(items)) => items,
        Ok(Err(e)) => {
            log!("cannot read {URI}: {e}");
            return;
        }
        Err(_) => return,
    };
    let name;
    let what = match items.as_slice() {
        [] => return,
        [item] => {
            name = shown_name(&item.item).await;
            Deleted::File { name: &name }
        }
        _ if items.len() < MANY => Deleted::Several(items.len()),
        _ => Deleted::All,
    };
    let question = Question::Delete { what, bin: None };
    if message_box::ask(window, question, false).await != Answer::Yes {
        return;
    }
    file_ops::empty(window, items, Instant::now()).await;
    // XP's EmptyRecycleBin.
    spawn("canberra-gtk-play -i trash-empty");
}

/// What it holds, and where gvfs keeps the folders.
fn items() -> Result<Vec<Recycled>, glib::Error> {
    let dir = dir();
    dir.enumerate_children(
        "standard::name,standard::type,standard::target-uri",
        gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS,
        None::<&gio::Cancellable>,
    )?
    .map(|info| {
        let info = info?;
        let folder = (info.file_type() == gio::FileType::Directory)
            .then(|| info.attribute_string("standard::target-uri"))
            .flatten();
        Ok(Recycled {
            item: dir.child(info.name()),
            folder: folder.map(|uri| gio::File::for_uri(&uri)),
        })
    })
    .collect()
}

/// An item's name as the desktop showed it: its name in the trash can have a number added.
async fn shown_name(item: &gio::File) -> String {
    let info = item
        .query_info_future(
            desktop::LISTED,
            gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS,
            glib::Priority::DEFAULT,
        )
        .await;
    match info {
        Ok(info) => desktop::shown(item, &info).0,
        Err(_) => file_ops::base_name(item),
    }
}
