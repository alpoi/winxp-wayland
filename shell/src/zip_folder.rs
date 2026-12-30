//! XP's Compressed (zipped) Folders (zipfldr.dll), as Send To uses them: files go into a ZIP file
//! beside them, named after the first, which is made if it isn't there.
//!
//! As in XP, each file or folder sent is a job of its own: the bar starts again, and one that
//! can't be added is told of and left out. The bar counts files, the one it's at included. The
//! boxes hold up nothing but the dialog, if that's open. The ZIP file is written beside the old
//! one, and takes its place whole.

use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Seek, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::{Instant, UNIX_EPOCH};

use gtk::prelude::*;
use gtk::{gio, glib};
use zip::result::ZipError;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipArchive, ZipWriter};

use crate::file_progress::{Dialog, Kind, Progress};
use crate::message_box::{self, Answer};

const ERROR: &str = "Compressed (zipped) Folders Error";

/// Why a file isn't added, or none is.
#[derive(Debug, PartialEq)]
enum Failure {
    /// It's the ZIP file.
    Itself,
    /// The ZIP file has a folder of this name.
    FolderThere(String),
    EmptyFolder(PathBuf),
    Unreadable,
    Corrupted,
    CannotCreate,
    NoSpace,
    Unwritten,
    Cancelled,
}

impl Failure {
    /// Of writing to the ZIP file.
    fn writing(error: &io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => Failure::NoSpace,
            _ => Failure::Unwritten,
        }
    }

    fn zipping(error: ZipError) -> Self {
        match error {
            ZipError::Io(e) => Failure::writing(&e),
            _ => Failure::Unwritten,
        }
    }

    /// The box's title and text, and whether it's a warning.
    fn message(&self) -> (&'static str, String, bool) {
        let text = match self {
            Failure::Itself => {
                let text = "Cannot copy a Compressed (zipped) Folder onto itself.";
                return (ERROR, text.into(), true);
            }
            Failure::FolderThere(name) => {
                let text = format!(
                    "This folder already contains a folder named '{name}'.\nRename the folder \
                     '{name}' to a unique name and then\nperform the operation again."
                );
                return ("Unable to move or copy folder", text, true);
            }
            Failure::EmptyFolder(path) => {
                let text = format!(
                    "The specified directory {} is empty, so Compressed (zipped) Folders cannot \
                     add it to the archive.",
                    path.display()
                );
                return (ERROR, text, false);
            }
            Failure::Unreadable => "File not found or no read permission.",
            Failure::Corrupted => "The Compressed (zipped) Folder is invalid or corrupted.",
            Failure::CannotCreate => "Cannot create output file.",
            Failure::NoSpace => "There is not enough space on the drive to perform this operation.",
            Failure::Unwritten => "An error occurred while writing to the ZIP file.",
            Failure::Cancelled => "",
        };
        (ERROR, text.into(), false)
    }
}

/// A file in the ZIP file to be: its name there, a folder's ending in `/`.
#[derive(Debug, PartialEq)]
struct Entry {
    name: String,
    path: PathBuf,
}

/// The ZIP file that files are sent to, the first being `first`: beside it, its name less its
/// extension: a folder's too, what follows its last dot.
fn beside(first: &Path) -> PathBuf {
    let mut name = first.file_stem().unwrap_or_default().to_owned();
    name.push(".zip");
    first.with_file_name(name)
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// What sending `path` adds: the file, or the folder and all in it. Links are added as such, as
/// XP adds shortcuts. All of it must be readable, to be found out before anything is written.
fn entries(path: &Path) -> Result<Vec<Entry>, Failure> {
    let mut found = Vec::new();
    walk(path, name_of(path), &mut found).map_err(|e| {
        log!("cannot read {}: {e}", path.display());
        Failure::Unreadable
    })?;
    if found.len() == 1 && found[0].name.ends_with('/') {
        return Err(Failure::EmptyFolder(path.to_owned()));
    }
    Ok(found)
}

fn walk(path: &Path, name: String, found: &mut Vec<Entry>) -> io::Result<()> {
    let kind = fs::symlink_metadata(path)?.file_type();
    let entry = |name| Entry {
        name,
        path: path.to_owned(),
    };
    if kind.is_dir() {
        let name = name + "/";
        found.push(entry(name.clone()));
        let mut children = fs::read_dir(path)?
            .map(|child| child.map(|c| c.path()))
            .collect::<io::Result<Vec<_>>>()?;
        children.sort();
        for child in children {
            walk(&child, format!("{name}{}", name_of(&child)), found)?;
        }
    } else if kind.is_symlink() {
        found.push(entry(name));
    } else if kind.is_file() {
        File::open(path)?;
        found.push(entry(name));
    }
    // Sockets, pipes and devices hold nothing to add.
    Ok(())
}

type Old = ZipArchive<BufReader<File>>;

/// The ZIP file there is, if any.
fn open(zip: &Path) -> Result<Option<Old>, Failure> {
    let file = match File::options().read(true).write(true).open(zip) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(Failure::CannotCreate),
    };
    ZipArchive::new(BufReader::new(file))
        .map(Some)
        .map_err(|_| Failure::Corrupted)
}

/// The ZIP file being written. Its file is gone with it, unless it's finished.
struct Writing {
    writer: Option<ZipWriter<BufWriter<File>>>,
    part: PathBuf,
}

impl Drop for Writing {
    fn drop(&mut self) {
        if let Some(writer) = self.writer.take() {
            drop(writer);
            let _ = fs::remove_file(&self.part);
        }
    }
}

impl Writing {
    /// Begin one to take `zip`'s place, with what's in `old` less the files `replaced`.
    fn begin(zip: &Path, old: Option<Old>, replaced: &[String]) -> Result<Self, Failure> {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let n = COUNT.fetch_add(1, Relaxed);
        let part = zip.with_file_name(format!(".winxp-zip-{}-{n}", std::process::id()));
        let file = File::create_new(&part).map_err(|e| {
            log!("cannot create {}: {e}", part.display());
            Failure::CannotCreate
        })?;
        if let Ok(there) = fs::metadata(zip) {
            let _ = file.set_permissions(there.permissions());
        }
        let mut writer = ZipWriter::new(BufWriter::new(file));
        let mut this = Writing { writer: None, part };
        let kept = old.map_or(Ok(()), |mut old| {
            writer.set_raw_comment(old.comment().into())?;
            for i in 0..old.len() {
                let file = old.by_index_raw(i)?;
                if !file
                    .name()
                    .is_ok_and(|name| replaced.iter().any(|r| *r == name))
                {
                    writer.raw_copy_file(file)?;
                }
            }
            Ok(())
        });
        this.writer = Some(writer);
        kept.map_err(Failure::zipping)?;
        Ok(this)
    }

    /// Add one of the files sent, or nothing of it.
    fn add(&mut self, entries: &[Entry], progress: &Progress) -> Result<(), Failure> {
        let writer = self.writer.as_mut().expect("until it's finished");
        let files = entries.iter().filter(|e| !e.name.ends_with('/'));
        progress.begin(files.count().max(1) as u64);
        for (i, entry) in entries.iter().enumerate() {
            if !entry.name.ends_with('/') {
                progress.come_to(&gio::File::for_path(&entry.path), None);
                progress.done.fetch_add(1, Relaxed);
            }
            if let Err((failure, begun)) = add(writer, entry, &progress.cancel) {
                for _ in 0..i + usize::from(begun) {
                    writer.abort_file().map_err(Failure::zipping)?;
                }
                return Err(failure);
            }
        }
        Ok(())
    }

    /// Put it in `zip`'s place.
    fn finish(mut self, zip: &Path) -> Result<(), Failure> {
        let writer = self.writer.take().expect("until it's finished");
        let done = writer.finish().map_err(Failure::zipping).and_then(|file| {
            file.into_inner()
                .map_err(|e| Failure::writing(e.error()))
                .and_then(|mut file| {
                    // Past what was taken back, if anything was.
                    let end = file.stream_position();
                    end.and_then(|end| file.set_len(end))
                        .and_then(|()| fs::rename(&self.part, zip))
                        .map_err(|e| Failure::writing(&e))
                })
        });
        if done.is_err() {
            let _ = fs::remove_file(&self.part);
        }
        done
    }
}

/// Add one entry, or say why not, and whether it was begun.
fn add<W: Write + Seek>(
    writer: &mut ZipWriter<W>,
    entry: &Entry,
    cancel: &gio::Cancellable,
) -> Result<(), (Failure, bool)> {
    let unread = |_| (Failure::Unreadable, false);
    let unwritten = |e| (Failure::zipping(e), false);
    let about = fs::symlink_metadata(&entry.path).map_err(unread)?;
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .last_modified_time(modified(&about))
        .unix_permissions(about.permissions().mode() & 0o777)
        .large_file(about.len() >= u64::from(u32::MAX));
    if about.is_dir() {
        return writer
            .add_directory(entry.name.as_str(), options)
            .map_err(unwritten);
    }
    if about.is_symlink() {
        let target = fs::read_link(&entry.path).map_err(unread)?;
        return writer
            .add_symlink(entry.name.as_str(), target.to_string_lossy(), options)
            .map_err(unwritten);
    }
    let mut file = File::open(&entry.path).map_err(unread)?;
    writer
        .start_file(entry.name.as_str(), options)
        .map_err(unwritten)?;
    let mut buffer = vec![0; 128 * 1024];
    loop {
        if cancel.is_cancelled() {
            return Err((Failure::Cancelled, true));
        }
        let read = file
            .read(&mut buffer)
            .map_err(|_| (Failure::Unreadable, true))?;
        if read == 0 {
            return Ok(());
        }
        writer
            .write_all(&buffer[..read])
            .map_err(|e| (Failure::writing(&e), true))?;
    }
}

/// When a file was last changed, by the user's clock, as ZIP files have it.
fn modified(about: &fs::Metadata) -> DateTime {
    about
        .modified()
        .ok()
        .and_then(|at| at.duration_since(UNIX_EPOCH).ok())
        .and_then(|at| glib::DateTime::from_unix_local(at.as_secs() as i64).ok())
        .and_then(|at| {
            DateTime::from_date_and_time(
                at.year().try_into().ok()?,
                at.month() as u8,
                at.day_of_month() as u8,
                at.hour() as u8,
                at.minute() as u8,
                at.second() as u8,
            )
            .ok()
        })
        .unwrap_or_default()
}

/// Send `files` to a ZIP file beside them, named after the first: Send To's Compressed (zipped)
/// Folder. `desktop` gets the keyboard back after the boxes.
pub async fn send(desktop: &gtk::Window, files: &[gio::File]) {
    let paths: Vec<PathBuf> = files.iter().filter_map(gio::File::path).collect();
    let Some(first) = paths.first() else {
        return;
    };
    let zip = beside(first);
    // Through a link, not to replace it.
    let zip = zip.canonicalize().unwrap_or(zip);
    let progress = Arc::new(Progress::default());
    let dialog = Dialog::new(desktop, Kind::Compress, progress.clone(), Instant::now());
    if let Err(failure) = pack(desktop, &dialog, &progress, &zip, paths).await {
        tell(desktop, &dialog, &failure).await;
    }
}

async fn pack(
    desktop: &gtk::Window,
    dialog: &Dialog,
    progress: &Arc<Progress>,
    zip: &Path,
    paths: Vec<PathBuf>,
) -> Result<(), Failure> {
    let old = blocking({
        let zip = zip.to_owned();
        move || open(&zip)
    })
    .await?;
    let there: Vec<String> = old
        .iter()
        .flat_map(ZipArchive::file_names)
        .filter_map(|name| Some(name.ok()?.into_owned()))
        .collect();
    let (mut sent, mut replaced, mut all) = (Vec::new(), Vec::new(), false);
    for path in paths {
        let found = if path == zip {
            Err(Failure::Itself)
        } else {
            blocking(move || entries(&path)).await
        };
        let found = match found {
            Ok(found) => found,
            Err(failure) => {
                tell(desktop, dialog, &failure).await;
                continue;
            }
        };
        let Some(Entry { name, .. }) = found.first() else {
            continue;
        };
        if let Some(folder) = name.strip_suffix('/') {
            if there.iter().any(|n| n.starts_with(name)) {
                tell(desktop, dialog, &Failure::FolderThere(folder.to_owned())).await;
                continue;
            }
        } else if there.contains(name) {
            if !all {
                let answer = dialog
                    .over_own(async |owner| message_box::ask_zip_replace(owner, name).await)
                    .await;
                message_box::give_keyboard(desktop);
                match answer {
                    Answer::Yes => {}
                    Answer::YesToAll => all = true,
                    Answer::No => continue,
                    Answer::Cancel => break,
                }
            }
            replaced.push(name.clone());
        }
        sent.push(found);
    }
    if sent.is_empty() || progress.cancel.is_cancelled() {
        return Ok(());
    }
    let mut writing = blocking({
        let zip = zip.to_owned();
        move || Writing::begin(&zip, old, &replaced)
    })
    .await?;
    let mut added = 0;
    for found in sent {
        let progress = progress.clone();
        let done;
        (writing, done) = blocking(move || {
            let done = writing.add(&found, &progress);
            Ok((writing, done))
        })
        .await?;
        match done {
            Ok(()) => added += 1,
            Err(Failure::Cancelled) => break,
            Err(failure @ (Failure::NoSpace | Failure::Unwritten)) => return Err(failure),
            Err(failure) => tell(desktop, dialog, &failure).await,
        }
    }
    if added == 0 {
        return Ok(());
    }
    let zip = zip.to_owned();
    blocking(move || writing.finish(&zip)).await
}

/// Run what blocks in a thread.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Failure> + Send + 'static,
) -> Result<T, Failure> {
    gio::spawn_blocking(work)
        .await
        .unwrap_or(Err(Failure::Unwritten))
}

/// Say what went wrong.
async fn tell(desktop: &gtk::Window, dialog: &Dialog, failure: &Failure) {
    let (title, text, warning) = failure.message();
    dialog
        .over_own(async |owner| {
            message_box::zip_error_shown(owner, title, &text, warning).await;
        })
        .await;
    message_box::give_keyboard(desktop);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A new folder, gone at the end of the test.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("winxp-{name}-{}", std::process::id()));
            fs::create_dir_all(&path).unwrap();
            Folder(path)
        }

        fn write(&self, name: &str, text: &str) -> PathBuf {
            let path = self.0.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, text).unwrap();
            path
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn zip_up(zip: &Path, sent: &[&Path], replaced: &[&str]) {
        let replaced: Vec<String> = replaced.iter().map(|&n| n.to_owned()).collect();
        let mut writing = Writing::begin(zip, open(zip).unwrap(), &replaced).unwrap();
        for path in sent {
            let progress = Progress::default();
            writing.add(&entries(path).unwrap(), &progress).unwrap();
        }
        writing.finish(zip).unwrap();
    }

    fn held(zip: &Path) -> Vec<(String, String)> {
        let mut archive = open(zip).unwrap().unwrap();
        (0..archive.len())
            .map(|i| {
                let mut file = archive.by_index(i).unwrap();
                let mut text = String::new();
                file.read_to_string(&mut text).unwrap();
                (file.name().unwrap().into_owned(), text)
            })
            .collect()
    }

    fn pairs(of: &[(&str, &str)]) -> Vec<(String, String)> {
        of.iter()
            .map(|&(a, b)| (a.to_owned(), b.to_owned()))
            .collect()
    }

    #[test]
    fn named_after_the_first() {
        for (first, zip) in [("a.b.txt", "a.b.zip"), ("c.d", "c.zip"), ("e", "e.zip")] {
            assert_eq!(
                beside(&Path::new("/x").join(first)),
                Path::new("/x").join(zip)
            );
        }
    }

    #[test]
    fn adds_and_replaces() {
        let dir = Folder::new("zip-add");
        let (a, b) = (dir.write("a.txt", "one"), dir.write("b.txt", "two"));
        let zip = dir.0.join("a.zip");
        zip_up(&zip, &[&a, &b], &[]);
        assert_eq!(held(&zip), pairs(&[("a.txt", "one"), ("b.txt", "two")]));
        dir.write("a.txt", "three");
        dir.write("f/sub/y.txt", "y");
        fs::create_dir(dir.0.join("f/none")).unwrap();
        zip_up(&zip, &[&a, &dir.0.join("f")], &["a.txt"]);
        let all = [
            ("b.txt", "two"),
            ("a.txt", "three"),
            ("f/", ""),
            ("f/none/", ""),
            ("f/sub/", ""),
            ("f/sub/y.txt", "y"),
        ];
        assert_eq!(held(&zip), pairs(&all));
    }

    #[test]
    fn leaves_out_whole_what_fails() {
        let dir = Folder::new("zip-fail");
        let (a, zip) = (dir.write("a.txt", "one"), dir.0.join("a.zip"));
        dir.write("f/x.txt", "x");
        let gone = dir.write("f/y.txt", "y");
        let folder = entries(&dir.0.join("f")).unwrap();
        fs::remove_file(gone).unwrap();
        let progress = Progress::default();
        let mut writing = Writing::begin(&zip, None, &[]).unwrap();
        writing.add(&entries(&a).unwrap(), &progress).unwrap();
        assert_eq!(writing.add(&folder, &progress), Err(Failure::Unreadable));
        writing.finish(&zip).unwrap();
        assert_eq!(held(&zip), pairs(&[("a.txt", "one")]));
        // Cancelled, nothing is left of it.
        progress.cancel.cancel();
        let mut writing = Writing::begin(&dir.0.join("b.zip"), None, &[]).unwrap();
        let cancelled = writing.add(&entries(&a).unwrap(), &progress);
        assert_eq!(cancelled, Err(Failure::Cancelled));
        drop(writing);
        let left = fs::read_dir(&dir.0).unwrap().count();
        assert_eq!(left, 3, "a.txt, a.zip and f");
    }

    #[test]
    fn refuses_as_xp() {
        let dir = Folder::new("zip-refuse");
        let empty = dir.0.join("e");
        fs::create_dir(&empty).unwrap();
        assert_eq!(entries(&empty), Err(Failure::EmptyFolder(empty.clone())));
        assert_eq!(entries(&dir.0.join("gone")), Err(Failure::Unreadable));
        let broken = dir.write("b.zip", "hi");
        assert_eq!(open(&broken).err(), Some(Failure::Corrupted));
        assert!(open(&dir.0.join("new.zip")).unwrap().is_none());
    }
}
