//! Print, in a file's menu: pictures in the Photo Printing Wizard (photo_wizard.rs), the rest with
//! `lp` on the default printer, as XP's verb prints without asking. And what the wizard needs of
//! CUPS, by its own commands: the printers, their paper, and printing on one.

use std::ffi::OsStr;
use std::path::Path;

use gtk::prelude::*;
use gtk::{gio, glib};

use crate::photo_layouts::{Paper, Rect};
use crate::{file_types, launch_uri, message_box, photo_wizard};

/// CUPS' own pages, where printers are added.
const ADD_PRINTER: &str = "http://localhost:631/admin";

/// Run `command`, and give what it printed, or why it failed, in English.
async fn output(command: &[&OsStr]) -> Result<String, String> {
    let (successful, out, err) = run(command).await?;
    if successful { Ok(out) } else { Err(err) }
}

/// Whether `command` succeeded, and what it printed and complained of.
async fn run(command: &[&OsStr]) -> Result<(bool, String, String), String> {
    let flags = gio::SubprocessFlags::STDOUT_PIPE | gio::SubprocessFlags::STDERR_PIPE;
    let launcher = gio::SubprocessLauncher::new(flags);
    launcher.setenv("LC_ALL", "C.UTF-8", true);
    let process = launcher.spawn(command).map_err(|e| e.to_string())?;
    let (out, err) = process
        .communicate_utf8_future(None)
        .await
        .map_err(|e| e.to_string())?;
    let err = err.unwrap_or_default().trim().to_owned();
    Ok((process.is_successful(), out.unwrap_or_default().into(), err))
}

/// Whether there's a printer. Without CUPS there's none.
async fn has_printer() -> bool {
    output(&["lpstat".as_ref(), "-e".as_ref()])
        .await
        .is_ok_and(|printers| !printers.trim().is_empty())
}

/// Have a printer added.
pub fn add_printer() {
    launch_uri(ADD_PRINTER);
}

/// Have a printer's paper and the rest chosen.
pub fn set_up(printer: &Printer) {
    launch_uri(&format!(
        "{ADD_PRINTER}/?op=set-printer-options&printer_name={}",
        escaped(&printer.id)
    ));
}

/// Print `files`, asked for in one menu.
pub async fn print(owner: &gtk::Window, files: &[gio::File]) {
    let (pictures, others): (Vec<_>, Vec<_>) = files
        .iter()
        .cloned()
        .partition(|file| file_types::kind(file).starts_with("image/"));
    if !pictures.is_empty() {
        photo_wizard::open(owner, &pictures);
    }
    if !others.is_empty() {
        print_at_once(owner, &others).await;
    }
}

/// With no printer, ask to add one, as XP's Notepad does.
async fn print_at_once(owner: &gtk::Window, files: &[gio::File]) {
    if !has_printer().await {
        // In two lines, as in comdlg32's own box, narrower than a MessageBox can be.
        let text = "Before you can perform printer-related tasks such as page setup or printing a \n\
                    document, you need to install a printer. Do you want to install a printer now?";
        if message_box::yes_themed(owner, "Print", text).await {
            add_printer();
        }
        return;
    }
    for path in files.iter().filter_map(gio::File::path) {
        let command = ["lp".as_ref(), "--".as_ref(), path.as_os_str()];
        if let Err(why) = output(&command).await {
            let name = glib::filename_display_name(&path);
            log!("cannot print {name}: {why}");
            let text = format!("Cannot print {name}.\n\n{why}");
            message_box::error(Some(owner), "Print", &text, || {});
            return;
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Printer {
    id: String,
    /// What the user calls it.
    pub name: String,
    pub paper: Paper,
}

impl Printer {
    /// Its paper's name: of `na_letter_8.5x11in`, what GTK calls `na_letter`. The usual paper has
    /// GTK's name already.
    pub fn paper_name(&self) -> glib::GString {
        let media = &self.paper.media;
        gtk::PaperSize::new(Some(without_size(media))).display_name()
    }
}

/// A paper's IPP name without the size at its end.
fn without_size(media: &str) -> &str {
    match media.rsplit_once('_') {
        Some((name, size)) if size.starts_with(|c: char| c.is_ascii_digit()) => name,
        _ => media,
    }
}

/// CUPS' printers, and which is the default.
pub async fn printers() -> (Vec<Printer>, usize) {
    let lpstat = async |what: &str| {
        let printed = output(&["lpstat".as_ref(), what.as_ref()]).await;
        printed.unwrap_or_default()
    };
    let mut printers = Vec::new();
    for id in lpstat("-e").await.lines().map(str::trim) {
        if id.is_empty() {
            continue;
        }
        let uri = format!("ipp://localhost/printers/{}", escaped(id));
        // It fails when any attribute breaks IPP's rules, and prints them all the same.
        let about = run(&[
            "ipptool".as_ref(),
            "-tv".as_ref(),
            uri.as_ref(),
            "get-printer-attributes.test".as_ref(),
        ])
        .await
        // None from one on the network that CUPS has no queue for yet.
        .map_or_else(|_| String::new(), |(_, out, _)| out);
        printers.push(Printer {
            id: id.to_owned(),
            name: attribute(&about, "printer-info").unwrap_or(id).to_owned(),
            paper: paper(&about).unwrap_or_else(usual_paper),
        });
    }
    let default = lpstat("-d").await;
    let default = default.trim().rsplit(": ").next().unwrap_or_default();
    let default = printers.iter().position(|p| p.id == default).unwrap_or(0);
    (printers, default)
}

/// Print a PDF file of `printer`'s paper as it is.
pub async fn send(printer: &Printer, title: &str, pdf: &Path) -> Result<(), String> {
    let media = format!("media={}", printer.paper.media);
    let options = ["-d", &printer.id, "-t", title, "-o", &media];
    let mut command: Vec<&OsStr> = vec!["lp".as_ref()];
    command.extend(options.iter().map(OsStr::new));
    command.extend(["-o", "print-scaling=none", "--"].map(OsStr::new));
    command.push(pdf.as_os_str());
    output(&command).await.map(drop)
}

fn escaped(id: &str) -> glib::GString {
    glib::Uri::escape_string(id, None, false)
}

/// The value of an attribute, as ipptool prints it: `name (type) = value`.
fn attribute<'a>(about: &'a str, name: &str) -> Option<&'a str> {
    about.lines().find_map(|line| {
        let (is, value) = line.trim().split_once(" = ")?;
        (is.split(' ').next()? == name && !value.is_empty()).then_some(value)
    })
}

/// The paper a printer takes unless told otherwise. IPP's lengths are in hundredths of a
/// millimetre.
fn paper(about: &str) -> Option<Paper> {
    let sizes = attribute(about, "media-col-default")?;
    let length = |name: &str| -> Option<f64> {
        let (_, rest) = sizes.split_once(&format!("{name}="))?;
        let digits = rest.split(|c: char| !c.is_ascii_digit()).next()?;
        Some(digits.parse::<f64>().ok()? / 2540.0)
    };
    let (width, height) = (length("x-dimension")?, length("y-dimension")?);
    let margin = |side: &str| length(&format!("media-{side}-margin")).unwrap_or(0.0);
    let (left, top) = (margin("left"), margin("top"));
    let printable = Rect {
        x: left,
        y: top,
        width: width - left - margin("right"),
        height: height - top - margin("bottom"),
    };
    (printable.width > 0.0 && printable.height > 0.0).then(|| Paper {
        media: attribute(about, "media-default")
            .unwrap_or_default()
            .to_owned(),
        width,
        height,
        printable,
    })
}

/// The country's, with a quarter of an inch around it.
fn usual_paper() -> Paper {
    let size = gtk::PaperSize::new(None);
    let (width, height) = (size.width(gtk::Unit::Inch), size.height(gtk::Unit::Inch));
    Paper {
        media: size.name().into(),
        width,
        height,
        printable: Rect {
            x: 0.25,
            y: 0.25,
            width: width - 0.5,
            height: height - 0.5,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ABOUT: &str = "
        printer-name (nameWithoutLanguage) = Photo_Printer
        printer-info (textWithoutLanguage) = Photo Printer
        media-default (keyword) = na_letter_8.5x11in
        media-col-default (collection) = {media-size={x-dimension=21590 y-dimension=27940} \
media-bottom-margin=423 media-left-margin=635 media-right-margin=635 media-top-margin=423 \
media-source=auto}
";

    #[test]
    fn a_printers_paper_is_read() {
        assert_eq!(attribute(ABOUT, "printer-info"), Some("Photo Printer"));
        let paper = paper(ABOUT).expect("its paper");
        assert_eq!(paper.media, "na_letter_8.5x11in");
        assert_eq!((paper.width, paper.height), (8.5, 11.0));
        assert_eq!((paper.printable.x, paper.printable.width), (0.25, 8.0));
        assert!((paper.printable.height - 10.667).abs() < 0.001);
    }

    #[test]
    fn a_printer_cups_doesnt_know_has_no_paper() {
        assert_eq!(paper(""), None);
        assert_eq!(paper("media-col-default (no-value) = no-value"), None);
    }

    #[test]
    fn papers_lose_their_size_alone() {
        assert_eq!(without_size("na_letter_8.5x11in"), "na_letter");
        assert_eq!(without_size("iso_a4_210x297mm"), "iso_a4");
        assert_eq!(without_size("iso_a4"), "iso_a4");
    }
}
