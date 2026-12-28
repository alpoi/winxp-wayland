//! Copying, moving and deleting files as XP's shell does (its SHFileOperation): what it asks on
//! the way, and what it says when it can't.
//!
//! As XP does, it asks about each read-only file moved or deleted, and before replacing what
//! has the same name: Yes to All answers for the rest of that kind, No leaves the file and goes
//! on, Cancel ends it all. A replaced folder keeps what it holds, and its files are replaced
//! without asking. The first error ends it, the files after it left where they are.

use gtk::prelude::*;
use gtk::{gio, glib};

use crate::message_box::{self, Answer, Deleted, Details, Question};
use crate::{clock, desktop};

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
fn why(error: &glib::Error) -> String {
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
            "standard::name,standard::display-name,standard::type,standard::icon,standard::size,\
             time::modified,access::can-write",
            gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS,
            glib::Priority::DEFAULT,
        )
        .await?;
    let folder = info.file_type() == gio::FileType::Directory;
    let launcher = desktop::launcher(file, &info);
    let icon = match &launcher {
        Some(app) => desktop::launcher_icon(app),
        None => desktop::file_icon(info.icon().unwrap_or_else(|| desktop::themed("unknown"))),
    };
    let size = if folder { 0 } else { info.size().max(0) };
    let modified = info
        .modification_date_time()
        .and_then(|utc| utc.to_local().ok())
        .map(|at| format!("\nmodified: {}", clock::long_date_and_time(&at)));
    Ok(Found {
        name: launcher
            .map_or_else(|| info.display_name(), |app| app.name())
            .into(),
        folder,
        read_only: info.file_type() == gio::FileType::Regular
            && info.has_attribute("access::can-write")
            && !info.boolean("access::can-write"),
        details: Details {
            icon,
            text: size_text(size as u64) + &modified.unwrap_or_default(),
        },
    })
}

/// Whether moving or deleting a file asks about it first.
pub async fn read_only(file: &gio::File) -> bool {
    look(file).await.is_ok_and(|found| found.read_only)
}

/// A size in three digits, the rest cut off, as shlwapi's StrFormatByteSize gives it: from 1000
/// of a unit on, it takes the next.
fn size_text(bytes: u64) -> String {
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

/// Do `job` to `files`, in their order, asking and explaining in boxes over `owner`. Gives the
/// names of those done, as they are in the folder they went to.
pub async fn run(owner: &gtk::Window, files: Vec<gio::File>, job: Job) -> Vec<String> {
    let mut running = Running {
        owner,
        several: files.len() > 1,
        job,
        read_only: false,
        replace_files: false,
        replace_folders: false,
    };
    let mut done = Vec::new();
    for file in &files {
        match running.one(file).await {
            Ok(name) => done.extend(name),
            Err(Stop::Cancelled) => break,
            Err(Stop::Failed(failure)) => {
                message_box::file_error_shown(owner, failure.title, &failure.text).await;
                break;
            }
        }
    }
    done
}

struct Running<'a> {
    owner: &'a gtk::Window,
    several: bool,
    job: Job,
    /// Whether Yes to All was the answer to each kind of question.
    read_only: bool,
    replace_files: bool,
    replace_folders: bool,
}

impl Running<'_> {
    /// Whether to go on with a file: Yes or No.
    async fn ask(
        &mut self,
        question: Question<'_>,
        all: fn(&mut Self) -> &mut bool,
    ) -> Result<bool, Stop> {
        if *all(self) {
            return Ok(true);
        }
        match message_box::ask(self.owner, question, self.several).await {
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
        let found = look(file)
            .await
            .map_err(|e| Stop::Failed(Failure::from_error(verb, file, &e)))?;
        let name = found.name.as_str();
        match self.job.clone() {
            Job::Copy(dir) => self.place(file, &found, dir, true).await,
            Job::Move(dir) => self.place(file, &found, dir, false).await,
            job => {
                let bin = matches!(job, Job::Recycle).then(desktop::bin_icon);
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
                        .map_err(|e| Failure::from_error(verb, file, &e)),
                    _ => blocking(file, verb, delete_tree).await,
                };
                gone.map_err(Stop::Failed)?;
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
        blocking(file, verb, move |file, verb| {
            transfer(file, &to, verb, copy)
        })
        .await
        .map_err(Stop::Failed)?;
        Ok(Some(key))
    }
}

/// Run what blocks on `file` in a thread.
async fn blocking(
    file: &gio::File,
    verb: &'static str,
    work: impl FnOnce(&gio::File, &'static str) -> Result<(), Failure> + Send + 'static,
) -> Result<(), Failure> {
    let file = file.clone();
    let name = base_name(&file);
    gio::spawn_blocking(move || work(&file, verb))
        .await
        .unwrap_or_else(|_| Err(Failure::new(verb, &name, "An unknown error has occurred.")))
}

const NONE: Option<&gio::Cancellable> = None;
const NOFOLLOW: gio::FileQueryInfoFlags = gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS;

fn base_name(file: &gio::File) -> String {
    file.basename()
        .map_or_else(|| file.uri().into(), |b| b.to_string_lossy().into_owned())
}

/// A folder without symbolic links in its path, if it's a local one.
fn real(dir: &gio::File) -> gio::File {
    dir.path()
        .and_then(|p| p.canonicalize().ok())
        .map_or_else(|| dir.clone(), gio::File::for_path)
}

/// A file, itself perhaps a link, without links in its folder's path.
fn real_entry(file: &gio::File) -> gio::File {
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
) -> Result<(), Failure> {
    let failed = |e: glib::Error| Failure::from_error(verb, from, &e);
    let there = to.query_file_type(NOFOLLOW, NONE);
    if from.query_file_type(NOFOLLOW, NONE) != gio::FileType::Directory {
        if there == gio::FileType::Directory {
            return Err(Failure::new(verb, &base_name(from), FOLDER_IN_THE_WAY));
        }
        let flags = gio::FileCopyFlags::NOFOLLOW_SYMLINKS | gio::FileCopyFlags::OVERWRITE;
        return if copy {
            from.copy(to, flags | gio::FileCopyFlags::ALL_METADATA, NONE, None)
        } else {
            from.move_(to, flags, NONE, None)
        }
        .map_err(failed);
    }
    let fresh = match there {
        gio::FileType::Directory => false,
        gio::FileType::Unknown => true,
        _ => return Err(Failure::file_in_the_way(&base_name(from))),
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
    for child in children(from).map_err(failed)? {
        let to = to.child(child.basename().expect("a child has a name"));
        transfer(&child, &to, verb, copy)?;
    }
    if fresh {
        // Its times last, as copying into it changed them.
        from.query_info(
            "time::modified,time::modified-usec,time::access,time::access-usec,unix::mode",
            gio::FileQueryInfoFlags::NONE,
            NONE,
        )
        .and_then(|info| to.set_attributes_from_info(&info, NOFOLLOW, NONE))
        .map_err(failed)?;
    }
    if !copy {
        from.delete(NONE).map_err(failed)?;
    }
    Ok(())
}

/// Delete a file, or a folder and all it holds, for good. Links go, not what they lead to.
fn delete_tree(file: &gio::File, verb: &'static str) -> Result<(), Failure> {
    let failed = |e: glib::Error| Failure::from_error(verb, file, &e);
    if file.query_file_type(NOFOLLOW, NONE) == gio::FileType::Directory {
        for child in children(file).map_err(failed)? {
            delete_tree(&child, verb)?;
        }
    }
    file.delete(NONE).map_err(failed)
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
    use std::fs;
    use std::path::{Path, PathBuf};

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
            let done = transfer(&s.file("c"), &s.file("to/c"), "move", copy);
            assert!(done.is_ok());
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
        let error = transfer(&s.file("q"), &s.file("to/q"), "move", false).unwrap_err();
        assert_eq!(error.text, format!("Cannot move q: {FOLDER_IN_THE_WAY}"));
        let error = transfer(&s.file("r"), &s.file("to/r"), "move", false).unwrap_err();
        assert_eq!(error.title, "Error Copying File or Folder");
        assert_eq!(s.read("q").as_deref(), Some("file"));
        assert_eq!(s.read("to/q/kept").as_deref(), Some("kept"));
        assert_eq!(s.read("r/kept").as_deref(), Some("kept"));
        assert_eq!(s.read("to/r").as_deref(), Some("file"));
    }

    #[test]
    fn deleting_leaves_what_links_lead_to() {
        let s = Scratch::new("links");
        s.write("kept/file", "kept");
        s.write("gone/file", "gone");
        std::os::unix::fs::symlink(s.0.join("kept"), s.0.join("gone/link")).unwrap();
        assert!(delete_tree(&s.file("gone"), "delete").is_ok());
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
