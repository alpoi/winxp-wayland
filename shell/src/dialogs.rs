//! System dialogs: Run and Turn Off Computer.

use std::path::PathBuf;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};

use crate::{launch_uri, spawn};

/// XP's Run dialog (shell32's RunFileDlg), laid out as XP's: each control at its place and size
/// in the 341x154 client area (dev/vm/xp.sh probe windows, tools/scenes/run). labwc puts the
/// window at the work area's bottom left, as XP does (compositor/labwc/rc.xml). `keyboard` says
/// whether it was opened from the keyboard.
#[allow(deprecated)] // GtkComboBoxText, below
pub fn run_dialog(app: &gtk::Application, keyboard: bool) {
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("Run")
        .resizable(false)
        .build();
    window.add_css_class("run-dialog");
    // Opened from the keyboard (Win+R, or the Start menu's keyboard), XP underlines the
    // access keys.
    window.set_mnemonics_visible(keyboard);

    let fixed = gtk::Fixed::new();
    fixed.set_size_request(341, 154);
    fixed.put(&run_icon(), 11.0, 18.0);

    // Broken where XP wraps it in its 273px: a wrapping label would make the layout as tall as
    // the label is at its narrowest.
    let prompt = gtk::Label::builder()
        .label(
            "Type the name of a program, folder, document, or\n\
             Internet resource, and Windows will open it for you.",
        )
        .xalign(0.0)
        .yalign(0.0)
        .build();
    prompt.set_size_request(273, 29);
    fixed.put(&prompt, 54.0, 18.0);

    // The history, newest first, as XP's RunMRU: the newest is filled in, selected. GTK 4 has
    // no editable combo box but this deprecated one.
    let combo = gtk::ComboBoxText::with_entry();
    combo.set_size_request(275, 21);
    // XP's button works with no history too.
    combo.set_button_sensitivity(gtk::SensitivityType::On);
    let history = load_history();
    for command in &history {
        combo.append_text(command);
    }
    let entry = combo
        .child()
        .and_downcast::<gtk::Entry>()
        .expect("a combo box with an entry");
    entry.set_activates_default(true);
    if let Some(newest) = history.first() {
        entry.set_text(newest);
    }
    let open = gtk::Label::with_mnemonic("_Open:");
    open.set_mnemonic_widget(Some(&entry));
    open.set_xalign(0.0);
    fixed.put(&open, 11.0, 63.0);
    fixed.put(&combo, 54.0, 60.0);

    let button = |label: &str, x: f64| {
        let button = gtk::Button::with_mnemonic(label);
        button.set_size_request(75, 23);
        fixed.put(&button, x, 114.0);
        button
    };
    let ok = button("OK", 93.0);
    let cancel = button("Cancel", 174.0);
    let browse = button("_Browse...", 255.0);

    ok.connect_clicked({
        let window = window.downgrade();
        let entry = entry.downgrade();
        move |_| {
            if let (Some(w), Some(e)) = (window.upgrade(), entry.upgrade()) {
                let text = e.text();
                let command = text.trim();
                if !command.is_empty() {
                    run(command);
                    save_history(command, &history);
                }
                w.close();
            }
        }
    });
    cancel.connect_clicked({
        let window = window.downgrade();
        move |_| {
            if let Some(w) = window.upgrade() {
                w.close();
            }
        }
    });
    browse.connect_clicked({
        let window = window.downgrade();
        let entry = entry.downgrade();
        move |_| {
            let entry = entry.clone();
            let dialog = gtk::FileDialog::builder()
                .title("Browse")
                .accept_label("Open")
                .build();
            let parent = window.upgrade();
            dialog.open(parent.as_ref(), gio::Cancellable::NONE, move |file| {
                if let (Ok(file), Some(entry)) = (file, entry.upgrade()) {
                    browsed(&entry, &file);
                }
            });
        }
    });
    close_on_escape(&window);

    window.set_child(Some(&fixed));
    window.set_default_widget(Some(&ok));
    window.present();
    entry.grab_focus();
}

/// Fill the Run dialog's entry with the file chosen with Browse. XP quotes a path with spaces,
/// so it runs as one program.
fn browsed(entry: &gtk::Entry, file: &gio::File) {
    let Some(path) = file.path() else {
        return;
    };
    let path = path.to_string_lossy();
    if path.contains(' ') {
        entry.set_text(&format!("\"{path}\""));
    } else {
        entry.set_text(&path);
    }
    entry.grab_focus();
}

/// XP's Run icon (shell32's 25, the theme's system-run), which XP stretches to its 32x33 static
/// by nearest neighbour, doubling row 16. Without XP's icons, the theme's, unstretched.
fn run_icon() -> gtk::Widget {
    let display = gdk::Display::default().expect("display");
    let theme = gtk::IconTheme::for_display(&display);
    let icon = theme.lookup_icon(
        "system-run",
        &[],
        32,
        1,
        gtk::TextDirection::None,
        gtk::IconLookupFlags::empty(),
    );
    let texture = icon
        .file()
        .and_then(|file| gdk::Texture::from_file(&file).ok())
        .filter(|t| t.width() == 32 && t.height() == 32);
    match texture {
        Some(texture) => {
            let picture = gtk::Picture::for_paintable(&double_row(&texture, 16));
            picture.set_can_shrink(false);
            picture.upcast()
        }
        None => gtk::Image::builder()
            .icon_name("system-run")
            .pixel_size(32)
            .build()
            .upcast(),
    }
}

/// The texture with row `row` drawn twice, as XP stretches a bitmap a row taller: done here,
/// as a GPU's nearest-neighbour sampling may pick the row before.
fn double_row(texture: &gdk::Texture, row: usize) -> gdk::Texture {
    let mut downloader = gdk::TextureDownloader::new(texture);
    let format = gdk::MemoryFormat::R8g8b8a8;
    downloader.set_format(format);
    let (bytes, stride) = downloader.download_bytes();
    let height = texture.height() as usize;
    let mut out = Vec::with_capacity(stride * (height + 1));
    for y in 0..height {
        let line = &bytes[y * stride..(y + 1) * stride];
        out.extend_from_slice(line);
        if y == row {
            out.extend_from_slice(line);
        }
    }
    gdk::MemoryTexture::new(
        texture.width(),
        texture.height() + 1,
        format,
        &glib::Bytes::from_owned(out),
        stride,
    )
    .upcast()
}

/// Run what the Run dialog was given: a URI or an existing file or folder opens in its
/// program, anything else is a command line.
fn run(command: &str) {
    let unquoted = command.trim_matches('"');
    let path = match unquoted.strip_prefix('~') {
        Some(rest) => glib::home_dir().join(rest.trim_start_matches('/')),
        None => PathBuf::from(unquoted),
    };
    if glib::Uri::peek_scheme(unquoted).is_some() {
        launch_uri(unquoted);
    } else if path.is_absolute() && path.exists() && !is_executable_file(&path) {
        launch_uri(&gio::File::for_path(&path).uri());
    } else {
        spawn(command);
    }
}

fn is_executable_file(path: &std::path::Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// XP keeps 26 commands (RunMRU's a to z).
const HISTORY_LEN: usize = 26;

fn history_file() -> PathBuf {
    glib::user_state_dir().join("winxp-shell/run-history")
}

fn load_history() -> Vec<String> {
    std::fs::read_to_string(history_file())
        .map(|s| {
            s.lines()
                .filter(|l| !l.is_empty())
                .map(String::from)
                .collect()
        })
        .unwrap_or_default()
}

fn save_history(command: &str, old: &[String]) {
    let lines: Vec<&str> = std::iter::once(command)
        .chain(old.iter().map(String::as_str).filter(|c| *c != command))
        .take(HISTORY_LEN)
        .collect();
    let file = history_file();
    let saved = file
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&file, lines.join("\n") + "\n"));
    if let Err(e) = saved {
        eprintln!("winxp-shell: cannot save {}: {e}", file.display());
    }
}

fn close_on_escape(window: &gtk::ApplicationWindow) {
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed({
        let window = window.downgrade();
        move |_, key, _, _| {
            if key == gdk::Key::Escape
                && let Some(w) = window.upgrade()
            {
                w.close();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        }
    });
    window.add_controller(keys);
}

/// Placeholder for the full-screen "Turn off computer" dialog. The XP version also fades the
/// desktop behind it to grayscale (phase 4).
pub fn turn_off_dialog(app: &gtk::Application) {
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("Turn off computer")
        .resizable(false)
        .build();
    window.add_css_class("turn-off-dialog");

    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 24);
    let actions: [(&str, Option<&str>); 4] = [
        ("Stand By", Some("systemctl suspend")),
        ("Turn Off", Some("systemctl poweroff")),
        ("Restart", Some("systemctl reboot")),
        ("Cancel", None),
    ];
    for (label, command) in actions {
        let button = gtk::Button::with_label(label);
        let window = window.downgrade();
        button.connect_clicked(move |_| {
            if let Some(w) = window.upgrade() {
                w.close();
            }
            if let Some(command) = command {
                spawn(command);
            }
        });
        buttons.append(&button);
    }

    window.set_child(Some(&buttons));
    window.present();
}
