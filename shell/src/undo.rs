//! XP's Undo: the desktop's menu's "Undo Copy", and Ctrl+Z.
//!
//! One list for every folder, of the last ten copies, moves, deletions to the Recycle Bin and
//! renames, until the shell restarts. New files and shortcuts aren't on it. Undoing takes the
//! last off, even if the user then says no or it can't be done, and can't itself be undone. A
//! file deleted for good, or emptied from the Recycle Bin, takes what was done to it off the
//! list, and all that was done before.

use std::cell::RefCell;
use std::path::PathBuf;
use std::time::Instant;

use gtk::prelude::*;
use gtk::{gio, glib};

use crate::file_ops::{self, Job};
use crate::{desktop, message_box, recycle_bin};

const MOST: usize = 10;

/// Something done, as undoing it needs it.
enum Act {
    /// The copies.
    Copy(Vec<gio::File>),
    Move(Vec<Moved>),
    /// Where the files in the Recycle Bin were.
    Delete(Vec<gio::File>),
    Rename(Renamed),
}

struct Moved {
    was: gio::File,
    now: gio::File,
}

/// A renamed file, and the names it showed.
pub struct Renamed {
    pub was: gio::File,
    pub now: gio::File,
    pub old: String,
    pub new: String,
    /// Whether it's a desktop entry, with its name in it.
    pub entry: bool,
}

thread_local! {
    static ACTS: RefCell<Vec<Act>> = const { RefCell::new(Vec::new()) };
}

fn add(act: Act) {
    ACTS.with_borrow_mut(|acts| {
        if acts.len() == MOST {
            acts.remove(0);
        }
        acts.push(act);
    });
}

/// A job was done to `files`: those `done`, by their index and their new names.
pub fn did(job: &Job, files: &[gio::File], done: &[(usize, String)]) {
    if done.is_empty() {
        return;
    }
    let was = || done.iter().map(|(i, _)| files[*i].clone());
    let now = |dir: &gio::File| {
        let dir = file_ops::real(dir);
        done.iter().map(move |(_, name)| dir.child(name))
    };
    match job {
        Job::Copy(dir) => add(Act::Copy(now(dir).collect())),
        Job::Move(dir) => {
            let moved = was().zip(now(dir)).map(|(was, now)| Moved { was, now });
            add(Act::Move(moved.collect()));
        }
        Job::Recycle => add(Act::Delete(was().collect())),
        Job::Delete => {
            for file in was() {
                deleted(&file_ops::real_entry(&file));
            }
        }
    }
}

pub fn renamed(mut renamed: Renamed) {
    renamed.now = file_ops::real_entry(&renamed.now);
    add(Act::Rename(renamed));
}

/// `file`, and all it held if it was a folder, was deleted for good.
fn deleted(file: &gio::File) {
    let gone = |now: &gio::File| now.equal(file) || now.has_prefix(file);
    forget(|act| match act {
        Act::Copy(copies) => copies.iter().any(gone),
        Act::Move(moved) => moved.iter().any(|m| gone(&m.now)),
        Act::Delete(_) => false,
        Act::Rename(renamed) => gone(&renamed.now),
    });
}

/// What was at `paths` was deleted from the Recycle Bin.
pub fn emptied(paths: &[PathBuf]) {
    forget(|act| match act {
        Act::Delete(files) => files
            .iter()
            .any(|file| recycle_bin::places(file).iter().any(|p| paths.contains(p))),
        _ => false,
    });
}

/// Forget the last act that's `about` what's gone, and those before it.
fn forget(about: impl Fn(&Act) -> bool) {
    ACTS.with_borrow_mut(|acts| {
        if let Some(last) = acts.iter().rposition(about) {
            acts.drain(..=last);
        }
    });
}

/// The menu's label for undoing the last act; with none, XP has no such item.
pub fn label() -> Option<&'static str> {
    ACTS.with_borrow(|acts| {
        acts.last().map(|act| match act {
            Act::Copy(_) => "_Undo Copy",
            Act::Move(_) => "_Undo Move",
            Act::Delete(_) => "_Undo Delete",
            Act::Rename(_) => "_Undo Rename",
        })
    })
}

/// Undo the last act, asking and explaining in boxes over `window`: XP deletes copies for good,
/// asking as Shift+Delete does, and moves files back as any move, but renames and restores
/// without asking. The desktop's watch sees them come and go: those that come back take the
/// first free cells, the last one done first.
pub async fn undo(window: &gtk::Window) {
    let Some(act) = ACTS.with_borrow_mut(Vec::pop) else {
        return;
    };
    let (title, text) = match act {
        Act::Copy(copies) => {
            if copies.iter().all(there) {
                desktop::ask_and_delete(window, copies, true).await;
                return;
            }
            ("Error Deleting File or Folder", gone("delete"))
        }
        Act::Move(moved) => {
            if moved.iter().all(|m| there(&m.now)) {
                move_back(window, moved).await;
                return;
            }
            (MOVING, gone("move"))
        }
        Act::Delete(mut files) => {
            files.reverse();
            let restored = {
                let files = files.clone();
                gio::spawn_blocking(move || restore(&files)).await
            };
            desktop::came_back(&files);
            match restored {
                Ok(Err(text)) => (MOVING, text),
                _ => return,
            }
        }
        Act::Rename(renamed) if there(&renamed.now) => match desktop::rename_back(&renamed) {
            Ok(()) => return,
            Err(error) => error,
        },
        Act::Rename(_) => ("Error Renaming File or Folder", gone("rename")),
    };
    message_box::file_error_shown(window, title, &text).await;
}

const MOVING: &str = "Error Moving File or Folder";

/// XP's words for a file that's no longer where it was put.
fn gone(verb: &str) -> String {
    format!("Cannot {verb} file: Cannot read from the source file or disk.")
}

const NONE: Option<&gio::Cancellable> = None;

fn there(file: &gio::File) -> bool {
    file.query_file_type(gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS, NONE) != gio::FileType::Unknown
}

/// Move files back to their folders, those that were in the same one together.
async fn move_back(window: &gtk::Window, moved: Vec<Moved>) {
    let mut folders: Vec<(gio::File, Vec<gio::File>)> = Vec::new();
    for Moved { was, now } in moved.into_iter().rev() {
        let Some(dir) = was.parent() else { continue };
        match folders.iter_mut().find(|(d, _)| d.equal(&dir)) {
            Some((_, files)) => files.push(now),
            None => folders.push((dir, vec![now])),
        }
    }
    for (dir, files) in folders {
        let count = files.len();
        let job = Job::Move(dir.clone());
        let done = file_ops::perform(window, files, job, Instant::now()).await;
        let back: Vec<gio::File> = done.iter().map(|(_, name)| dir.child(name)).collect();
        desktop::came_back(&back);
        if done.len() < count {
            break;
        }
    }
}

/// Put files back from the Recycle Bin, or give the error box's text. XP replaces without a word
/// what has taken a file's place; here that goes to the Recycle Bin, not to be lost.
fn restore(files: &[gio::File]) -> Result<(), String> {
    let failed = |file: &gio::File, e: &glib::Error| {
        log!("cannot restore {}: {e}", file.uri());
        let name = file_ops::base_name(file);
        format!("Cannot move {name}: {}", file_ops::why(e))
    };
    let items = recycle_bin::find(files).map_err(|e| failed(&recycle_bin::dir(), &e))?;
    for (file, item) in files.iter().zip(items) {
        let item = item.ok_or_else(|| gone("move"))?;
        if there(file) {
            file.trash(NONE).map_err(|e| failed(file, &e))?;
        }
        item.move_(file, gio::FileCopyFlags::NOFOLLOW_SYMLINKS, NONE, None)
            .map_err(|e| failed(file, &e))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str) -> gio::File {
        gio::File::for_path(path)
    }

    fn rename(was: &str, now: &str) {
        renamed(Renamed {
            was: file(was),
            now: file(now),
            old: String::new(),
            new: String::new(),
            entry: false,
        });
    }

    fn count() -> usize {
        ACTS.with_borrow(Vec::len)
    }

    #[test]
    fn keeps_the_last_ten() {
        for n in 0..14 {
            rename("/none/a", &format!("/none/{n}"));
        }
        assert_eq!(count(), 10);
        assert_eq!(label(), Some("_Undo Rename"));
    }

    /// As XP: what was done to a file deleted for good goes, and all before it, by where it was
    /// last, not by its old name.
    #[test]
    fn deleting_for_good_forgets_what_came_before() {
        rename("/none/a", "/none/a1");
        rename("/none/b", "/none/in/b1");
        rename("/none/c", "/none/c1");
        let delete = |path| did(&Job::Delete, &[file(path)], &[(0, String::new())]);
        delete("/none/other");
        delete("/none/a");
        assert_eq!(count(), 3);
        delete("/none/in");
        assert_eq!(count(), 1);
        delete("/none/c1");
        assert_eq!(label(), None);
    }

    #[test]
    fn emptying_forgets_deletions() {
        rename("/none/a", "/none/a1");
        did(&Job::Recycle, &[file("/none/b")], &[(0, "b".into())]);
        rename("/none/b", "/none/b1");
        assert_eq!(count(), 3);
        emptied(&["/none/b1".into()]);
        assert_eq!(count(), 3);
        emptied(&["/none/b".into()]);
        assert_eq!(count(), 1);
    }

    #[test]
    fn nothing_done_is_not_undone() {
        did(&Job::Copy(file("/none")), &[file("/a")], &[]);
        assert_eq!(label(), None);
        did(&Job::Copy(file("/none")), &[file("/a")], &[(0, "a".into())]);
        assert_eq!(label(), Some("_Undo Copy"));
    }
}
