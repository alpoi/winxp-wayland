//! Print, in a file's menu: `lp` on the default printer, as XP's verb prints without asking.

use std::ffi::OsStr;

use gtk::prelude::*;
use gtk::{gio, glib};

use crate::{launch_uri, message_box};

/// Where printers are added: CUPS' own pages.
const ADD_PRINTER: &str = "http://localhost:631/admin";

/// Run `command`, and give what it printed, or why it failed.
async fn output(command: &[&OsStr]) -> Result<String, String> {
    let flags = gio::SubprocessFlags::STDOUT_PIPE | gio::SubprocessFlags::STDERR_PIPE;
    let process = gio::Subprocess::newv(command, flags).map_err(|e| e.to_string())?;
    let (out, err) = process
        .communicate_utf8_future(None)
        .await
        .map_err(|e| e.to_string())?;
    if process.is_successful() {
        Ok(out.unwrap_or_default().into())
    } else {
        Err(err.unwrap_or_default().trim().to_owned())
    }
}

/// Whether there's a printer. Without CUPS there's none.
async fn has_printer() -> bool {
    output(&["lpstat".as_ref(), "-e".as_ref()])
        .await
        .is_ok_and(|printers| !printers.trim().is_empty())
}

/// Print `files`. With no printer, ask to add one, as XP's Notepad does.
pub async fn print(owner: &gtk::Window, files: &[gio::File]) {
    if !has_printer().await {
        // In two lines, as in comdlg32's own box, narrower than a MessageBox can be.
        let text = "Before you can perform printer-related tasks such as page setup or printing a \n\
                    document, you need to install a printer. Do you want to install a printer now?";
        if message_box::yes_themed(owner, "Print", text).await {
            launch_uri(ADD_PRINTER);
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
