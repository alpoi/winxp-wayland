//! winxp-shell: the taskbar, Start menu and system dialogs for winxp-wayland.
//!
//! Runs as a single instance. Later invocations such as `winxp-shell --start-menu`
//! (bound to keys in labwc's rc.xml) forward their arguments to the running instance.

#[macro_use]
mod log;

mod all_programs;
mod background;
mod balloon;
mod browse;
mod change_icon;
mod clock;
mod color_button;
mod color_dialog;
mod columns;
mod desktop;
mod desktop_grid;
mod desktop_icon;
mod desktop_items;
mod details;
mod dialogs;
mod display_appearance;
mod display_properties;
mod display_saver;
mod display_settings;
mod display_themes;
mod drives;
mod effects;
mod extraction_wizard;
mod file_clipboard;
mod file_ops;
mod file_progress;
mod file_properties;
mod file_types;
mod file_view;
mod font_smoothing;
mod group_box;
mod group_menu;
mod hot_key;
mod icon_file;
mod idle;
mod luna;
mod mail;
mod message_box;
mod notifications;
mod open_dialog;
mod open_with;
mod outputs;
mod own_icons;
mod own_names;
mod photo_layouts;
mod photo_lists;
mod photo_wizard;
mod pins;
mod popup_menu;
mod print;
mod properties;
mod recent;
mod recycle_bin;
mod rename_box;
mod run_as;
mod screen_saver;
mod send_pictures;
mod shortcut;
mod shortcut_fields;
mod shortcut_properties;
mod shortcut_start;
mod shortcut_wizard;
mod slider;
mod spin_box;
mod start_menu;
mod stretched;
mod switcher;
mod tall_menu;
mod taskbar;
mod tasks;
mod themes;
mod thumbnails;
mod tiled;
mod toplevels;
mod tray;
mod tray_area;
mod tray_icons;
mod tree;
mod truncated;
mod undo;
mod unzip;
mod usage;
mod user_box;
mod web_document;
mod wizard;
mod zip_folder;

use std::cell::OnceCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};

const APP_ID: &str = "org.winxp_wayland.Shell";

struct Shell {
    start_menu: Rc<start_menu::StartMenu>,
    tasks: tasks::Tasks,
    switcher: Rc<switcher::Switcher>,
}

fn main() -> glib::ExitCode {
    let app = gtk::Application::builder()
        .application_id(APP_ID)
        .flags(gio::ApplicationFlags::HANDLES_COMMAND_LINE)
        .build();

    let shell: Rc<OnceCell<Shell>> = Rc::new(OnceCell::new());

    // Startup runs only in the primary instance.
    app.connect_startup({
        let shell = shell.clone();
        move |app| {
            font_rendering();
            icon_theme();
            keep_focus_visible();
            load_css();
            outputs::start();
            screen_saver::start();
            desktop::build(app);
            let start_menu = Rc::new(start_menu::StartMenu::new(app));
            let tasks = taskbar::build(app, start_menu.clone());
            let switcher = Rc::new(switcher::Switcher::new(app, tasks.clone()));
            let _ = shell.set(Shell {
                start_menu,
                tasks,
                switcher,
            });
        }
    });

    // Runs in the primary instance for its own arguments and for every forwarded invocation.
    app.connect_command_line(move |app, cmdline| {
        let args: Vec<String> = cmdline
            .arguments()
            .iter()
            .skip(1)
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let Some(shell) = shell.get() else {
            return glib::ExitCode::FAILURE;
        };
        match args.first().map(String::as_str) {
            None => {}
            Some("--start-menu") => shell.start_menu.toggle(true),
            // From labwc: a shortcut's hot key, whose window isn't open.
            Some("--hotkey") => desktop::open_hot_key(args.get(1).map_or("", String::as_str)),
            Some("--run") => dialogs::run_dialog(app, true),
            Some("--turn-off") => dialogs::turn_off_dialog(app),
            Some("--explore") => launch_uri(&home_uri()),
            // Alt+Tab and Alt+Shift+Tab, from labwc's rc.xml.
            Some("--switch") => shell
                .switcher
                .step(args.get(1).map(String::as_str) != Some("previous")),
            // From labwc's rc.xml, with the window's corner or the pointer (window-menu.patch).
            Some("--window-menu") => window_menu(&shell.tasks, &args[1..]),
            // For dev/vm/ctl tree: prints to the invoking process's stdout.
            Some("--tree") => cmdline.print_literal(&tree::dump()),
            Some("--lock" | "--task-manager") => {
                log!("{} is not implemented yet", args[0]);
            }
            Some(other) => {
                log!("unknown option {other}");
                return glib::ExitCode::FAILURE;
            }
        }
        glib::ExitCode::SUCCESS
    });

    app.run()
}

/// `--window-menu key|icon|title X Y`: the active window's menu at X, Y on the screen.
fn window_menu(tasks: &tasks::Tasks, args: &[String]) {
    let from = match args.first().map(String::as_str) {
        Some("key") => tasks::MenuFrom::Keys,
        Some("icon") => tasks::MenuFrom::Icon,
        Some("title") => tasks::MenuFrom::Title,
        _ => return log!("--window-menu needs key, icon or title, X and Y"),
    };
    let at: Vec<f64> = args[1..].iter().filter_map(|a| a.parse().ok()).collect();
    if let (&[x, y], Some(surface)) = (at.as_slice(), desktop::surface()) {
        tasks.window_menu(from, &surface, x, y);
    }
}

/// Render text the way XP does: grayscale antialiasing with full hinting, whatever the
/// desktop's font settings say, until Effects sets ClearType (font_smoothing.rs).
fn font_rendering() {
    let Some(settings) = gtk::Settings::default() else {
        return;
    };
    // Without this, GTK picks its own font settings and ignores the ones below.
    settings.set_gtk_font_rendering(gtk::FontRendering::Manual);
    settings.set_gtk_xft_antialias(1);
    settings.set_gtk_xft_hinting(1);
    settings.set_gtk_xft_hintstyle(Some(HINT_STYLE));
    settings.set_gtk_xft_rgba(Some("none"));
    settings.set_gtk_hint_font_metrics(true);
}

/// XP draws the focus rectangle for as long as the keyboard is used; GTK hides it after 3 s.
fn keep_focus_visible() {
    if let Some(settings) = gtk::Settings::default() {
        settings.set_property("gtk-keyboard-focus-visible-timeout", 0);
    }
}

const HINT_STYLE: &str = "hintfull";

/// Use XP's own icons when the user has extracted them (tools/extract-assets); the theme falls
/// back to Adwaita for the rest.
fn icon_theme() {
    let extracted = std::iter::once(glib::user_data_dir())
        .chain(glib::system_data_dirs())
        .any(|d| d.join("icons/winxp/index.theme").is_file());
    if extracted && let Some(settings) = gtk::Settings::default() {
        settings.set_gtk_icon_theme_name(Some("winxp"));
    }
    own_icons::look_here();
}

fn load_css() {
    let display = gdk::Display::default().expect("no display");
    let provider = gtk::CssProvider::new();
    provider.load_from_string(include_str!("../data/style.css"));
    gtk::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    luna::load_css(&display);
    effects::start();
}

/// Open `uri` in its default program, asking which if a file has none.
pub fn launch_uri(uri: &str) {
    open_with::open(None, uri);
}

pub fn spawn(command: &str) {
    if let Err(e) = glib::spawn_command_line_async(command) {
        log!("cannot run {command}: {e}");
    }
}

pub fn home_uri() -> String {
    gio::File::for_path(glib::home_dir()).uri().to_string()
}

/// A file of the shell's state, in `$XDG_STATE_HOME/winxp-wayland/`.
pub fn state_path(name: &str) -> std::path::PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| glib::home_dir().join(".local/state"))
        .join("winxp-wayland")
        .join(name)
}

/// A file of the user's settings, in `$XDG_CONFIG_HOME/winxp-wayland/`.
pub fn config_path(name: &str) -> std::path::PathBuf {
    glib::user_config_dir().join("winxp-wayland").join(name)
}

pub fn save_state(path: &std::path::Path, text: &str) {
    let saved = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .map_err(|e| e.to_string())
        .and_then(|()| glib::file_set_contents(path, text.as_bytes()).map_err(|e| e.to_string()));
    if let Err(e) = saved {
        log!("cannot save {}: {e}", path.display());
    }
}
