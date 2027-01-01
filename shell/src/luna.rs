//! Original Luna bitmaps, when the user has extracted them from their own copy of Windows XP
//! with tools/extract-assets. They live in a `winxp/luna` folder on XDG_DATA_DIRS (winxp-session
//! puts the assets folder there) and are never shipped. Without them the look-alike styles in
//! style.css are used.
//!
//! extract-assets stores each image already fitted to the taskbar's 30 rows, exactly as XP
//! stretches and tiles it, so they are drawn here unscaled vertically. (GTK's border-image can't
//! do this: it never draws a nine-slice's middle.)

use std::path::{Path, PathBuf};

use gtk::gdk_pixbuf::Pixbuf;
use gtk::prelude::*;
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

/// The frames of the progress dialog's animation of a job (file_progress.rs), stacked by
/// extract-assets, `height` tall. None if not extracted.
pub fn animation(job: &str, height: i32) -> Vec<gdk::Texture> {
    let Some(strip) =
        dir().and_then(|d| gdk::Texture::from_filename(d.join(format!("file-{job}.png"))).ok())
    else {
        return Vec::new();
    };
    let format = gdk::MemoryFormat::R8g8b8a8;
    let mut downloader = gdk::TextureDownloader::new(&strip);
    downloader.set_format(format);
    let (bytes, stride) = downloader.download_bytes();
    bytes
        .chunks_exact(stride * height as usize)
        .map(|frame| {
            let frame = glib::Bytes::from(frame);
            gdk::MemoryTexture::new(strip.width(), height, format, &frame, stride).upcast()
        })
        .collect()
}

/// The Create Shortcut wizard's picture, from appwiz.cpl.
pub fn shortcut_wizard() -> Option<gdk::Texture> {
    gdk::Texture::from_filename(dir()?.join("shortcut-wizard.png")).ok()
}

/// The Extraction Wizard's pictures, from zipfldr.dll: its first page's `side`, and the others'
/// `header` and `folder`.
pub fn zip_wizard(name: &str) -> Option<gdk::Texture> {
    gdk::Texture::from_filename(dir()?.join(format!("zip-wizard-{name}.png"))).ok()
}

/// The Photo Printing Wizard's pictures, from photowiz.dll: its first and last pages' `side`, and
/// the others' `header`.
pub fn photo_wizard(name: &str) -> Option<gdk::Texture> {
    gdk::Texture::from_filename(dir()?.join(format!("photo-wizard-{name}.png"))).ok()
}

/// Its thumbnail of a layout.
pub fn photo_layout(name: &str) -> Option<Pixbuf> {
    Pixbuf::from_file(dir()?.join(format!("photo-layout-{name}.gif"))).ok()
}

/// A check box ([Button.Checkbox]), not checked and checked, from the Qt style's bitmaps: four
/// states of each, stacked.
pub fn check_boxes(size: i32) -> Option<[Pixbuf; 2]> {
    let strip = Pixbuf::from_file(dir()?.join("qt/check.png")).ok()?;
    (strip.width() == size && strip.height() >= 5 * size)
        .then(|| [0, 4].map(|frame| strip.new_subpixbuf(0, frame * size, size, size)))
}

/// A tree view's buttons ([TreeView.Glyph]), from the Qt style's bitmaps: the plus above the minus.
pub fn tree_button() -> Option<Pixbuf> {
    Pixbuf::from_file(dir()?.join("qt/tree-button.png")).ok()
}

/// A list's header ([Header.HeaderItem]), from the Qt style's bitmaps, its states below each other:
/// details.rs.
pub fn list_header() -> Option<Pixbuf> {
    Pixbuf::from_file(dir()?.join("qt/header.png")).ok()
}

/// The Open dialog's places bar ([Placesbar::Toolbar]): open_dialog.rs.
pub fn open_places() -> Option<gdk::Texture> {
    gdk::Texture::from_filename(dir()?.join("open-places.png")).ok()
}

/// One of its tool bar's images, from shell32.dll.
pub fn open_tool(name: &str) -> Option<Pixbuf> {
    Pixbuf::from_file(dir()?.join(format!("open-{name}.png"))).ok()
}

/// The folder its thumbnails of folders are on, from shell32.dll: thumbnails.rs.
pub fn open_folder() -> Option<Pixbuf> {
    Pixbuf::from_file(dir()?.join("open-folder.png")).ok()
}

/// The group box's bitmap ([Button.GroupBox]), its magenta transparent: group_box.rs.
pub fn group_box() -> Option<gdk::Texture> {
    gdk::Texture::from_filename(dir()?.join("group-box.png")).ok()
}

/// The page of a tab ([Tab.Body]), from the GTK theme's bitmaps: group_box.rs.
pub fn tab_body() -> Option<gdk::Texture> {
    gdk::Texture::from_filename(dir()?.join("gtk/tab-body.png")).ok()
}

/// The same, for cairo: slider.rs.
pub fn tab_page() -> Option<Pixbuf> {
    Pixbuf::from_file(dir()?.join("gtk/tab-body.png")).ok()
}

/// All Programs' and its menus' frame ([StartMenu::Toolbar]), which all_programs.rs stretches.
pub fn start_group() -> Option<gdk::Texture> {
    gdk::Texture::from_filename(dir()?.join("start-group.png")).ok()
}

/// The monitor Display Properties shows the background on, from themeui.dll.
pub fn display_monitor() -> Option<gdk::Texture> {
    gdk::Texture::from_filename(dir()?.join("display-monitor.png")).ok()
}

/// The same with the desktop that's drawn on its screen, which its Settings tab shrinks:
/// display_settings.rs.
pub fn display_screen() -> Option<Pixbuf> {
    Pixbuf::from_file(dir()?.join("display-monitor.png")).ok()
}

/// A bitmap of labwc's window frames, or the GTK theme's or the Qt style's controls: display_appearance.rs.
pub fn frame_part(name: &str) -> Option<Pixbuf> {
    let (luna, name) = (dir()?, format!("{name}.png"));
    let frames = luna.join("../../themes/Luna-Blue/labwc");
    [frames, luna.join("gtk"), luna.join("qt")]
        .iter()
        .find_map(|folder| Pixbuf::from_file(folder.join(&name)).ok())
}

/// The logo the Windows XP screen saver shows, from logon.scr.
pub fn saver_logo() -> Option<Pixbuf> {
    Pixbuf::from_file(dir()?.join("saver-logo.png")).ok()
}

/// The Settings tab's colours, from themeui.dll too.
pub fn display_colors() -> Option<Pixbuf> {
    Pixbuf::from_file(dir()?.join("display-colors.png")).ok()
}

/// A trackbar's part, from the Qt style's bitmaps: its channel ("track"), or its thumb pointing
/// "down", its states below each other (slider.rs).
pub fn slider(part: &str) -> Option<Pixbuf> {
    Pixbuf::from_file(dir()?.join(format!("qt/slider-{part}.png"))).ok()
}

/// One of Taskbar and Start Menu Properties' previews, from explorer.exe.
pub fn properties_preview(name: &str) -> Option<PathBuf> {
    dir()
        .map(|d| d.join(format!("properties-{name}.png")))
        .filter(|p| p.is_file())
}

/// The tray's middle, which XP stretches between its ends (see .tray in taskbar_css). Only when
/// the taskbar's other bitmaps are there too, as its CSS is all or nothing.
pub fn tray_middle() -> Option<gdk::Texture> {
    let dir = dir()?;
    taskbar_css(&dir)?;
    gdk::Texture::from_filename(dir.join("tray-middle.png")).ok()
}

/// The task buttons' frames ([TaskBand::Toolbar.Button]), fitted to the taskbar's 30 rows by
/// extract-assets; tasks.rs stretches their middle columns.
pub struct TaskFrames {
    pub normal: gdk::Texture,
    pub hot: gdk::Texture,
    pub pressed: gdk::Texture,
    /// The active window's button.
    pub checked: gdk::Texture,
    pub checked_hot: gdk::Texture,
    /// A button that wants attention ([TaskBand.FlashButton]), lit by a flash.
    pub flash: gdk::Texture,
}

pub fn task_frames() -> Option<TaskFrames> {
    let dir = dir()?;
    let load = |name: &str| gdk::Texture::from_filename(dir.join(format!("task-{name}.png"))).ok();
    Some(TaskFrames {
        normal: load("normal")?,
        hot: load("hot")?,
        pressed: load("pressed")?,
        checked: load("checked")?,
        checked_hot: load("checked-hot")?,
        flash: load("flash")?,
    })
}

/// A task group's menu ([TaskBandGroupMenu::Toolbar]): its frame, tiled by group_menu.rs, and
/// its items' backgrounds, fitted to their 26 rows by extract-assets.
pub struct GroupMenuFrames {
    pub menu: gdk::Texture,
    pub hot: gdk::Texture,
    pub pressed: gdk::Texture,
}

pub fn group_menu_frames() -> Option<GroupMenuFrames> {
    let dir = dir()?;
    let load =
        |name: &str| gdk::Texture::from_filename(dir.join(format!("task-group-{name}.png"))).ok();
    Some(GroupMenuFrames {
        menu: load("menu")?,
        hot: load("hot")?,
        pressed: load("pressed")?,
    })
}

/// Style the taskbar and Start menu with the extracted bitmaps, over the look-alike styles.
pub fn load_css(display: &gdk::Display) {
    let Some(dir) = dir() else {
        return;
    };
    let css = css(&dir);
    let provider = gtk::CssProvider::new();
    provider.load_from_string(&css);
    gtk::style_context_add_provider_for_display(
        display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
    );
}

/// CSS for all the taskbar's images, or None if any is missing.
/// Each part is all or nothing: a part with a bitmap missing keeps its look-alike.
fn css(dir: &Path) -> String {
    let mut css = String::new();
    for (part, styles) in [
        ("taskbar", taskbar_css(dir)),
        ("Start menu", start_menu_css(dir)),
        ("Turn Off dialog", turn_off_css(dir)),
        ("progress dialog", file_progress_css(dir)),
        ("Run As", run_as_css(dir)),
        ("Photo Printing Wizard", spin_box_css(dir)),
        ("Open dialog", open_dialog_css(dir)),
    ] {
        match styles {
            Some(styles) => css.push_str(&styles),
            None => log!("{} lacks {part} bitmaps; using look-alikes", dir.display()),
        }
    }
    css
}

fn url(dir: &Path, file: &str) -> Option<String> {
    let path = dir.join(file);
    path.is_file().then_some(())?;
    let uri = glib::filename_to_uri(&path, None).ok()?;
    Some(format!("url(\"{uri}\")"))
}

fn taskbar_css(dir: &Path) -> Option<String> {
    let url = |file| url(dir, file);
    let taskbar = url("taskbar.png")?;
    let start = url("start.png")?;
    let start_hover = url("start-hover.png")?;
    let start_pressed = url("start-pressed.png")?;
    let (tray_left, tray_right) = (url("tray-left.png")?, url("tray-right.png")?);
    // Drawn by taskbar.rs, unsmoothed: see tray_middle().
    url("tray-middle.png")?;
    let [
        chevron,
        chevron_hot,
        chevron_pressed,
        open,
        open_hot,
        open_pressed,
    ] = [
        "tray-chevron",
        "tray-chevron-hot",
        "tray-chevron-pressed",
        "tray-chevron-open",
        "tray-chevron-open-hot",
        "tray-chevron-open-pressed",
    ]
    .map(|name| self::url(dir, &format!("{name}.png")));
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

/* The tray's 34px left and 10px right ends (SizingMargins). The middle between them is drawn
   underneath by taskbar.rs. The left end's first 9 columns are transparent, so the visible edge
   is 9px into the box. */
.tray {{
  background-image: {tray_left}, {tray_right};
  background-repeat: no-repeat;
  background-position: left top, right top;
  background-color: transparent;
  box-shadow: none;
}}

/* The chevron, its bitmaps unscaled, with their alpha, in place of the look-alike ball. */
.tray-chevron {{
  min-width: 19px;
  min-height: 20px;
  margin: 5px 0 0;
  border: none;
  border-radius: 0;
  background: {chevron} no-repeat;
}}
.tray-chevron:hover {{ background: {chevron_hot} no-repeat; }}
.tray-chevron:active {{ background: {chevron_pressed} no-repeat; }}
.tray-chevron.open {{ background: {open} no-repeat; }}
.tray-chevron.open:hover {{ background: {open_hot} no-repeat; }}
.tray-chevron.open:active {{ background: {open_pressed} no-repeat; }}
.tray-chevron image {{ opacity: 0; }}
",
        chevron = chevron?,
        chevron_hot = chevron_hot?,
        chevron_pressed = chevron_pressed?,
        open = open?,
        open_hot = open_hot?,
        open_pressed = open_pressed?,
    ))
}

fn start_menu_css(dir: &Path) -> Option<String> {
    let url = |file| url(dir, &format!("start-{file}.png"));
    let user = url("user")?;
    let tile = url("user-tile")?;
    let (prog_top, prog, prog_sep) = (
        url("programs-top")?,
        url("programs")?,
        url("programs-separator")?,
    );
    let (more, more_bottom) = (url("more")?, url("more-bottom")?);
    let (arrow, arrow_hot) = (url("more-arrow")?, url("more-arrow-hot")?);
    let (places_top, places, places_bottom, places_sep) = (
        url("places-top")?,
        url("places")?,
        url("places-bottom")?,
        url("places-separator")?,
    );
    let logoff = url("logoff")?;
    let (log_off, log_off_hot) = (url("log-off")?, url("log-off-hot")?);
    let (turn_off, turn_off_hot) = (url("turn-off")?, url("turn-off-hot")?);
    Some(format!(
        "
.start-menu .user {{ background: {user} no-repeat; border-radius: 0; }}
.start-menu .user-tile {{ background: {tile} no-repeat; }}
.start-menu .user-tile picture {{ border: none; margin: 0; }}
.start-menu .programs {{
  box-shadow: none;
  background: {prog_top} no-repeat left top, {prog} repeat-y left top;
}}
.start-menu .programs .separator {{ background: {prog_sep} no-repeat; }}
.start-menu .places .separator {{ background: {places_sep} no-repeat; }}
.start-menu .more {{ background: {more_bottom} no-repeat left bottom, {more} repeat-y left top; }}
/* Hot and open: MenuHilight inside [StartPanel.MorePrograms] ContentMargins 8, 8, 0, 6. */
.start-menu .more.selected, .start-menu .more.open {{
  background: linear-gradient(rgb(49, 106, 197), rgb(49, 106, 197)) no-repeat 8px 0 / calc(100% - 16px) calc(100% - 6px),
    {more_bottom} no-repeat left bottom, {more} repeat-y left top;
}}
.start-menu .more .arrow {{ background: {arrow} no-repeat; }}
.start-menu .more.selected .arrow, .start-menu .more.open .arrow {{ background-image: {arrow_hot}; }}
.start-menu .places {{
  box-shadow: none;
  background: {places_top} no-repeat left top, {places_bottom} no-repeat left bottom, {places} repeat-y left top;
}}
.start-menu .logoff {{ background: {logoff} no-repeat; }}
.start-menu .log-off {{ background: {log_off} no-repeat; }}
.start-menu .item.selected .log-off {{ background-image: {log_off_hot}; }}
.start-menu .turn-off {{ background: {turn_off} no-repeat; }}
.start-menu .item.selected .turn-off {{ background-image: {turn_off_hot}; }}
"
    ))
}

/// The bars of the progress dialog (file_progress.rs) and the Extraction Wizard
/// (extraction_wizard.rs), their tracks and a block fitted by extract-assets.
fn file_progress_css(dir: &Path) -> Option<String> {
    Some(format!(
        "
.file-progress .track {{ background: {} no-repeat; border: none; border-radius: 0; }}
.file-progress .block {{ background: {} no-repeat; }}
.extraction-wizard .track {{ background: {} no-repeat; border: none; border-radius: 0; }}
.extraction-wizard .block {{ background: {} no-repeat; }}
.photo-wizard .track {{ background: {} no-repeat; border: none; border-radius: 0; }}
.photo-wizard .block {{ background: {} no-repeat; }}
",
        url(dir, "file-track.png")?,
        url(dir, "file-chunk.png")?,
        url(dir, "zip-wizard-track.png")?,
        url(dir, "zip-wizard-chunk.png")?,
        url(dir, "photo-track.png")?,
        url(dir, "file-chunk.png")?,
    ))
}

/// Spin boxes' arrows (spin_box.rs), fitted by extract-assets.
fn spin_box_css(dir: &Path) -> Option<String> {
    let mut css = String::new();
    for arrow in ["up", "down"] {
        for (state, selector) in [
            ("normal", ""),
            ("hot", ":hover"),
            ("pressed", ":active"),
            ("disabled", ":disabled"),
        ] {
            for (class, file) in [("", "photo-spin"), (".inside", "spin")] {
                let bitmap = url(dir, &format!("{file}-{arrow}-{state}.png"))?;
                css += &format!(
                    "button.spin{class}.{arrow}{selector} {{ background: {bitmap} no-repeat; }}\n"
                );
            }
        }
    }
    Some(css)
}

/// The Turn Off dialog (dialogs.rs): msgina's background and flag, drawn unscaled, and each
/// button's frames, which extract-assets stretched to the buttons' 33x33 as XP does. XP lights
/// the focused button as it does the one under the pointer.
fn turn_off_css(dir: &Path) -> Option<String> {
    let url = |file: &str| url(dir, &format!("turn-off-{file}.png"));
    let mut css = format!(
        "
.turn-off-dialog .dialog {{ background: {} no-repeat; }}
.turn-off-dialog .flag {{ background: {} no-repeat center; }}
.turn-off-dialog button.action {{ border: none; border-radius: 0; filter: none; }}
",
        url("background")?,
        url("flag")?,
    );
    for button in ["stand-by", "turn-off", "restart"] {
        let [normal, pressed, hot] =
            ["normal", "pressed", "hot"].map(|s| url(&format!("{button}-{s}")));
        css += &format!(
            "
.turn-off-dialog button.{button} {{ background: {} no-repeat; }}
.turn-off-dialog button.{button}:hover, .turn-off-dialog button.{button}:focus {{ background-image: {}; }}
.turn-off-dialog button.{button}:active {{ background-image: {}; }}
",
            normal?, hot?, pressed?,
        );
    }
    // Cancel, fitted whole to its 60x20 by extract-assets: it replaces the theme's pieces.
    // Focused, with XP's focus rectangle in it, as XP draws it by inverting.
    let [normal, hot, pressed, disabled, focused] =
        ["normal", "hot", "pressed", "disabled", "focused"].map(|s| url(&format!("cancel-{s}")));
    css += &format!(
        "
.turn-off-dialog button.cancel {{
  background: {} no-repeat 0 0 / auto;
}}
.turn-off-dialog button.cancel:focus-visible {{ background-image: {}; outline: none; }}
.turn-off-dialog button.cancel:hover {{ background-image: {}; }}
.turn-off-dialog button.cancel:active {{ background-image: {}; }}
.turn-off-dialog button.cancel:disabled {{ background-image: {}; }}
",
        normal?, focused?, hot?, pressed?, disabled?,
    );
    Some(css)
}

/// The button of Run As's combo box, a row taller than the GTK theme's.
fn open_dialog_css(dir: &Path) -> Option<String> {
    let combo = |state: &str| url(dir, &format!("run-as-combo-{state}.png"));
    let url = |name: &str| url(dir, &format!("open-{name}.png"));
    Some(format!(
        "
.open-dialog combobox button.combo,
.open-dialog dropdown.look-in > button > box > arrow {{ background-image: {}; }}
.open-dialog combobox button.combo:hover,
.open-dialog dropdown.look-in > button:hover > box > arrow {{ background-image: {}; }}
.open-dialog combobox button.combo:active,
.open-dialog dropdown.look-in > button:active > box > arrow {{ background-image: {}; }}
.open-dialog button.place:hover, .open-dialog button.place:focus-visible {{ background-image: {}; }}
.open-dialog button.place:active {{ background-image: {}; }}
.open-dialog button.place.here {{ background-image: {}; }}
.open-dialog button.place.here:hover, .open-dialog button.place.here:focus-visible {{ background-image: {}; }}
.open-dialog button.tool:hover, .open-dialog button.tool:focus-visible {{ background-image: {}; }}
.open-dialog button.tool:active {{ background-image: {}; }}
.open-dialog button.tool.wide:hover, .open-dialog button.tool.wide:focus-visible {{
  background-image: {};
}}
.open-dialog button.tool.wide:active, .open-dialog button.tool.wide.open {{
  background-image: {};
}}
",
        combo("normal")?,
        combo("hot")?,
        combo("pressed")?,
        url("place-hot")?,
        url("place-pressed")?,
        url("place-checked")?,
        url("place-checked-hot")?,
        url("tool-hot")?,
        url("tool-pressed")?,
        url("tool-wide-hot")?,
        url("tool-wide-pressed")?,
    ))
}

fn run_as_css(dir: &Path) -> Option<String> {
    let url = |state: &str| url(dir, &format!("run-as-combo-{state}.png"));
    Some(format!(
        "
.run-as combobox button.combo {{ background-image: {}; }}
.run-as combobox button.combo:hover {{ background-image: {}; }}
.run-as combobox button.combo:active, .run-as combobox button.combo:checked {{
  background-image: {};
}}
.run-as combobox button.combo:disabled {{ background-image: {}; }}
",
        url("normal")?,
        url("hot")?,
        url("pressed")?,
        url("disabled")?,
    ))
}
