//! Copying, moving and deleting files as XP's shell does (its SHFileOperation): what it asks on
//! the way, and what it says when it can't.
//!
//! As XP does, it asks about each read-only file moved or deleted, and before replacing what
//! has the same name: Yes to All answers for the rest of that kind, No leaves the file and goes
//! on, Cancel ends it all. A replaced folder keeps what it holds, and its files are replaced
//! without asking. The first error ends it, the files after it left where they are.

use std::fs;
use std::io::{self, Read};
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Instant;

use gtk::prelude::*;
use gtk::{gio, glib};

use crate::file_progress::{Dialog, Kind, PER_FILE, Progress};
use crate::message_box::{self, Answer, Deleted, Details, Question};
use crate::{clock, desktop, recycle_bin, undo};

/// What to do with files, and the folder they go to.
#[derive(Clone)]
pub enum Job {
    /// Copied into their own folder, they're named "Copy of ...", "Copy (2) of ...".
    Copy(gio::File),
    Move(gio::File),
    /// To the Recycle Bin.
    Recycle,
    /// For good.
    Delete,
}

impl Job {
    fn verb(&self) -> &'static str {
        match self {
            Job::Copy(_) => "copy",
            Job::Move(_) => "move",
            Job::Recycle | Job::Delete => "delete",
        }
    }

    fn kind(&self) -> Kind {
        match self {
            Job::Copy(_) => Kind::Copy,
            Job::Move(_) => Kind::Move,
            Job::Recycle => Kind::Recycle,
            Job::Delete => Kind::Delete,
        }
    }
}

/// XP's words for what stops it.
const SAME_NAME: &str = "The source and destination file names are the same.";
const SAME_FOLDER: &str = "The destination folder is the same as the source folder.";
const SUBFOLDER: &str = "The destination folder is a subfolder of the source folder.";
const FOLDER_IN_THE_WAY: &str =
    "A file with the name you specified already exists. Specify a different file name.";
const FILE_IN_THE_WAY: &str = "There is already a file with the same name as the folder name you \
                               specified. Specify a different name.";

/// An error box: its title and text.
#[derive(Debug)]
struct Failure {
    title: &'static str,
    text: String,
}

impl Failure {
    /// "Cannot move NAME: WHY", from the file it's about.
    fn new(verb: &str, name: &str, why: &str) -> Self {
        Failure {
            title: match verb {
                "copy" => "Error Copying File or Folder",
                "move" => "Error Moving File or Folder",
                _ => "Error Deleting File or Folder",
            },
            text: format!("Cannot {verb} {name}: {why}"),
        }
    }

    /// A folder where a file has its name: XP calls it copying even when it's moved.
    fn file_in_the_way(name: &str) -> Self {
        Failure {
            title: "Error Copying File or Folder",
            text: format!("Cannot create or replace {name}: {FILE_IN_THE_WAY}"),
        }
    }

    fn from_error(verb: &str, file: &gio::File, error: &glib::Error) -> Self {
        log!("cannot {verb} {}: {error}", file.uri());
        Failure::new(verb, &base_name(file), &why(error))
    }
}

/// XP's words for a system error, or the system's own where XP has none.
pub fn why(error: &glib::Error) -> String {
    match error.kind::<gio::IOErrorEnum>() {
        Some(gio::IOErrorEnum::PermissionDenied) => {
            "Access is denied.\n\nMake sure the disk is not full or write-protected\nand that the \
             file is not currently in use."
        }
        Some(gio::IOErrorEnum::ReadOnly) => {
            "The disk is write-protected.\n\nRemove the write-protection or use another disk."
        }
        Some(gio::IOErrorEnum::NoSpace) => {
            "There is not enough free disk space.\n\nDelete one or more files to free disk space, \
             and then try again."
        }
        Some(gio::IOErrorEnum::NotFound) => {
            "Cannot find the specified file.\n\nMake sure you specify the correct path and file  \
             name."
        }
        Some(gio::IOErrorEnum::Busy) => {
            "It is being used by another person or program.\n\nClose any programs that might be \
             using the file and try again."
        }
        Some(gio::IOErrorEnum::FilenameTooLong) => {
            "The file name you specified is not valid or too long. \nSpecify a different file name."
        }
        _ => error.message(),
    }
    .to_owned()
}

/// Why a job ends before its last file.
#[derive(Debug)]
enum Stop {
    Cancelled,
    Failed(Failure),
}

/// What the questions show of a file.
struct Found {
    name: String,
    folder: bool,
    /// XP has no word for a read-only folder: it only marks one with its own look.
    read_only: bool,
    details: Details,
}

async fn look(file: &gio::File) -> Result<Found, glib::Error> {
    let info = file
        .query_info_future(
            "standard::*,time::modified,access::can-write",
            gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS,
            glib::Priority::DEFAULT,
        )
        .await?;
    let folder = info.file_type() == gio::FileType::Directory;
    let (name, icon, shortcut) = desktop::shown(file, &info);
    let size = if folder { 0 } else { info.size().max(0) };
    let modified = info
        .modification_date_time()
        .and_then(|utc| utc.to_local().ok())
        .map(|at| format!("\nmodified: {}", clock::long_date_and_time(&at)));
    Ok(Found {
        name,
        folder,
        read_only: info.file_type() == gio::FileType::Regular
            && info.has_attribute("access::can-write")
            && !info.boolean("access::can-write"),
        details: Details {
            icon,
            shortcut,
            text: size_text(size as u64) + &modified.unwrap_or_default(),
        },
    })
}

/// The name a file shows, and whether it's a folder.
pub async fn name_and_folder(file: &gio::File) -> (String, bool) {
    look(file).await.map_or_else(
        |_| (base_name(file), false),
        |found| (found.name, found.folder),
    )
}

/// Whether moving or deleting a file asks about it first.
pub async fn read_only(file: &gio::File) -> bool {
    look(file).await.is_ok_and(|found| found.read_only)
}

/// A size in three digits, the rest cut off, as shlwapi's StrFormatByteSize gives it: from 1000
/// of a unit on, it takes the next.
pub fn size_text(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} bytes");
    }
    const UNITS: [&str; 5] = ["KB", "MB", "GB", "TB", "PB"];
    let (mut unit, mut left) = (0, bytes);
    while left >= 1000 * 1024 && unit + 1 < UNITS.len() {
        left >>= 10;
        unit += 1;
    }
    let (whole, thousandths) = (left / 1024, left % 1024 * 1000 / 1024);
    let unit = UNITS[unit];
    match whole {
        0..10 => format!("{whole}.{:02} {unit}", thousandths / 10),
        10..100 => format!("{whole}.{} {unit}", thousandths / 100),
        _ => format!("{whole} {unit}"),
    }
}

/// Do `job` to `files`, in their order, asking and explaining in boxes over `owner`, and showing
/// how far it is once it's a second since `started`: before the question that led to it, if one
/// did. Gives those done, by their index, and their names in the folder they went to. Undo can
/// undo it.
pub async fn run(
    owner: &gtk::Window,
    files: Vec<gio::File>,
    job: Job,
    started: Instant,
) -> Vec<(usize, String)> {
    let done = perform(owner, files.clone(), job.clone(), started).await;
    undo::did(&job, &files, &done);
    done
}

/// `run`, but not for Undo to undo: what Undo itself does.
pub async fn perform(
    owner: &gtk::Window,
    files: Vec<gio::File>,
    job: Job,
    started: Instant,
) -> Vec<(usize, String)> {
    let progress = Arc::new(Progress::default());
    let dialog = Dialog::new(owner, job.kind(), progress.clone(), started);
    let count = files.len();
    let weights = {
        let (files, job, progress) = (files.clone(), job.clone(), progress.clone());
        gio::spawn_blocking(move || -> Vec<u64> {
            files.iter().map(|f| weight(f, &job, &progress)).collect()
        })
        .await
        .unwrap_or_else(|_| vec![PER_FILE; count])
    };
    progress.total.store(weights.iter().sum(), Relaxed);
    let mut running = Running {
        dialog,
        progress: progress.clone(),
        several: files.len() > 1,
        job,
        read_only: false,
        replace_files: false,
        replace_folders: false,
    };
    let mut done = Vec::new();
    let mut before = 0;
    for (i, (file, weight)) in files.iter().zip(weights).enumerate() {
        if progress.cancel.is_cancelled() {
            break;
        }
        let one = running.one(file).await;
        // Whatever of it was left out or already there.
        before += weight;
        progress.done.store(before, Relaxed);
        match one {
            Ok(name) => done.extend(name.map(|name| (i, name))),
            Err(Stop::Cancelled) => break,
            Err(Stop::Failed(failure)) => {
                running
                    .dialog
                    .over(async |owner| {
                        message_box::file_error_shown(owner, failure.title, &failure.text).await;
                    })
                    .await;
                break;
            }
        }
    }
    done
}

struct Running {
    dialog: Dialog,
    progress: Arc<Progress>,
    several: bool,
    job: Job,
    /// Whether Yes to All was the answer to each kind of question.
    read_only: bool,
    replace_files: bool,
    replace_folders: bool,
}

impl Running {
    /// Whether to go on with a file: Yes or No.
    async fn ask(
        &mut self,
        question: Question<'_>,
        all: fn(&mut Self) -> &mut bool,
    ) -> Result<bool, Stop> {
        if *all(self) {
            return Ok(true);
        }
        let several = self.several;
        let ask = async |owner: &gtk::Window| message_box::ask(owner, question, several).await;
        match self.dialog.over(ask).await {
            Answer::Yes => Ok(true),
            Answer::YesToAll => {
                *all(self) = true;
                Ok(true)
            }
            Answer::No => Ok(false),
            Answer::Cancel => Err(Stop::Cancelled),
        }
    }

    /// Do the job to one file, and give its new name; None if the user said to leave it.
    async fn one(&mut self, file: &gio::File) -> Result<Option<String>, Stop> {
        let verb = self.job.verb();
        self.progress.come_to(
            file,
            match &self.job {
                Job::Copy(dir) | Job::Move(dir) => Some(dir),
                Job::Recycle | Job::Delete => None,
            },
        );
        let found = look(file)
            .await
            .map_err(|e| Stop::Failed(Failure::from_error(verb, file, &e)))?;
        let name = found.name.as_str();
        match self.job.clone() {
            Job::Copy(dir) => self.place(file, &found, dir, true).await,
            Job::Move(dir) => self.place(file, &found, dir, false).await,
            job => {
                let bin = matches!(job, Job::Recycle).then(recycle_bin::icon);
                let what = Deleted::ReadOnly { name };
                if found.read_only
                    && !self
                        .ask(Question::Delete { what, bin }, |s| &mut s.read_only)
                        .await?
                {
                    return Ok(None);
                }
                let gone = match job {
                    Job::Recycle => file
                        .trash_future(glib::Priority::DEFAULT)
                        .await
                        .map_err(|e| Stop::Failed(Failure::from_error(verb, file, &e))),
                    _ => self.blocking(file, verb, delete_tree).await,
                };
                gone?;
                Ok(Some(base_name(file)))
            }
        }
    }

    /// Copy or move a file into the folder `dir`.
    async fn place(
        &mut self,
        file: &gio::File,
        found: &Found,
        dir: gio::File,
        copy: bool,
    ) -> Result<Option<String>, Stop> {
        let verb = self.job.verb();
        let name = found.name.as_str();
        let fail = |why| Err(Stop::Failed(Failure::new(verb, name, why)));
        // Through symbolic links, or a folder could be copied into itself without end.
        let (from, dir) = (real_entry(file), real(&dir));
        let mut key = base_name(file);
        if found.folder && from.equal(&dir) {
            return fail(SAME_FOLDER);
        }
        if found.folder && dir.has_prefix(&from) {
            return fail(SUBFOLDER);
        }
        if from.parent().is_some_and(|p| p.equal(&dir)) {
            if !copy {
                return fail(if found.folder { SAME_FOLDER } else { SAME_NAME });
            }
            key = copy_name(&dir, &key);
        }
        if !copy
            && found.read_only
            && !self
                .ask(Question::Move { name }, |s| &mut s.read_only)
                .await?
        {
            return Ok(None);
        }
        let to = dir.child(&key);
        match look(&to).await {
            Ok(there) if found.folder && there.folder => {
                let question = Question::ReplaceFolder { name };
                if !self.ask(question, |s| &mut s.replace_folders).await? {
                    return Ok(None);
                }
            }
            Ok(_) if found.folder => return Err(Stop::Failed(Failure::file_in_the_way(name))),
            Ok(there) => {
                let question = Question::ReplaceFile {
                    name,
                    read_only: there.read_only,
                    old: &there.details,
                    new: &found.details,
                };
                if !self.ask(question, |s| &mut s.replace_files).await? {
                    return Ok(None);
                }
                if there.folder {
                    return fail(FOLDER_IN_THE_WAY);
                }
            }
            Err(e) if e.matches(gio::IOErrorEnum::NotFound) => {}
            Err(e) => return Err(Stop::Failed(Failure::from_error(verb, &to, &e))),
        }
        self.blocking(file, verb, move |file, verb, progress| {
            transfer(file, &to, verb, copy, progress)
        })
        .await?;
        Ok(Some(key))
    }

    /// Run what blocks on `file` in a thread.
    async fn blocking(
        &self,
        file: &gio::File,
        verb: &'static str,
        work: impl FnOnce(&gio::File, &'static str, &Progress) -> Result<(), Stop> + Send + 'static,
    ) -> Result<(), Stop> {
        let (file, progress) = (file.clone(), self.progress.clone());
        let name = base_name(&file);
        gio::spawn_blocking(move || work(&file, verb, &progress))
            .await
            .unwrap_or_else(|_| {
                let why = "An unknown error has occurred.";
                Err(Stop::Failed(Failure::new(verb, &name, why)))
            })
    }
}

/// How much of the progress bar a file takes: its bytes and all it holds if they're to be
/// copied, a deleted folder by its files, and what's only renamed or recycled as one file.
fn weight(file: &gio::File, job: &Job, progress: &Progress) -> u64 {
    let bytes = match job {
        Job::Copy(_) => true,
        Job::Move(dir) if other_drive(file, dir) => true,
        Job::Delete => false,
        Job::Move(_) | Job::Recycle => return PER_FILE,
    };
    tree_weight(file, bytes, progress)
}

fn tree_weight(file: &gio::File, bytes: bool, progress: &Progress) -> u64 {
    // What can't be read, the job itself comes upon.
    let Ok(info) = file.query_info("standard::type,standard::size", NOFOLLOW, NONE) else {
        return PER_FILE;
    };
    if progress.cancel.is_cancelled() {
        return PER_FILE;
    }
    if info.file_type() == gio::FileType::Directory {
        let children = children(file).unwrap_or_default();
        let held = |child| tree_weight(child, bytes, progress);
        return PER_FILE + children.iter().map(held).sum::<u64>();
    }
    PER_FILE + if bytes { info.size().max(0) as u64 } else { 0 }
}

const NONE: Option<&gio::Cancellable> = None;
const NOFOLLOW: gio::FileQueryInfoFlags = gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS;

pub fn base_name(file: &gio::File) -> String {
    file.basename()
        .map_or_else(|| file.uri().into(), |b| b.to_string_lossy().into_owned())
}

/// A folder without symbolic links in its path, if it's a local one.
pub fn real(dir: &gio::File) -> gio::File {
    dir.path()
        .and_then(|p| p.canonicalize().ok())
        .map_or_else(|| dir.clone(), gio::File::for_path)
}

/// A file, itself perhaps a link, without links in its folder's path.
pub fn real_entry(file: &gio::File) -> gio::File {
    match (file.parent(), file.basename()) {
        (Some(parent), Some(name)) => real(&parent).child(name),
        _ => file.clone(),
    }
}

/// XP's name for a copy in the same folder: the first free one.
fn copy_name(dir: &gio::File, name: &str) -> String {
    let free = |n: &String| dir.child(n).query_file_type(NOFOLLOW, NONE) == gio::FileType::Unknown;
    (1..)
        .map(|n| match n {
            1 => format!("Copy of {name}"),
            n => format!("Copy ({n}) of {name}"),
        })
        .find(free)
        .expect("a free name")
}

fn children(dir: &gio::File) -> Result<Vec<gio::File>, glib::Error> {
    dir.enumerate_children("standard::name", NOFOLLOW, NONE)?
        .map(|info| Ok(dir.child(info?.name())))
        .collect()
}

/// Copy or move a file, or a folder and all it holds, to `to`, keeping times and permissions,
/// replacing files there and adding to folders there.
fn transfer(
    from: &gio::File,
    to: &gio::File,
    verb: &'static str,
    copy: bool,
    progress: &Progress,
) -> Result<(), Stop> {
    let failed = |e: glib::Error| stop(verb, from, &e);
    if progress.cancel.is_cancelled() {
        return Err(Stop::Cancelled);
    }
    progress.come_to(from, to.parent().as_ref());
    let there = to.query_file_type(NOFOLLOW, NONE);
    if from.query_file_type(NOFOLLOW, NONE) != gio::FileType::Directory {
        if there == gio::FileType::Directory {
            let failure = Failure::new(verb, &base_name(from), FOLDER_IN_THE_WAY);
            return Err(Stop::Failed(failure));
        }
        let flags = gio::FileCopyFlags::NOFOLLOW_SYMLINKS | gio::FileCopyFlags::OVERWRITE;
        let cancel = Some(&progress.cancel);
        if !copy {
            let flags = flags | gio::FileCopyFlags::NO_FALLBACK_FOR_MOVE;
            match from.move_(to, flags, cancel, None) {
                // Onto another drive.
                Err(e) if e.matches(gio::IOErrorEnum::NotSupported) => {}
                moved => {
                    progress.done.fetch_add(PER_FILE, Relaxed);
                    return moved.map_err(failed);
                }
            }
        }
        copy_file(from, to, flags, progress).map_err(failed)?;
        if !copy {
            from.delete(NONE).map_err(failed)?;
        }
        progress.done.fetch_add(PER_FILE, Relaxed);
        return Ok(());
    }
    let fresh = match there {
        gio::FileType::Directory => false,
        gio::FileType::Unknown => true,
        _ => return Err(Stop::Failed(Failure::file_in_the_way(&base_name(from)))),
    };
    if fresh && !copy {
        match from.move_(to, gio::FileCopyFlags::NOFOLLOW_SYMLINKS, NONE, None) {
            // A folder can't be renamed onto another drive.
            Err(e) if e.matches(gio::IOErrorEnum::WouldRecurse) => {}
            moved => return moved.map_err(failed),
        }
    }
    if fresh {
        to.make_directory(NONE).map_err(failed)?;
    }
    progress.done.fetch_add(PER_FILE, Relaxed);
    for child in children(from).map_err(failed)? {
        let to = to.child(child.basename().expect("a child has a name"));
        transfer(&child, &to, verb, copy, progress)?;
    }
    if fresh {
        // Its times last, as copying into it changed them.
        let _ = keep_attributes(from, to);
    }
    if !copy {
        from.delete(NONE).map_err(failed)?;
    }
    Ok(())
}

/// Give `to` the times, permissions and extended attributes of `from`, its ACL and security label
/// (xattr-sys) among them. What can't be set is left out, and the rest still set. Not GIO's
/// copy_attributes: for a file on another drive it asks gvfs's metadata service, which can take a
/// minute a file.
fn keep_attributes(from: &gio::File, to: &gio::File) -> Result<(), glib::Error> {
    let info = from.query_info(
        "time::modified,time::modified-usec,time::access,time::access-usec,unix::mode,xattr::*,\
         xattr-sys::*",
        gio::FileQueryInfoFlags::NONE,
        NONE,
    )?;
    to.set_attributes_from_info(&info, NOFOLLOW, NONE)
}

/// Copy a file, but no folder, over what's at `to`. Cancelled, it leaves that as it was.
///
/// A local file goes in pieces: GIO asks the kernel for up to 2 GB at once, which says nothing
/// of how far it is and can't be cancelled.
fn copy_file(
    from: &gio::File,
    to: &gio::File,
    flags: gio::FileCopyFlags,
    progress: &Progress,
) -> Result<(), glib::Error> {
    const PIECE: u64 = 4 << 20;
    let regular = from.query_file_type(NOFOLLOW, NONE) == gio::FileType::Regular;
    let (source, target) = match (from.path(), to.path()) {
        (Some(source), Some(target)) if regular => (source, target),
        _ => {
            let flags = flags | gio::FileCopyFlags::ALL_METADATA;
            return from.copy(to, flags, Some(&progress.cancel), None);
        }
    };
    let failed = |e: io::Error| match e.raw_os_error() {
        Some(errno) => glib::Error::new(gio::io_error_from_errno(errno), &e.to_string()),
        None => glib::Error::new(gio::IOErrorEnum::Failed, &e.to_string()),
    };
    let source = fs::File::open(source).map_err(failed)?;
    // Beside the target until it's whole, under a name the desktop doesn't show.
    let part = target.with_file_name(format!(".winxp-copy-{}", glib::uuid_string_random()));
    let written = (|| {
        let mut out = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&part)
            .map_err(failed)?;
        loop {
            if progress.cancel.is_cancelled() {
                return Err(glib::Error::new(gio::IOErrorEnum::Cancelled, "Cancelled"));
            }
            // The kernel's own copying (copy_file_range), or sharing of blocks, where it can.
            let copied = io::copy(&mut (&source).take(PIECE), &mut out).map_err(failed)?;
            if copied == 0 {
                break;
            }
            progress.done.fetch_add(copied, Relaxed);
        }
        drop(out);
        // It sets what can be set, and says so of the rest, as where a drive has no permissions.
        let _ = keep_attributes(from, &gio::File::for_path(&part));
        fs::rename(&part, &target).map_err(failed)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&part);
    }
    written
}

/// Delete a file, or a folder and all it holds, for good. Links go, not what they lead to.
fn delete_tree(file: &gio::File, verb: &'static str, progress: &Progress) -> Result<(), Stop> {
    let failed = |e: glib::Error| stop(verb, file, &e);
    if progress.cancel.is_cancelled() {
        return Err(Stop::Cancelled);
    }
    progress.come_to(file, None);
    if file.query_file_type(NOFOLLOW, NONE) == gio::FileType::Directory {
        for child in children(file).map_err(failed)? {
            delete_tree(&child, verb, progress)?;
        }
    }
    file.delete(NONE).map_err(failed)?;
    progress.done.fetch_add(PER_FILE, Relaxed);
    Ok(())
}

/// An item of the Recycle Bin.
#[derive(Clone)]
pub struct Recycled {
    /// In `trash:///`.
    pub item: gio::File,
    /// Where the trash keeps it, if it's a folder.
    pub folder: Option<gio::File>,
    /// Where it was.
    pub was: Option<PathBuf>,
}

/// Delete the Recycle Bin's items for good, as `run` does a job. One thread does them all, and
/// asks gvfs nothing more of each: with a thousand items, every question adds up. Gives how many
/// are gone, the first ones.
pub async fn empty(owner: &gtk::Window, items: Vec<Recycled>, started: Instant) -> usize {
    let progress = Arc::new(Progress::default());
    let dialog = Dialog::new(owner, Kind::Empty, progress.clone(), started);
    let emptied = gio::spawn_blocking(move || {
        let mut gone = 0;
        let ended = expunge(&items, &progress, &mut gone);
        (gone, ended)
    });
    let (gone, ended) = emptied.await.unwrap_or((0, Ok(())));
    if let Err(Stop::Failed(failure)) = ended {
        dialog
            .over(async |owner| {
                message_box::file_error_shown(owner, failure.title, &failure.text).await;
            })
            .await;
    }
    gone
}

/// gvfs deletes items whole, saying nothing of how far it is, so what a folder holds goes first,
/// from where it's kept. What can't go that way, as from a read-only folder, is left to gvfs,
/// which can. Counts in `gone` those deleted.
fn expunge(items: &[Recycled], progress: &Progress, gone: &mut usize) -> Result<(), Stop> {
    let weights: Vec<u64> = items
        .iter()
        .map(|item| {
            let folder = item.folder.as_ref();
            folder.map_or(PER_FILE, |folder| tree_weight(folder, false, progress))
        })
        .collect();
    progress.total.store(weights.iter().sum(), Relaxed);
    let mut before = 0;
    for (Recycled { item, folder, .. }, weight) in items.iter().zip(weights) {
        let held = folder.as_ref().and_then(|folder| children(folder).ok());
        for child in held.unwrap_or_default() {
            if let Err(Stop::Cancelled) = delete_tree(&child, "delete", progress) {
                return Err(Stop::Cancelled);
            }
        }
        if progress.cancel.is_cancelled() {
            return Err(Stop::Cancelled);
        }
        item.delete(NONE).map_err(|e| stop("delete", item, &e))?;
        *gone += 1;
        // Whatever gvfs did of it too.
        before += weight;
        progress.done.store(before, Relaxed);
    }
    Ok(())
}

/// What an error on `file` does to the job.
fn stop(verb: &'static str, file: &gio::File, error: &glib::Error) -> Stop {
    if error.matches(gio::IOErrorEnum::Cancelled) {
        Stop::Cancelled
    } else {
        Stop::Failed(Failure::from_error(verb, file, error))
    }
}

/// Whether a file and a folder are on different drives, so that dropping copies, as in XP.
pub fn other_drive(file: &gio::File, dir: &gio::File) -> bool {
    let drive = |file: &gio::File, flags| {
        file.query_info("id::filesystem", flags, NONE)
            .ok()
            .and_then(|info| info.attribute_string("id::filesystem"))
    };
    match (
        drive(file, NOFOLLOW),
        drive(dir, gio::FileQueryInfoFlags::NONE),
    ) {
        (Some(a), Some(b)) => a != b,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    /// Sizes XP showed, and shlwapi's rule at the units' ends.
    #[test]
    fn sizes_are_xps() {
        for (bytes, text) in [
            (0, "0 bytes"),
            (734, "734 bytes"),
            (1023, "1023 bytes"),
            (1024, "1.00 KB"),
            (3683, "3.59 KB"),
            (1_010_000, "986 KB"),
            (1000 * 1024, "0.97 MB"),
            (12_345_678, "11.7 MB"),
        ] {
            assert_eq!(size_text(bytes), text);
        }
    }

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("winxp-{name}-{}", std::process::id()));
            fs::create_dir_all(&dir).unwrap();
            Scratch(dir)
        }
        fn write(&self, path: &str, text: &str) {
            let path = self.0.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        fn read(&self, path: &str) -> Option<String> {
            fs::read_to_string(self.0.join(path)).ok()
        }
        fn file(&self, path: impl AsRef<Path>) -> gio::File {
            gio::File::for_path(self.0.join(path))
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn folders_merge() {
        for copy in [true, false] {
            let s = Scratch::new(if copy { "copy" } else { "move" });
            s.write("c/a", "new");
            s.write("c/deep/y", "y");
            s.write("to/c/a", "old");
            s.write("to/c/z", "z");
            let progress = Progress::default();
            let done = transfer(&s.file("c"), &s.file("to/c"), "move", copy, &progress);
            assert!(done.is_ok(), "{done:?}");
            assert_eq!(s.read("to/c/a").as_deref(), Some("new"));
            assert_eq!(s.read("to/c/deep/y").as_deref(), Some("y"));
            assert_eq!(s.read("to/c/z").as_deref(), Some("z"));
            assert_eq!(s.0.join("c").exists(), copy);
        }
    }

    #[test]
    fn files_and_folders_dont_replace_each_other() {
        let s = Scratch::new("kinds");
        s.write("q", "file");
        s.write("to/q/kept", "kept");
        s.write("r/kept", "kept");
        s.write("to/r", "file");
        let error = |from, to| {
            let progress = Progress::default();
            match transfer(&s.file(from), &s.file(to), "move", false, &progress) {
                Err(Stop::Failed(failure)) => failure,
                other => panic!("{other:?}"),
            }
        };
        let failure = error("q", "to/q");
        assert_eq!(failure.text, format!("Cannot move q: {FOLDER_IN_THE_WAY}"));
        assert_eq!(error("r", "to/r").title, "Error Copying File or Folder");
        assert_eq!(s.read("q").as_deref(), Some("file"));
        assert_eq!(s.read("to/q/kept").as_deref(), Some("kept"));
        assert_eq!(s.read("r/kept").as_deref(), Some("kept"));
        assert_eq!(s.read("to/r").as_deref(), Some("file"));
    }

    /// The bar ends full: what a tree is said to weigh is what copying it counts.
    #[test]
    fn copying_counts_the_whole_weight() {
        let s = Scratch::new("weight");
        s.write("c/a", "12345");
        s.write("c/deep/y", "123");
        let progress = Progress::default();
        let weight = weight(&s.file("c"), &Job::Copy(s.file("")), &progress);
        assert_eq!(weight, 4 * PER_FILE + 8);
        assert!(transfer(&s.file("c"), &s.file("d"), "copy", true, &progress).is_ok());
        assert_eq!(progress.done.load(Relaxed), weight);
    }

    /// A copy has its file's time and permissions, and leaves nothing else beside it.
    #[test]
    fn copies_keep_times_and_permissions() {
        let s = Scratch::new("attributes");
        s.write("a", "a");
        let (a, b) = (s.0.join("a"), s.0.join("b"));
        let then = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_208_174_400);
        fs::File::options()
            .write(true)
            .open(&a)
            .unwrap()
            .set_modified(then)
            .unwrap();
        fs::set_permissions(&a, fs::Permissions::from_mode(0o555)).unwrap();
        let progress = Progress::default();
        assert!(transfer(&s.file("a"), &s.file("b"), "copy", true, &progress).is_ok());
        let copied = fs::metadata(&b).unwrap();
        assert_eq!(copied.modified().unwrap(), then);
        assert_eq!(copied.permissions().mode() & 0o777, 0o555);
        assert_eq!(fs::read_dir(&s.0).unwrap().count(), 2);
    }

    /// Files and folders keep their ACLs.
    #[test]
    fn copies_keep_acls() {
        const ACL: &str = "xattr-sys::system.posix_acl_access";
        let s = Scratch::new("acl");
        s.write("c/a", "a");
        // As the kernel stores it: version 2, then each entry's kind, permissions and ID. The
        // owner rwx, user 12345 r-x, the group r-x, the mask r-x, others nothing.
        let mut acl = 2u32.to_le_bytes().to_vec();
        for (kind, permissions, id) in [
            (0x01u16, 7u16, u32::MAX),
            (0x02, 5, 12345),
            (0x04, 5, u32::MAX),
            (0x10, 5, u32::MAX),
            (0x20, 0, u32::MAX),
        ] {
            acl.extend(kind.to_le_bytes());
            acl.extend(permissions.to_le_bytes());
            acl.extend(id.to_le_bytes());
        }
        // GIO escapes bytes that aren't text.
        let escaped: String = acl.iter().map(|b| format!("\\x{b:02x}")).collect();
        let read = |path: &str| {
            let info = s.file(path).query_info(ACL, NOFOLLOW, NONE).unwrap();
            info.attribute_string(ACL)
        };
        for path in ["c", "c/a"] {
            s.file(path)
                .set_attribute_string(ACL, &escaped, NOFOLLOW, NONE)
                .expect("a temporary folder that takes ACLs");
            assert!(read(path).is_some());
        }
        let progress = Progress::default();
        assert!(transfer(&s.file("c"), &s.file("d"), "copy", true, &progress).is_ok());
        assert_eq!(read("d"), read("c"));
        assert_eq!(read("d/a"), read("c/a"));
    }

    /// Cancelled partway, a file leaves nothing where it was going, and one there stays.
    #[test]
    fn cancelling_leaves_no_part() {
        let s = Scratch::new("cancel");
        s.write("big", &"x".repeat(64 << 20));
        s.write("old", "old");
        for to in ["new", "old"] {
            let progress = Arc::new(Progress::default());
            let copying = {
                let (from, to, progress) = (s.file("big"), s.file(to), progress.clone());
                std::thread::spawn(move || transfer(&from, &to, "copy", true, &progress))
            };
            while progress.done.load(Relaxed) == 0 && !copying.is_finished() {
                std::hint::spin_loop();
            }
            progress.cancel.cancel();
            // On a fast disk it may have been done by then.
            if copying.join().unwrap().is_err() {
                assert_eq!(fs::read_dir(&s.0).unwrap().count(), 2);
                assert_eq!(s.read("old").as_deref(), Some("old"));
            }
            let _ = fs::remove_file(s.0.join("new"));
        }
    }

    #[test]
    fn deleting_leaves_what_links_lead_to() {
        let s = Scratch::new("links");
        s.write("kept/file", "kept");
        s.write("gone/file", "gone");
        std::os::unix::fs::symlink(s.0.join("kept"), s.0.join("gone/link")).unwrap();
        let progress = Progress::default();
        assert!(delete_tree(&s.file("gone"), "delete", &progress).is_ok());
        assert_eq!(progress.done.load(Relaxed), 3 * PER_FILE);
        assert!(!s.0.join("gone").exists());
        assert_eq!(s.read("kept/file").as_deref(), Some("kept"));
    }

    #[test]
    fn links_dont_hide_a_folder_from_itself() {
        let s = Scratch::new("itself");
        s.write("a/b/file", "");
        std::os::unix::fs::symlink(s.0.join("a/b"), s.0.join("link")).unwrap();
        assert!(real(&s.file("link")).has_prefix(&real_entry(&s.file("a"))));
    }

    #[test]
    fn copies_are_named_as_xps() {
        let s = Scratch::new("names");
        let dir = s.file("");
        assert_eq!(copy_name(&dir, "a"), "Copy of a");
        s.write("Copy of a", "");
        assert_eq!(copy_name(&dir, "a"), "Copy (2) of a");
    }
}
