//! Send To's Mail Recipient (sendmail.dll): a new message with the files attached, in the user's
//! mail program, through the desktop portal, which knows how each takes attachments.

use std::collections::HashMap;
use std::fs::File;
use std::os::fd::{AsFd, OwnedFd};

use gtk::glib::variant::{Handle, ToVariant};
use gtk::prelude::*;
use gtk::{gio, glib};

use crate::message_box;

const TITLE: &str = "Send Mail";
/// XP's words where no mail program is.
const NO_CLIENT: &str = "Could not perform this operation because the default mail client is not \
                         properly installed.";
const BODY: &str = "Your files are attached and ready to send with this message.";

/// Begin a message with `files` attached.
pub async fn send(owner: &gtk::Window, files: &[gio::File]) {
    let client = gio::AppInfo::default_for_uri_scheme("mailto");
    let sent = match client {
        Some(_) => compose(files).await,
        None => Err("no program opens mailto:".to_owned()),
    };
    if let Err(why) = sent {
        log!("cannot send mail: {why}");
        message_box::error(Some(owner), TITLE, NO_CLIENT, || {});
    }
}

/// The message's subject, as XP's: its files' names.
fn subject(files: &[gio::File]) -> String {
    let names: Vec<String> = files.iter().map(crate::file_ops::base_name).collect();
    format!("Emailing: {}", names.join(", "))
}

async fn compose(files: &[gio::File]) -> Result<(), String> {
    let fds = gio::UnixFDList::new();
    let mut attached = Vec::new();
    for path in files.iter().filter_map(gio::File::path) {
        let file: OwnedFd = File::open(&path)
            .map_err(|e| format!("{}: {e}", path.display()))?
            .into();
        attached.push(Handle(fds.append(file.as_fd()).map_err(|e| e.to_string())?));
    }
    let options = HashMap::from([
        ("subject", subject(files).to_variant()),
        ("body", BODY.to_variant()),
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

    #[test]
    fn subject_names_the_files() {
        let files = ["/x/a.txt", "/x/b.bmp"].map(gio::File::for_path);
        assert_eq!(subject(&files), "Emailing: a.txt, b.bmp");
    }
}
