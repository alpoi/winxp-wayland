//! Send To's Mail Recipient (sendmail.dll): a new message with the files attached, in the user's
//! mail program, through the desktop portal, which knows how each takes attachments.
//!
//! As XP (dev/vm/xp-probe/mail.c shows what it hands over), it asks once, at the first picture,
//! whether to make them smaller (send_pictures.rs). Smaller ones are JPEGs of quality 80, under
//! the picture's name; a JPEG or GIF that fits already goes as it is, and any other picture
//! becomes a JPEG whatever its size. A folder can't be attached: a shortcut to it is.

use std::collections::HashMap;
use std::fs::File;
use std::os::fd::{AsFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Instant;

use gtk::gdk_pixbuf::{InterpType, Pixbuf};
use gtk::glib::variant::{Handle, ToVariant};
use gtk::prelude::*;
use gtk::{gio, glib};

use crate::file_progress::{Dialog, Kind, Progress};
use crate::send_pictures::{self, Answer, fitted};
use crate::{file_types, message_box};

const TITLE: &str = "Send Mail";
/// XP's words where no mail program is.
const NO_CLIENT: &str = "Could not perform this operation because the default mail client is not \
                         properly installed.";
const QUALITY: &str = "80";

/// What's sent, by the name it shows.
#[derive(Clone)]
pub struct Sent {
    pub name: String,
    pub file: gio::File,
    pub kind: Attached,
}

#[derive(Clone)]
pub enum Attached {
    File,
    /// A shortcut that is a file of its own, to this.
    Shortcut(String),
    /// A folder, or a link: a shortcut to this path is made.
    Place(PathBuf),
}

impl Sent {
    fn is_picture(&self) -> bool {
        let kind = file_types::kind(&self.file);
        matches!(self.kind, Attached::File)
            && kind.starts_with("image/")
            // Drawn at any size.
            && !kind.starts_with("image/svg")
            && self.file.path().is_some_and(|p| Pixbuf::file_info(p).is_some())
    }

    /// Its line in the message.
    fn line(&self) -> String {
        match &self.kind {
            Attached::File => self.name.clone(),
            Attached::Shortcut(to) => format!("Shortcut to: {to}"),
            Attached::Place(path) => format!("Shortcut to: {}", path.display()),
        }
    }
}

/// Begin a message with `sent` attached. The `desktop` gets the keyboard back after what's asked.
pub async fn send(desktop: &gtk::Window, sent: Vec<Sent>) {
    let progress = Arc::new(Progress::default());
    let dialog = Dialog::new(desktop, Kind::Mail, progress.clone(), Instant::now());
    let result = match gio::AppInfo::default_for_uri_scheme("mailto") {
        Some(_) => match prepare(desktop, &dialog, &progress, &sent).await {
            Ok(Some(files)) => compose(&sent, &files).await,
            Ok(None) => return,
            Err(why) => Err(why),
        },
        None => Err("no program opens mailto:".to_owned()),
    };
    drop(dialog);
    if let Err(why) = result {
        log!("cannot send mail: {why}");
        message_box::error(Some(desktop), TITLE, NO_CLIENT, || {});
    }
}

/// The files to attach, or none if it was cancelled.
async fn prepare(
    desktop: &gtk::Window,
    dialog: &Dialog,
    progress: &Arc<Progress>,
    sent: &[Sent],
) -> Result<Option<Vec<PathBuf>>, String> {
    let mut dir = None;
    let files = gather(desktop, dialog, progress, sent, &mut dir).await;
    // Nothing will read what was made.
    if let (Err(_) | Ok(None), Some(dir)) = (&files, dir)
        && let Err(e) = std::fs::remove_dir_all(&dir)
    {
        log!("cannot delete {}: {e}", dir.display());
    }
    files
}

/// `prepare`, making what it must in `dir`.
async fn gather(
    desktop: &gtk::Window,
    dialog: &Dialog,
    progress: &Arc<Progress>,
    sent: &[Sent],
    dir: &mut Option<PathBuf>,
) -> Result<Option<Vec<PathBuf>>, String> {
    let mut asked = None;
    let mut files = Vec::new();
    progress.begin(sent.len() as u64);
    for one in sent {
        progress.come_to(&one.file, None);
        // XP counts the one it's at.
        progress.done.fetch_add(1, Relaxed);
        let Some(path) = one.file.path() else {
            return Err(format!("{} has no path", one.file.uri()));
        };
        let made = match &one.kind {
            Attached::Shortcut(_) => None,
            Attached::Place(to) => Some(shortcut_to(to, &one.name, scratch(dir)?)?),
            Attached::File if one.is_picture() => {
                let answer = match asked {
                    Some(answer) => answer,
                    None => {
                        send_pictures::ask(desktop, &path, |window| dialog.stay_under(window)).await
                    }
                };
                asked = Some(answer);
                match answer {
                    Answer::Cancel => return Ok(None),
                    Answer::Keep => None,
                    Answer::Fit(width, height) => {
                        let (path, dir) = (path.clone(), scratch(dir)?.to_owned());
                        gio::spawn_blocking(move || smaller(&path, (width, height), &dir))
                            .await
                            .map_err(|_| "the thread that makes pictures smaller died")??
                    }
                }
            }
            Attached::File => None,
        };
        if progress.cancel.is_cancelled() {
            return Ok(None);
        }
        files.push(made.unwrap_or(path));
    }
    Ok(Some(files))
}

/// The folder for what's made to be attached, which stays for the mail program to read:
/// systemd-tmpfiles empties /tmp.
fn scratch(dir: &mut Option<PathBuf>) -> Result<&Path, String> {
    if dir.is_none() {
        let template = glib::tmp_dir().join("winxp-mail-XXXXXX");
        *dir = Some(glib::mkdtemp(template).ok_or("cannot make a folder in /tmp")?);
    }
    Ok(dir.as_deref().expect("just made"))
}

/// `NAME.EXT` in `dir`, or while that's taken, `NAME (2).EXT` ...
fn free_path(dir: &Path, name: &str, extension: &str) -> PathBuf {
    (1..)
        .map(|n| match n {
            1 => dir.join(format!("{name}.{extension}")),
            n => dir.join(format!("{name} ({n}).{extension}")),
        })
        .find(|path| !path.exists())
        .expect("a free name")
}

/// A shortcut to `to`, in `dir`: a desktop entry, as a link can't be attached.
fn shortcut_to(to: &Path, name: &str, dir: &Path) -> Result<PathBuf, String> {
    let path = free_path(dir, name, "desktop");
    let entry = glib::KeyFile::new();
    for (key, value) in [
        ("Type", "Link"),
        ("Name", name),
        (
            "Icon",
            if to.is_dir() {
                "folder"
            } else {
                "text-x-generic"
            },
        ),
        ("URL", &gio::File::for_path(to).uri()),
    ] {
        entry.set_string("Desktop Entry", key, value);
    }
    entry.save_to_file(&path).map_err(|e| e.to_string())?;
    Ok(path)
}

/// The picture at `path` made to fit in `most`, in `dir`, or none if it goes as it is.
fn smaller(path: &Path, most: (i32, i32), dir: &Path) -> Result<Option<PathBuf>, String> {
    let why = |e: glib::Error| format!("{}: {e}", path.display());
    let (format, width, height) =
        Pixbuf::file_info(path).ok_or_else(|| format!("{}: no picture", path.display()))?;
    let format = format.name().unwrap_or_default();
    let (jpeg, gif) = (format == "jpeg", format == "gif");
    let size = fitted((width, height), most);
    if (jpeg || gif) && size == (width, height) {
        return Ok(None);
    }
    let picture = Pixbuf::from_file(path).map_err(why)?;
    let scaled = picture
        .scale_simple(size.0, size.1, InterpType::Bilinear)
        .ok_or("out of memory")?;
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    if gif {
        // gdk-pixbuf writes no GIFs; a PNG keeps what's transparent.
        let to = free_path(dir, &name, "png");
        scaled.savev(&to, "png", &[]).map_err(why)?;
        return Ok(Some(to));
    }
    let opaque = if scaled.has_alpha() {
        scaled
            .composite_color_simple(
                size.0,
                size.1,
                InterpType::Nearest,
                255,
                8,
                0xFF_FFFF,
                0xFF_FFFF,
            )
            .ok_or("out of memory")?
    } else {
        scaled
    };
    let extension = path.extension().filter(|_| jpeg);
    let extension = extension.map_or("jpg".into(), |e| e.to_string_lossy());
    let to = free_path(dir, &name, &extension);
    let mut bytes = opaque
        .save_to_bufferv("jpeg", &[("quality", QUALITY)])
        .map_err(why)?;
    // When, how and which way up it was taken stays with it.
    if jpeg && let Some(exif) = std::fs::read(path).ok().as_deref().and_then(exif) {
        bytes.splice(2..2, exif.iter().copied());
    }
    std::fs::write(&to, bytes).map_err(|e| e.to_string())?;
    Ok(Some(to))
}

/// A JPEG's Exif segment, its marker and length included.
fn exif(jpeg: &[u8]) -> Option<&[u8]> {
    let mut at = 2;
    loop {
        let &[0xFF, marker, high, low] = jpeg.get(at..at + 4)? else {
            return None;
        };
        // The picture itself follows.
        if marker == 0xDA {
            return None;
        }
        let segment = jpeg.get(at..at + 2 + usize::from(u16::from_be_bytes([high, low])))?;
        if marker == 0xE1 && segment[4..].starts_with(b"Exif\0\0") {
            return Some(segment);
        }
        at += segment.len();
    }
}

/// The message's subject, as XP's: its files' names.
fn subject(sent: &[Sent]) -> String {
    let names: Vec<&str> = sent.iter().map(|s| s.name.as_str()).collect();
    format!("Emailing: {}", names.join(", "))
}

fn body(sent: &[Sent]) -> String {
    let lines: Vec<String> = sent.iter().map(Sent::line).collect();
    format!(
        "The message is ready to be sent with the following file or link attachments:\n{}\n\n\
         Note: To protect against computer viruses, e-mail programs may prevent sending or \
         receiving certain types of file attachments.  Check your e-mail security settings to \
         determine how attachments are handled.",
        lines.join("\n")
    )
}

async fn compose(sent: &[Sent], files: &[PathBuf]) -> Result<(), String> {
    let fds = gio::UnixFDList::new();
    let mut attached = Vec::new();
    for path in files {
        let file: OwnedFd = File::open(path)
            .map_err(|e| format!("{}: {e}", path.display()))?
            .into();
        attached.push(Handle(fds.append(file.as_fd()).map_err(|e| e.to_string())?));
    }
    let options = HashMap::from([
        ("subject", subject(sent).to_variant()),
        ("body", body(sent).to_variant()),
        ("attachment_fds", attached.to_variant()),
    ]);
    let bus = gio::bus_get_future(gio::BusType::Session)
        .await
        .map_err(|e| e.to_string())?;
    bus.call_with_unix_fd_list_future(
        Some("org.freedesktop.portal.Desktop"),
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.Email",
        "ComposeEmail",
        Some(&("", options).to_variant()),
        Some(glib::VariantTy::new("(o)").expect("a type")),
        gio::DBusCallFlags::NONE,
        -1,
        Some(&fds),
    )
    .await
    .map(|_| ())
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sent(path: &str, kind: Attached) -> Sent {
        let file = gio::File::for_path(path);
        let name = crate::file_ops::base_name(&file);
        Sent { name, file, kind }
    }

    #[test]
    fn message_names_the_files() {
        let sent = [
            sent("/x/f", Attached::Place("/x/f".into())),
            sent("/x/a.txt", Attached::File),
        ];
        assert_eq!(subject(&sent), "Emailing: f, a.txt");
        assert!(body(&sent).contains("attachments:\nShortcut to: /x/f\na.txt\n\nNote: "));
    }

    #[test]
    fn pictures_become_what_xp_sends() {
        let mut dir = None;
        let dir = scratch(&mut dir).unwrap().to_owned();
        let made = |name: &str, format: &str, (width, height): (i32, i32), most| {
            let path = dir.join(name);
            let colorspace = gtk::gdk_pixbuf::Colorspace::Rgb;
            let picture = Pixbuf::new(colorspace, false, 8, width, height).unwrap();
            picture.fill(0x3060_90FF);
            picture.savev(&path, format, &[]).unwrap();
            smaller(&path, most, &dir).unwrap().map(|to| {
                let (format, width, height) = Pixbuf::file_info(&to).unwrap();
                let name = to.file_name().unwrap().to_string_lossy().into_owned();
                (name, format.name().unwrap().to_string(), width, height)
            })
        };
        let small = (640, 480);
        let jpeg = |name: &str, width, height| Some((name.into(), "jpeg".into(), width, height));
        assert_eq!(
            made("h.bmp", "bmp", (800, 600), small),
            jpeg("h.jpg", 640, 480)
        );
        assert_eq!(made("b.bmp", "bmp", (96, 96), small), jpeg("b.jpg", 96, 96));
        assert_eq!(
            made("b.png", "png", (96, 96), small),
            jpeg("b (2).jpg", 96, 96)
        );
        assert_eq!(made("g.jpg", "jpeg", (800, 600), (1024, 768)), None);
        assert_eq!(
            made("g.jpg", "jpeg", (800, 600), small),
            jpeg("g (2).jpg", 640, 480)
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn exif_is_found() {
        let segment = b"\xFF\xE1\x00\x0AExif\0\0II";
        let jpeg = [
            b"\xFF\xD8\xFF\xE0\x00\x04ab".as_slice(),
            segment,
            b"\xFF\xDA\0\x02",
        ]
        .concat();
        assert_eq!(exif(&jpeg), Some(segment.as_slice()));
        assert_eq!(exif(b"\xFF\xD8\xFF\xDA\x00\x02"), None);
        assert_eq!(exif(b"\xFF\xD8\xFF\xE1\xFF\xFF"), None);
    }
}
