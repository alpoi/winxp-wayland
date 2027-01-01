//! System dialogs: Run and Turn Off Computer. message_box.rs has the message boxes.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

use crate::open_dialog::{self, Kind};
use crate::{effects, launch_uri, message_box, spawn};

/// A check box (or radio button, once in a group), with an access key in its label. GTK stretches
/// the label over the whole control; XP's focus rectangle, which the GTK theme draws round the
/// label, goes round the text.
pub fn check_box(label: &str) -> gtk::CheckButton {
    let check = gtk::CheckButton::with_mnemonic(label);
    if let Some(label) = check.last_child() {
        label.set_halign(gtk::Align::Start);
        label.set_valign(gtk::Align::Center);
    }
    check
}

/// XP's Run dialog (shell32's RunFileDlg), laid out as XP's: each control at its place and size
/// in the 341x154 client area (dev/vm/xp.sh probe windows, tools/scenes/run). labwc puts the
/// window at the work area's bottom left, as XP does (compositor/labwc/rc.xml). `keyboard` says
/// whether it was opened from the keyboard.
pub fn run_dialog(app: &gtk::Application, keyboard: bool) {
    run_dialog_with(app, keyboard, None);
}

/// The Run dialog, with `command` filled in, or else the history's newest.
#[allow(deprecated)] // GtkComboBoxText, below
fn run_dialog_with(app: &gtk::Application, keyboard: bool, command: Option<&str>) {
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("Run")
        .resizable(false)
        .build();
    window.add_css_class("run-dialog");
    // Opened from the keyboard (Win+R, or the Start menu's keyboard), XP underlines the
    // access keys.
    window.set_mnemonics_visible(keyboard || !effects::set().hide_keys);
    message_box::follow_input(&window);

    let fixed = gtk::Fixed::new();
    fixed.set_size_request(341, 154);
    fixed.put(&static_icon("system-run", true), 11.0, 18.0);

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
    if let Some(command) = command.or(history.first().map(String::as_str)) {
        entry.set_text(command);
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
        let app = app.clone();
        move |_| {
            let (Some(w), Some(e)) = (window.upgrade(), entry.upgrade()) else {
                return;
            };
            let text = e.text();
            let command = text.trim();
            if command.is_empty() {
                w.close();
                return;
            }
            match run(command) {
                Ok(()) => {
                    save_history(command, &history);
                    w.close();
                }
                // XP hides the dialog while it says why, then shows it again, the command
                // selected; the history doesn't get it. Ours is a new one: shown again, GTK 4
                // leaves a window without its frame.
                Err((title, why)) => {
                    let (app, text) = (app.clone(), text.clone());
                    w.close();
                    message_box::error(None, &title, &why, move || {
                        run_dialog_with(&app, keyboard, Some(&text));
                    });
                }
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
            let Some(window) = window.upgrade() else {
                return;
            };
            let entry = entry.clone();
            let purpose = open_dialog::Purpose {
                title: "Browse",
                kinds: &[("Programs", Kind::Executables), ("All Files", Kind::All)],
                folder: glib::home_dir(),
                name: String::new(),
                from: "run",
                save: false,
            };
            open_dialog::open(window.upcast_ref(), purpose, move |path| {
                if let Some(entry) = entry.upgrade() {
                    browsed(&entry, path);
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
fn browsed(entry: &gtk::Entry, path: &std::path::Path) {
    let path = path.to_string_lossy();
    if path.contains(' ') {
        entry.set_text(&format!("\"{path}\""));
    } else {
        entry.set_text(&path);
    }
    entry.grab_focus();
}

/// An icon of the theme's in a dialog's static control. shell32's templates make theirs 32x33,
/// so XP stretches the icon (`stretched`, see `one_row_taller`). Without XP's
/// icons, the theme's, unstretched.
pub fn static_icon(name: &str, stretched: bool) -> gtk::Widget {
    static_gicon(&gio::ThemedIcon::new(name).upcast(), false, stretched)
}

/// `static_icon`, for an icon that isn't only a name, a `shortcut`'s with the arrow over it.
pub fn static_gicon(icon: &gio::Icon, shortcut: bool, stretched: bool) -> gtk::Widget {
    let display = gdk::Display::default().expect("display");
    let theme = gtk::IconTheme::for_display(&display);
    let texture = |icon: &gio::Icon| {
        theme
            .lookup_by_gicon(
                icon,
                32,
                1,
                gtk::TextDirection::None,
                gtk::IconLookupFlags::empty(),
            )
            .file()
            .and_then(|file| gdk::Texture::from_file(&file).ok())
            .filter(|t| stretched && t.width() == 32 && t.height() == 32)
    };
    let arrow = shortcut
        .then(|| texture(&gio::ThemedIcon::new("emblem-symbolic-link").upcast()))
        .flatten();
    // Only XP's own icons come in its sizes: a shortcut's may be any program's.
    let scaled = || {
        let icon = crate::desktop::pixbuf(&theme, icon, 32).filter(|_| shortcut && stretched)?;
        Some(gdk::Texture::for_pixbuf(&icon))
    };
    match texture(icon).or_else(scaled) {
        Some(texture) => {
            let picture = gtk::Picture::for_paintable(&one_row_taller(&texture, arrow.as_ref()));
            picture.set_can_shrink(false);
            picture.upcast()
        }
        None => {
            let image = gtk::Image::from_gicon(icon);
            image.set_pixel_size(32);
            image.upcast()
        }
    }
}

/// The icon theme's 32px icon in a static control of another size, which XP stretches it to.
pub fn icon_sized(icon: &gio::Icon, size: (i32, i32)) -> Option<gtk::Widget> {
    let theme = gtk::IconTheme::for_display(&gdk::Display::default()?);
    let icon = crate::desktop::pixbuf(&theme, icon, 32)?;
    let whole = (0, 0, icon.width(), icon.height());
    let icon = crate::stretched::stretched(&icon, whole, size);
    let picture = gtk::Picture::for_paintable(&gdk::Texture::for_pixbuf(&icon));
    picture.set_can_shrink(false);
    Some(picture.upcast())
}

/// An icon as it is, not stretched, with a shortcut's arrow over it.
pub fn with_arrow(icon: &impl IsA<gtk::Widget>) -> gtk::Widget {
    let arrow = gtk::Image::from_icon_name("emblem-symbolic-link");
    arrow.set_pixel_size(32);
    let overlay = gtk::Overlay::builder().child(icon).build();
    overlay.add_overlay(&arrow);
    overlay.upcast()
}

/// `static_icon`, stretched, for a picture of its size, a `shortcut`'s with the arrow over it.
pub fn static_texture(texture: &gdk::Texture, shortcut: bool) -> gtk::Widget {
    let arrow = shortcut
        .then(|| themed_texture("emblem-symbolic-link"))
        .flatten();
    let picture = gtk::Picture::for_paintable(&one_row_taller(texture, arrow.as_ref()));
    picture.set_can_shrink(false);
    picture.upcast()
}

/// The icon theme's 32px icon.
fn themed_texture(name: &str) -> Option<gdk::Texture> {
    let theme = gtk::IconTheme::for_display(&gdk::Display::default()?);
    let (none, flags) = (gtk::TextDirection::None, gtk::IconLookupFlags::empty());
    let found = theme.lookup_by_gicon(&gio::ThemedIcon::new(name), 32, 1, none, flags);
    let texture = gdk::Texture::from_file(&found.file()?).ok()?;
    Some(texture).filter(|t| t.width() == 32 && t.height() == 32)
}

/// The icon a row taller, as XP stretches it, with the `arrow` (of its size) over it: an icon
/// with an alpha channel has row 16 twice, one without (shell32's old ones), its last row. Done
/// here, as a GPU's nearest-neighbour sampling may pick the row before.
fn one_row_taller(texture: &gdk::Texture, arrow: Option<&gdk::Texture>) -> gdk::Texture {
    let format = gdk::MemoryFormat::R8g8b8a8;
    let pixels = |texture: &gdk::Texture| {
        let mut downloader = gdk::TextureDownloader::new(texture);
        downloader.set_format(format);
        let (bytes, stride) = downloader.download_bytes();
        (bytes.to_vec(), stride)
    };
    let (mut bytes, stride) = pixels(texture);
    if let Some((arrow, _)) = arrow.map(pixels).filter(|(_, s)| *s == stride) {
        // The arrow has no translucent pixels.
        for (under, over) in bytes.chunks_mut(4).zip(arrow.chunks(4)) {
            if over[3] == 255 {
                under.copy_from_slice(over);
            }
        }
    }
    let height = texture.height() as usize;
    let blended = bytes.chunks(4).any(|p| !matches!(p.last(), Some(0 | 255)));
    let row = if blended { 16 } else { height - 1 };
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
/// program, anything else is a command line. If it can't, the title and text of XP's error.
/// "sendto" is Send To's folder, which XP finds in the user's.
fn run(command: &str) -> Result<(), (String, String)> {
    let unquoted = command.trim_matches('"');
    if unquoted.eq_ignore_ascii_case("sendto") {
        launch_uri(&crate::desktop::send_to_dir().uri());
        return Ok(());
    }
    let path = match unquoted.strip_prefix('~') {
        Some(rest) => glib::home_dir().join(rest.trim_start_matches('/')),
        None => PathBuf::from(unquoted),
    };
    if glib::Uri::peek_scheme(unquoted).is_some() {
        return gio::AppInfo::launch_default_for_uri(unquoted, None::<&gio::AppLaunchContext>)
            .map_err(|e| {
                log!("cannot open {unquoted}: {e}");
                let text = format!("{unquoted}\n\nThe parameter is incorrect.");
                (unquoted.to_owned(), text)
            });
    }
    if path.is_absolute() && path.exists() && !is_executable_file(&path) {
        launch_uri(&gio::File::for_path(&path).uri());
        return Ok(());
    }
    glib::spawn_command_line_async(command).map_err(|e| {
        log!("cannot run {command}: {e}");
        let program = glib::shell_parse_argv(command)
            .ok()
            .and_then(|argv| argv.into_iter().next())
            .map_or_else(
                || unquoted.to_owned(),
                |program| program.to_string_lossy().into_owned(),
            );
        why_not_run(&program)
    })
}

/// The title and text of XP's error for a program that can't be started.
fn why_not_run(program: &str) -> (String, String) {
    let path = Path::new(program);
    let folder = path.parent();
    if let Some(folder) = folder.filter(|f| f.is_absolute() && !f.exists()) {
        let text = format!(
            "{} refers to a location that is unavailable. It could be on a hard drive on this \
             computer, or on a network. Check to make sure that the disk is properly inserted, or \
             that you are connected to the Internet or your network, and then try again. If it \
             still cannot be located, the information might have been moved to a different \
             location.",
            folder.display()
        );
        return ("Run".to_owned(), text);
    }
    let text = if path.is_absolute() && path.exists() {
        format!("{program}\n\nAccess is denied.")
    } else {
        format!(
            "Windows cannot find '{program}'. Make sure you typed the name correctly, and then \
             try again. To search for a file, click the Start button, and then click Search."
        )
    };
    (program.to_owned(), text)
}

pub fn is_executable_file(path: &std::path::Path) -> bool {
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
        log!("cannot save {}: {e}", file.display());
    }
}

/// Underline a dialog's access keys from the start, or once Alt is pressed, and from then on, as
/// XP does. GTK hides them again as Alt is let go. Gives whether they're shown, to hide them by.
pub fn keep_access_keys(window: &gtk::ApplicationWindow, shown: bool) -> Rc<Cell<bool>> {
    let shown = Rc::new(Cell::new(shown));
    window.set_mnemonics_visible(shown.get());
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed({
        let (window, shown) = (window.downgrade(), shown.clone());
        move |_, key, _, state| {
            let alt = matches!(key, gdk::Key::Alt_L | gdk::Key::Alt_R)
                || state.contains(gdk::ModifierType::ALT_MASK);
            if alt
                && !shown.replace(true)
                && let Some(window) = window.upgrade()
            {
                window.set_mnemonics_visible(true);
            }
            glib::Propagation::Proceed
        }
    });
    window.add_controller(keys);
    window.connect_mnemonics_visible_notify({
        let shown = shown.clone();
        move |window| {
            if window.is_mnemonics_visible() != shown.get() {
                window.set_mnemonics_visible(shown.get());
            }
        }
    });
    shown
}

/// Show a dialog's focus from the start, or once a key moves it, and from then on, as XP does.
/// GTK shows it from the start, and hides it at a click. Gives whether it's shown, to hide it by.
pub fn keep_focus(window: &gtk::ApplicationWindow, shown: bool) -> Rc<Cell<bool>> {
    window.set_focus_visible(shown);
    let shown = Rc::new(Cell::new(shown));
    let keep = {
        let shown = shown.clone();
        move |window: &gtk::ApplicationWindow| {
            if window.gets_focus_visible() {
                shown.set(true);
            } else if shown.get() {
                window.set_focus_visible(true);
            }
        }
    };
    keep(window);
    window.connect_focus_visible_notify(keep);
    shown
}

/// Have a button with the focus look the default one, however that came, and `ok` otherwise, as XP
/// does: GTK has it so only once the keyboard is used. Not a colour button, which has its own look.
pub fn default_follows_focus(window: &gtk::ApplicationWindow, ok: &gtk::Button) {
    let looks = RefCell::new(ok.downgrade());
    let ok = ok.downgrade();
    window.connect_focus_widget_notify(move |window| {
        let focused = gtk::prelude::GtkWindowExt::focus(window)
            .filter(|w| !w.is::<gtk::ToggleButton>() && !w.has_css_class("color-button"))
            .and_downcast::<gtk::Button>();
        let Some(button) = focused.or_else(|| ok.upgrade()) else {
            return;
        };
        if let Some(last) = looks.replace(button.downgrade()).upgrade() {
            last.remove_css_class("default");
        }
        button.add_css_class("default");
    });
}

/// Have Enter press `button` on a check box or radio button too, where GTK's would choose it.
pub fn enter_presses(choice: &gtk::CheckButton, button: &gtk::Button) {
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let button = button.downgrade();
    keys.connect_key_pressed(move |_, key, _, _| match button.upgrade() {
        Some(button) if matches!(key, gdk::Key::Return | gdk::Key::KP_Enter) => {
            button.emit_clicked();
            glib::Propagation::Stop
        }
        _ => glib::Propagation::Proceed,
    });
    choice.add_controller(keys);
}

/// Have a row of buttons be one stop for Tab, as a tool bar's, and the arrows move in it.
pub fn one_stop(buttons: &[gtk::Button]) {
    let all: Rc<[glib::WeakRef<gtk::Button>]> = buttons.iter().map(|b| b.downgrade()).collect();
    for (i, button) in buttons.iter().enumerate() {
        button.set_focusable(i == 0);
        button.set_focus_on_click(false);
        let all = all.clone();
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(move |_, key, _, _| {
            use gdk::Key;
            let enabled = |i: &usize| all[*i].upgrade().is_some_and(|b| b.is_sensitive());
            let to = match key {
                Key::Left | Key::Up => (0..i).rev().find(enabled),
                Key::Right | Key::Down => (i + 1..all.len()).find(enabled),
                _ => return glib::Propagation::Proceed,
            };
            if let Some(to) = to.and_then(|to| all[to].upgrade()) {
                to.set_focusable(true);
                to.grab_focus();
                if let Some(from) = all[i].upgrade() {
                    from.set_focusable(false);
                }
            }
            glib::Propagation::Stop
        });
        button.add_controller(keys);
    }
}

/// Have a combo box whose list is closed take keys as XP's does, where GTK's opens it: the arrows,
/// Home, End and a name's first letter choose, and Enter presses the dialog's default button.
pub fn combo_keys(combo: &gtk::DropDown) {
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed(|keys, key, _, state| {
        let combo = keys.widget().and_downcast::<gtk::DropDown>();
        let held = gdk::ModifierType::ALT_MASK | gdk::ModifierType::CONTROL_MASK;
        let Some(combo) = combo.filter(|_| !state.intersects(held)) else {
            return glib::Propagation::Proceed;
        };
        let root = combo.root();
        let in_list = (root.as_ref().and_then(|root| root.focus()))
            .is_some_and(|focus| focus.ancestor(gtk::Popover::static_type()).is_some());
        if in_list {
            return glib::Propagation::Proceed;
        }
        let count = combo.model().map_or(0, |model| model.n_items());
        let (at, last) = (combo.selected(), count.saturating_sub(1));
        let to = match key {
            gdk::Key::Up | gdk::Key::Left => at.saturating_sub(1),
            gdk::Key::Down | gdk::Key::Right => (at + 1).min(last),
            gdk::Key::Home => 0,
            gdk::Key::End => last,
            gdk::Key::Return | gdk::Key::KP_Enter => {
                let window = root.and_downcast::<gtk::Window>();
                if let Some(default) = window.and_then(|window| window.default_widget()) {
                    default.activate();
                }
                return glib::Propagation::Stop;
            }
            _ => {
                let typed = key.to_unicode().filter(|c| c.is_alphanumeric());
                let Some(typed) = typed.map(|c| c.to_lowercase().to_string()) else {
                    return glib::Propagation::Proceed;
                };
                let starts = |i: &u32| {
                    let item = combo.model().and_then(|model| model.item(*i));
                    item.and_downcast::<gtk::StringObject>()
                        .is_some_and(|item| item.string().to_lowercase().starts_with(&typed))
                };
                let after = (1..=count).map(|step| (at + step) % count);
                after.into_iter().find(starts).unwrap_or(at)
            }
        };
        combo.set_selected(to);
        glib::Propagation::Stop
    });
    combo.add_controller(keys);
}

pub fn close_on_escape(window: &gtk::ApplicationWindow) {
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

/// XP's Turn Off Computer dialog (msgina's): a 312x198 client area inside a 1px black border,
/// which msgina places centred across the screen and a third of the way down, 244,134 at
/// 800x600 (dev/vm/xp.sh probe windows, tools/scenes/turn-off). XP covers the screen beneath it
/// with a window that takes every click; ours is a full-screen overlay layer surface,
/// transparent around the dialog, that holds the keyboard.
pub fn turn_off_dialog(app: &gtk::Application) {
    if app
        .windows()
        .iter()
        .any(|w| w.has_css_class("turn-off-dialog"))
    {
        return;
    }
    let window = gtk::ApplicationWindow::new(app);
    window.add_css_class("turn-off-dialog");
    window.init_layer_shell();
    window.set_namespace(Some("winxp-turn-off"));
    window.set_layer(Layer::Overlay);
    for edge in [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom] {
        window.set_anchor(edge, true);
    }
    // Over the taskbar too.
    window.set_exclusive_zone(-1);
    window.set_keyboard_mode(KeyboardMode::Exclusive);
    let display = gdk::Display::default().expect("display");
    let monitor = display.monitors().item(0).and_downcast::<gdk::Monitor>();
    window.set_monitor(monitor.as_ref());
    let screen = monitor.map_or(gdk::Rectangle::new(0, 0, 800, 600), |m| m.geometry());

    let dialog = gtk::Fixed::new();
    dialog.add_css_class("dialog");
    // The border box: the client area and its border.
    dialog.set_size_request(314, 200);

    // msgina asks for "Franklin Gothic" 14pt, which GDI gives as Arial (style.css).
    let title = gtk::Label::builder()
        .label("Turn off computer")
        .xalign(0.0)
        .css_classes(["title"])
        .build();
    title.set_size_request(243, 42);
    dialog.put(&title, 11.0, 0.0);
    let flag = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    flag.add_css_class("flag");
    flag.set_size_request(48, 42);
    dialog.put(&flag, 264.0, 0.0);

    let close = {
        let window = window.downgrade();
        move || {
            if let Some(w) = window.upgrade() {
                w.close();
            }
        }
    };
    // Each button's 33x33 bitmap, and its label centred below it, 75 wide.
    let actions = [
        ("_Stand By", "stand-by", 54.0, "systemctl suspend"),
        ("T_urn Off", "turn-off", 140.0, "systemctl poweroff"),
        ("_Restart", "restart", 225.0, "systemctl reboot"),
    ];
    let mut buttons = Vec::new();
    for (text, name, x, command) in actions {
        let button = gtk::Button::builder()
            .css_classes(["action", name])
            .cursor(&gdk::Cursor::from_name("pointer", None).expect("cursor"))
            .build();
        button.set_size_request(33, 33);
        button.connect_clicked({
            let close = close.clone();
            move |_| {
                close();
                spawn(command);
            }
        });
        dialog.put(&button, x, 80.0);
        let label = gtk::Label::with_mnemonic(text);
        label.set_mnemonic_widget(Some(&button));
        label.add_css_class("action-label");
        label.set_size_request(75, 13);
        dialog.put(&label, x - 21.0, 119.0);
        let access = text.split('_').nth(1).and_then(|s| s.chars().next());
        buttons.push((button, access.map(|c| c.to_ascii_lowercase())));
    }

    // XP gives Stand By the focus, which lights it as the pointer would.
    let stand_by = buttons[0].0.clone();

    let cancel = gtk::Button::with_label("Cancel");
    cancel.add_css_class("cancel");
    cancel.set_size_request(60, 20);
    cancel.connect_clicked({
        let close = close.clone();
        move |_| close()
    });
    dialog.put(&cancel, 242.0, 167.0);

    // As in any Win32 dialog without an edit, a button's access key alone presses it, and Esc
    // cancels.
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(move |_, key, _, state| {
        if key == gdk::Key::Escape {
            close();
            return glib::Propagation::Stop;
        }
        if state.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SUPER_MASK) {
            return glib::Propagation::Proceed;
        }
        let typed = key.to_unicode().map(|c| c.to_ascii_lowercase());
        match buttons
            .iter()
            .find(|(_, access)| typed.is_some() && *access == typed)
        {
            Some((button, _)) => {
                button.emit_clicked();
                glib::Propagation::Stop
            }
            None => glib::Propagation::Proceed,
        }
    });
    window.add_controller(keys);

    let fixed = gtk::Fixed::new();
    fixed.put(
        &dialog,
        f64::from((screen.width() - 312) / 2),
        f64::from((screen.height() - 198) / 3),
    );
    window.set_child(Some(&fixed));
    window.set_mnemonics_visible(!effects::set().hide_keys);
    window.present();
    stand_by.grab_focus();
}
