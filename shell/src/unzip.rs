//! Taking files out of a ZIP file, one at a time, for the Extraction Wizard
//! (extraction_wizard.rs), which asks what each step leaves open.
//!
//! Nothing gets outside the folder: names that lead out of it are left out, no link in it is
//! followed, and the ZIP file's own links are made last, so that nothing goes through them. A
//! file is written beside its place, and takes it whole.

use std::fs::{self, File};
use std::io::{self, BufReader, Read, Write};
use std::os::unix::fs::{OpenOptionsExt, symlink};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gtk::prelude::*;
use gtk::{gio, glib};
use zip::result::ZipError;
use zip::{DateTime, ZipArchive};

/// The longest path a link can hold.
const LONGEST_LINK: u64 = 4096;

/// Why a file wasn't taken out, in zipfldr's words.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Failure {
    Create,
    NoSpace,
    Read,
    Method,
}

impl Failure {
    fn writing(error: &io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => Failure::NoSpace,
            _ => Failure::Create,
        }
    }

    pub fn message(self) -> &'static str {
        match self {
            Failure::Create => "Error creating output file.",
            Failure::NoSpace => "There is not enough space on the disk to extract the file.",
            Failure::Read => "Error reading the file",
            Failure::Method => "File skipped unknown compression method.",
        }
    }
}

/// What came of an entry.
#[derive(Debug, PartialEq)]
pub enum Step {
    Written,
    /// Its name leads outside the folder.
    LeftOut,
    /// There's a file of this name.
    There(String),
    /// It needs a password, or another one.
    Locked(String),
    Failed(Failure),
    Cancelled,
}

pub struct Unzip {
    archive: ZipArchive<BufReader<File>>,
    dir: PathBuf,
    links: Vec<(PathBuf, PathBuf)>,
    pub password: String,
}

impl Unzip {
    /// Begin to take what's in `zip` to the folder `dir`. None if there's nothing in it, as XP
    /// has it of one that isn't a ZIP file too.
    pub fn open(zip: &Path, dir: &Path) -> Option<Self> {
        let archive = File::open(zip)
            .map_err(ZipError::Io)
            .and_then(|file| ZipArchive::new(BufReader::new(file)))
            .inspect_err(|e| log!("cannot read {}: {e}", zip.display()))
            .ok()?;
        (!archive.is_empty()).then(|| Unzip {
            archive,
            dir: dir.to_owned(),
            links: Vec::new(),
            password: String::new(),
        })
    }

    pub fn len(&self) -> usize {
        self.archive.len()
    }

    /// Take out entry `i`. `replace` is whether it may take the place of a file.
    pub fn step(&mut self, i: usize, replace: bool, cancel: &gio::Cancellable) -> Step {
        self.take(i, replace, cancel).unwrap_or_else(|step| step)
    }

    fn take(&mut self, i: usize, replace: bool, cancel: &gio::Cancellable) -> Result<Step, Step> {
        let about = self.archive.by_index_raw(i).map_err(|e| unread(&e))?;
        let Some(inside) = about.enclosed_name() else {
            log!("left out of {}: {:?}", self.dir.display(), about.name());
            return Ok(Step::LeftOut);
        };
        let (locked, link) = (about.encrypted(), about.is_symlink());
        let mode = about.unix_mode().unwrap_or(0);
        let changed = about.last_modified().and_then(changed);
        let folder = about.is_dir();
        drop(about);

        let uncreated = |e: io::Error| {
            log!("cannot extract {}: {e}", inside.display());
            Step::Failed(Failure::writing(&e))
        };
        let Some(name) = inside.file_name().filter(|_| !folder) else {
            make_folders(&self.dir, &inside).map_err(uncreated)?;
            return Ok(Step::Written);
        };
        let name = name.to_string_lossy().into_owned();
        let within = inside.parent().unwrap_or(Path::new(""));
        let parent = make_folders(&self.dir, within).map_err(uncreated)?;
        let path = self.dir.join(&inside);
        match fs::symlink_metadata(&path) {
            Ok(there) if there.is_dir() => return Ok(Step::Failed(Failure::Create)),
            Ok(_) if !replace => return Ok(Step::There(name)),
            _ => {}
        }
        if locked && self.password.is_empty() {
            return Ok(Step::Locked(name));
        }
        let entry = if locked {
            self.archive.by_index_decrypt(i, self.password.as_bytes())
        } else {
            self.archive.by_index(i)
        };
        let mut entry = match entry {
            Ok(entry) => entry,
            Err(ZipError::InvalidPassword) => return Ok(Step::Locked(name)),
            Err(e) => return Err(unread(&e)),
        };
        // What a wrong password that passed its check gives is no good either.
        let spoilt = |e: io::Error| {
            log!("cannot read {name}: {e}");
            if locked {
                Step::Locked(name.clone())
            } else {
                Step::Failed(Failure::Read)
            }
        };
        if link {
            let mut target = String::new();
            entry
                .take(LONGEST_LINK)
                .read_to_string(&mut target)
                .map_err(spoilt)?;
            self.links.push((path, target.into()));
            return Ok(Step::Written);
        }
        let part = Part(parent.join(format!(".winxp-unzip-{}-{i}", std::process::id())));
        let mut file = File::options()
            .write(true)
            .create_new(true)
            // What the user's umask leaves of it, and whether it's a program.
            .mode(0o666 | (mode & 0o111))
            .open(&part.0)
            .map_err(uncreated)?;
        let mut buffer = vec![0; 128 * 1024];
        loop {
            if cancel.is_cancelled() {
                return Ok(Step::Cancelled);
            }
            let read = entry.read(&mut buffer).map_err(spoilt)?;
            if read == 0 {
                break;
            }
            file.write_all(&buffer[..read]).map_err(uncreated)?;
        }
        if let Some(changed) = changed {
            let _ = file.set_modified(changed);
        }
        fs::rename(&part.0, &path).map_err(uncreated)?;
        Ok(Step::Written)
    }

    /// Make the links, once all else is there.
    pub fn finish(self) {
        for (path, target) in self.links {
            // One there was asked about.
            let _ = fs::remove_file(&path);
            if let Err(e) = symlink(&target, &path) {
                log!("cannot make the link {}: {e}", path.display());
            }
        }
    }
}

/// A file being written, gone unless it was put in its place.
struct Part(PathBuf);

impl Drop for Part {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn unread(error: &ZipError) -> Step {
    log!("cannot read a ZIP file's entry: {error}");
    Step::Failed(match error {
        ZipError::CompressionMethodNotSupported(_) | ZipError::UnsupportedArchive(_) => {
            Failure::Method
        }
        _ => Failure::Read,
    })
}

/// Make the folders `inside` names in `dir`, those that aren't there. A link there isn't a folder.
fn make_folders(dir: &Path, inside: &Path) -> io::Result<PathBuf> {
    let mut path = dir.to_owned();
    for part in inside.components() {
        path.push(part);
        match fs::symlink_metadata(&path) {
            Ok(there) if there.is_dir() => {}
            Ok(_) => return Err(io::ErrorKind::NotADirectory.into()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => fs::create_dir(&path)?,
            Err(e) => return Err(e),
        }
    }
    Ok(path)
}

/// When a file was last changed, which ZIP files have by the user's clock.
fn changed(at: DateTime) -> Option<SystemTime> {
    let at = glib::DateTime::from_local(
        at.year().into(),
        at.month().into(),
        at.day().into(),
        at.hour().into(),
        at.minute().into(),
        at.second().into(),
    )
    .ok()?;
    Some(UNIX_EPOCH + Duration::from_secs(at.to_unix().try_into().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    /// A new folder, gone at the end of the test.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("winxp-{name}-{}", std::process::id()));
            fs::create_dir_all(path.join("to")).unwrap();
            Folder(path)
        }

        fn zip(&self, files: &[(&str, &str)]) -> PathBuf {
            let path = self.0.join("a.zip");
            let mut zip = ZipWriter::new(File::create(&path).unwrap());
            let options = SimpleFileOptions::default();
            for (name, text) in files {
                if let Some(target) = text.strip_prefix("-> ") {
                    zip.add_symlink(*name, target, options).unwrap();
                } else if name.ends_with('/') {
                    zip.add_directory(*name, options).unwrap();
                } else {
                    zip.start_file(*name, options).unwrap();
                    zip.write_all(text.as_bytes()).unwrap();
                }
            }
            zip.finish().unwrap();
            path
        }

        fn to(&self, name: &str) -> PathBuf {
            self.0.join("to").join(name)
        }

        fn steps(&self, zip: &Path, replace: bool) -> Vec<Step> {
            let mut unzip = Unzip::open(zip, &self.0.join("to")).unwrap();
            let cancel = gio::Cancellable::new();
            let steps = (0..unzip.len())
                .map(|i| unzip.step(i, replace, &cancel))
                .collect();
            unzip.finish();
            steps
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn takes_out_and_replaces() {
        let dir = Folder::new("unzip");
        let zip = dir.zip(&[("a.txt", "one"), ("f/none/", ""), ("f/b.txt", "two")]);
        assert_eq!(dir.steps(&zip, false), [const { Step::Written }; 3]);
        assert_eq!(fs::read_to_string(dir.to("f/b.txt")).unwrap(), "two");
        assert!(dir.to("f/none").is_dir());
        fs::write(dir.to("a.txt"), "mine").unwrap();
        let there = |name: &str| Step::There(name.into());
        assert_eq!(
            dir.steps(&zip, false),
            [there("a.txt"), Step::Written, there("b.txt")]
        );
        assert_eq!(fs::read_to_string(dir.to("a.txt")).unwrap(), "mine");
        dir.steps(&zip, true);
        assert_eq!(fs::read_to_string(dir.to("a.txt")).unwrap(), "one");
        // Nothing half written is left.
        assert_eq!(fs::read_dir(dir.to("")).unwrap().count(), 2);
    }

    #[test]
    fn stays_in_the_folder() {
        let dir = Folder::new("unzip-out");
        let zip = dir.zip(&[("../out.txt", "x"), ("l", "-> .."), ("l/out.txt", "x")]);
        let steps = dir.steps(&zip, true);
        assert_eq!(steps[0], Step::LeftOut);
        assert!(!dir.0.join("out.txt").exists());
        // Nor through a link that was there.
        let _ = fs::remove_dir_all(dir.to("l"));
        let _ = fs::remove_file(dir.to("l"));
        symlink("..", dir.to("l")).unwrap();
        assert_eq!(dir.steps(&zip, true)[2], Step::Failed(Failure::Create));
        assert!(!dir.0.join("out.txt").exists());
    }

    /// 7z's, of s.txt, "secret" and a new line, with the password abc.
    const LOCKED: &str = "504b030414000100000067969e5d8cb2ebe2130000000700000005000000732e7478\
        744cd2f742c1c0a1c951db161dcd069072bb4707504b01023f0314000100000067969e5d8cb2ebe21300000007\
        000000050024000000000000002080a48100000000732e7478740a002000000000000100180009c1c6bd8e98dd\
        0100000000000000000000000000000000504b0506000000000100010057000000360000000000";

    #[test]
    fn asks_for_the_password() {
        let dir = Folder::new("unzip-locked");
        let bytes: Vec<u8> = (0..LOCKED.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&LOCKED[i..i + 2], 16).unwrap())
            .collect();
        let zip = dir.0.join("p.zip");
        fs::write(&zip, bytes).unwrap();
        let mut unzip = Unzip::open(&zip, &dir.to("")).unwrap();
        let cancel = gio::Cancellable::new();
        for password in ["", "zzz"] {
            unzip.password = password.into();
            let locked = Step::Locked("s.txt".into());
            assert_eq!(unzip.step(0, false, &cancel), locked);
        }
        unzip.password = "abc".into();
        assert_eq!(unzip.step(0, false, &cancel), Step::Written);
        assert_eq!(fs::read_to_string(dir.to("s.txt")).unwrap(), "secret\n");
    }

    #[test]
    fn nothing_in_it() {
        let dir = Folder::new("unzip-none");
        assert!(Unzip::open(&dir.zip(&[]), &dir.to("")).is_none());
        let broken = dir.0.join("b.zip");
        fs::write(&broken, "hi").unwrap();
        assert!(Unzip::open(&broken, &dir.to("")).is_none());
    }
}
