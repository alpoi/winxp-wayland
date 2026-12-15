//! Original Luna bitmaps, when the user has extracted them from their own copy of Windows XP
//! with tools/extract-assets. They live in a `winxp/luna` folder on XDG_DATA_DIRS (winxp-session
//! puts the assets folder there) and are never shipped. Without them the look-alike styles in
//! style.css are used.
//!
//! extract-assets stores each image already fitted to the taskbar's 30 rows, exactly as XP
//! stretches and tiles it, so they are drawn here unscaled vertically. (GTK's border-image can't
//! do this: it never draws a nine-slice's middle.)

use std::path::{Path, PathBuf};

use gtk::{gdk, glib};

fn dir() -> Option<PathBuf> {
    std::iter::once(glib::user_data_dir())
        .chain(glib::system_data_dirs())
        .map(|d| d.join("winxp/luna"))
        .find(|d| d.is_dir())
}

/// The Start button's flag, if extracted.
pub fn start_flag() -> Option<PathBuf> {
    dir()
        .map(|d| d.join("start-flag.png"))
        .filter(|p| p.is_file())
}

/// Style the taskbar with the extracted bitmaps, over the look-alike styles.
pub fn load_css(display: &gdk::Display) {
    let Some(dir) = dir() else {
        return;
    };
    let Some(css) = css(&dir) else {
        eprintln!(
            "winxp-shell: {} is incomplete; using look-alikes",
            dir.display()
        );
        return;
    };
    let provider = gtk::CssProvider::new();
    provider.load_from_string(&css);
    gtk::style_context_add_provider_for_display(
        display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
    );
}

/// CSS for all the taskbar's images, or None if any is missing.
fn css(dir: &Path) -> Option<String> {
    let url = |file: &str| -> Option<String> {
        let path = dir.join(file);
        path.is_file().then_some(())?;
        let uri = glib::filename_to_uri(&path, None).ok()?;
        Some(format!("url(\"{uri}\")"))
    };
    let taskbar = url("taskbar.png")?;
    let start = url("start.png")?;
    let start_hover = url("start-hover.png")?;
    let start_pressed = url("start-pressed.png")?;
    let (tray_left, tray_middle, tray_right) = (
        url("tray-left.png")?,
        url("tray-middle.png")?,
        url("tray-right.png")?,
    );
    Some(format!(
        "
.taskbar {{
  background: {taskbar} repeat-x;
}}
.start-button {{
  background: {start} no-repeat;
  box-shadow: none;
  border-radius: 0;
}}
.start-button:hover {{ background-image: {start_hover}; }}
.start-button:active, .start-button.open {{ background-image: {start_pressed}; }}

/* The tray's middle stretches between its 34px left and 10px right ends (SizingMargins). Its
   first 9 columns are transparent, so the visible edge is 9px into the box. */
.tray {{
  background-image: {tray_left}, {tray_right}, {tray_middle};
  background-repeat: no-repeat;
  background-position: left top, right top, 34px top;
  background-size: auto, auto, calc(100% - 44px) 100%;
  background-color: transparent;
  box-shadow: none;
}}
"
    ))
}
