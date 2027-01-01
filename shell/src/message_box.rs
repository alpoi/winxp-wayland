//! XP's message boxes: user32's MessageBox, and shell32's questions before files are deleted.
//!
//! MessageBox lays itself out in dialog units of its font, Tahoma 8pt: 6x13px are 4x8 of them.
//! Its rules here were found by opening boxes of many texts, titles and buttons in XP
//! (`xp.sh probe message`), and give every control XP's place and size. shell32's are dialog
//! templates, each at fixed places.
//!
//! labwc places the windows, by their application IDs (compositor/labwc/rc.xml). They have no
//! taskbar button, as XP's haven't.

use std::cell::{Cell, RefCell};
use std::future::poll_fn;
use std::path::Path;
use std::rc::Rc;
use std::task::{Poll, Waker};

use gdk4_wayland::prelude::*;
use gtk::prelude::*;
use gtk::{gdk, gio, glib, pango};
use gtk4_layer_shell::{KeyboardMode, LayerShell};

use crate::desktop::themed;
use crate::dialogs::{check_box, icon_sized, static_gicon};
use crate::file_properties::compact_path;
use crate::{effects, spawn};

thread_local! {
    /// Whether a key was the last thing pressed in the windows that `follow_input` follows.
    static KEYBOARD: Cell<bool> = const { Cell::new(false) };
}

/// Follow the keys and buttons pressed in `window`, which opens message boxes: as XP's, they
/// show the focus and underline access keys only when opened from the keyboard.
pub fn follow_input(window: &impl IsA<gtk::Widget>) {
    let input = gtk::EventControllerLegacy::new();
    input.set_propagation_phase(gtk::PropagationPhase::Capture);
    input.connect_event(|_, event| {
        match event.event_type() {
            gdk::EventType::KeyPress => KEYBOARD.set(true),
            gdk::EventType::ButtonPress => KEYBOARD.set(false),
            _ => {}
        }
        glib::Propagation::Proceed
    });
    window.add_controller(input);
}

/// Whether the keyboard was used last.
pub fn by_keyboard() -> bool {
    KEYBOARD.get()
}

/// Whether a window opens with its access keys and its focus shown: from the keyboard, or always if
/// Effects (effects.rs) has them so.
pub fn cues() -> bool {
    by_keyboard() || !effects::set().hide_keys
}

/// Show the focus and the access keys if the keyboard was used last.
fn show_cues(window: &gtk::Window) {
    let keyboard = cues();
    if window.gets_focus_visible() != keyboard {
        window.set_focus_visible(keyboard);
    }
    if window.is_mnemonics_visible() != keyboard {
        window.set_mnemonics_visible(keyboard);
    }
}

/// Where a box's controls go in its client area.
struct Layout {
    id: &'static str,
    width: i32,
    height: i32,
    icon: (i32, i32),
    /// The text's place and width.
    text: (i32, i32, i32),
    /// The buttons' places, and their width.
    buttons: Vec<(i32, i32)>,
    button_width: i32,
    /// What else it shows, and where.
    more: Vec<(gtk::Widget, (i32, i32))>,
    /// Whether Close and Esc answer with the last button: not where MessageBox has only Yes and
    /// No.
    closes: bool,
    /// Which button is the default.
    default: usize,
}

/// XP's dialog frame, both sides of it.
const FRAME: i32 = 6;

/// Dialog units to pixels and back, as MulDiv rounds.
fn px_x(units: i32) -> i32 {
    (units * 6 + 2) / 4
}
fn px_y(units: i32) -> i32 {
    (units * 13 + 4) / 8
}
fn units_x(px: i32) -> i32 {
    (px * 4 + 3) / 6
}
fn units_y(px: i32) -> i32 {
    (px * 8 + 6) / 13
}

/// XP centres a MessageBox's client area, not its window, and half a caption lower, then rounds
/// its corner to dialog units: the client area's corner in a work area of this size.
fn place(area: (i32, i32), width: i32, height: i32) -> (i32, i32) {
    const CAPTION: i32 = 25;
    let x = px_x(units_x((area.0 - width) / 2));
    let y = px_y(units_y((area.1 - height + CAPTION) / 2));
    (x + FRAME / 2, y + FRAME / 2 + CAPTION + 1)
}

/// The ID by which labwc puts a MessageBox there: it centres the window and moves it by the
/// same for all, then the pixel right or down that XP's rounding adds.
fn message_box_id(area: (i32, i32), width: i32, height: i32) -> &'static str {
    let (x, y) = place(area, width, height);
    let right = x > (area.0 - width) / 2 + 3;
    let down = y > (area.1 - height) / 2 + 41;
    match (right, down) {
        (false, false) => "winxp-message-box",
        (true, false) => "winxp-message-box-right",
        (false, true) => "winxp-message-box-down",
        (true, true) => "winxp-message-box-right-down",
    }
}

/// MessageBox's layout with an icon, for a text of `lines` lines, `text` px wide, and a title
/// `title` px wide, on a work area of size `area`. A longer title than fits is cut.
fn layout(text: i32, lines: i32, title: i32, buttons: i32, area: (i32, i32)) -> Layout {
    // The margins, the icon and the gap after it.
    const AROUND_TEXT: i32 = 45;
    const MARGIN: i32 = 7;
    let width = (units_x(text) + 1 + AROUND_TEXT)
        .max(units_x(title) + 24)
        .min(units_x(widest(area) - FRAME))
        .max(buttons * 54 + 11);
    let units_high = (lines * 8).max(20) + 38;
    let (client_width, client_height) = (px_x(width), px_y(units_high));
    // Centred on the icon, if it's lower.
    let text_y = match lines {
        1 => 12,
        2 => 9,
        _ => MARGIN,
    };
    // Centred in pixels in the width before its rounding, then rounded to units.
    let exact = (text + 69)
        .max(title + 36)
        .min(widest(area) - FRAME)
        .max(buttons * 81 + 16);
    let first = units_x((exact - (buttons * 81 - 6)) / 2);
    Layout {
        id: message_box_id(area, client_width, client_height),
        width: client_width,
        height: client_height,
        icon: (px_x(MARGIN), px_y(MARGIN)),
        text: (px_x(41), px_y(text_y), px_x(width - AROUND_TEXT)),
        buttons: (0..buttons)
            .map(|i| (px_x(first + i * 54), px_y(units_high - 21)))
            .collect(),
        button_width: 75,
        more: Vec::new(),
        closes: buttons == 1,
        default: 0,
    }
}

/// `text` broken into lines at most `most` px wide, as DrawText breaks it, and how wide it is
/// then: a label that wraps by itself would make its window as tall as it is at its narrowest.
/// As DrawText does, the width counts the space a line breaks at, if it fits.
pub fn wrap(context: &pango::Context, text: &str, most: i32) -> (String, i32) {
    let layout = pango::Layout::new(context);
    layout.set_width(most * pango::SCALE);
    layout.set_wrap(pango::WrapMode::WordChar);
    layout.set_text(text);
    let mut width = 0;
    let lines: Vec<&str> = layout
        .lines_readonly()
        .iter()
        .map(|line| {
            let start = line.start_index() as usize;
            let whole = &text[start..start + line.length() as usize];
            let shown = whole.trim_end_matches(' ');
            let fits = Some(text_width(context, whole, None)).filter(|&w| w <= most);
            width = width.max(fits.unwrap_or_else(|| text_width(context, shown, None)));
            shown
        })
        .collect();
    (lines.join("\n"), width)
}

/// What a static control one line high shows of `text`: the first line it's broken into.
pub fn first_line(context: &pango::Context, text: &str, most: i32) -> String {
    let (lines, _) = wrap(context, text, most);
    lines.lines().next().unwrap_or_default().to_owned()
}

/// How wide `text` is in `font`, or in the shell's own.
fn text_width(context: &pango::Context, text: &str, font: Option<&str>) -> i32 {
    let layout = pango::Layout::new(context);
    layout.set_font_description(font.map(pango::FontDescription::from_string).as_ref());
    layout.set_text(text);
    layout.pixel_size().0
}

/// An error as MessageBox shows it (MB_ICONERROR), with its sound; `closed` runs when it's gone.
/// `owner`, the desktop, takes no clicks until then.
pub fn error(
    owner: Option<&gtk::Window>,
    title: &str,
    text: &str,
    closed: impl FnOnce() + 'static,
) {
    message(owner, title, text, false, ERROR, |_| closed());
    // XP's SystemHand.
    spawn("canberra-gtk-play -i dialog-error");
}

/// `error`, with MB_ICONWARNING.
pub fn warning(owner: &gtk::Window, title: &str, text: &str, closed: impl FnOnce() + 'static) {
    let warning = ("dialog-warning", &["OK"][..]);
    message(Some(owner), title, text, false, warning, |_| closed());
    // XP's SystemExclamation.
    spawn("canberra-gtk-play -i dialog-warning");
}

/// Whether to go on all the same: MB_ICONERROR, Yes and No, and no way to close it.
pub fn ask_despite(
    owner: &gtk::Window,
    title: &str,
    text: &str,
    answered: impl FnOnce(bool) + 'static,
) {
    let question = ("dialog-error", &["_Yes", "_No"][..]);
    message(Some(owner), title, text, false, question, |i| {
        answered(i == 0);
    });
    spawn("canberra-gtk-play -i dialog-error");
}

/// Whether to go on, as shell32 asks it: a MessageBox with MB_ICONQUESTION, Yes and No, and
/// Windows 2000's buttons.
pub async fn yes(owner: &gtk::Window, title: &str, text: &str) -> bool {
    let (answered, wait) = answer_later();
    message(Some(owner), title, text, true, QUESTION, answered);
    wait.await == 0
}

/// `yes`, about taking XP's own icons off the desktop: shell32's icon for deleting for good, and
/// no sound. Esc and Close don't answer it.
pub async fn yes_to_delete(owner: &gtk::Window, title: &str, text: &str) -> bool {
    let (answered, wait) = answer_later();
    let question = ("winxp-delete-icon", &["_Yes", "_No"][..]);
    message(Some(owner), title, text, true, question, answered);
    wait.await == 0
}

/// `yes`, as a program with Luna's buttons asks it.
pub async fn yes_themed(owner: &gtk::Window, title: &str, text: &str) -> bool {
    let (answered, wait) = answer_later();
    message(Some(owner), title, text, false, QUESTION, answered);
    wait.await == 0
}

/// Whether to go on, as a program with Luna's buttons warns: MB_ICONWARNING, Yes and No, and
/// MB_DEFBUTTON2.
pub async fn warned_yes(owner: &gtk::Window, title: &str, text: &str) -> bool {
    let (answered, wait) = answer_later();
    let warning = ("dialog-warning", &["_Yes", "_No"][..]);
    message_with_default(Some(owner), title, text, false, warning, 1, answered);
    spawn("canberra-gtk-play -i dialog-warning");
    wait.await == 0
}

/// MB_ICONQUESTION and MB_YESNO.
const QUESTION: (&str, &[&str]) = ("dialog-question", &["_Yes", "_No"]);

/// MB_ICONERROR and MB_OK.
const ERROR: (&str, &[&str]) = ("dialog-error", &["OK"]);

/// MessageBox with an icon and buttons; `answered` gets the button's index. `classic` draws the
/// buttons without Luna.
fn message(
    owner: Option<&gtk::Window>,
    title: &str,
    text: &str,
    classic: bool,
    look: (&str, &[&str]),
    answered: impl FnOnce(usize) + 'static,
) {
    message_with_default(owner, title, text, classic, look, 0, answered);
}

/// `message`, with another button than the first the default.
fn message_with_default(
    owner: Option<&gtk::Window>,
    title: &str,
    text: &str,
    classic: bool,
    (icon, buttons): (&str, &[&str]),
    default: usize,
    answered: impl FnOnce(usize) + 'static,
) {
    let window = gtk::Window::new();
    if classic {
        window.add_css_class("classic");
    }
    let context = window.pango_context();
    let area = work_area();
    let most = widest(area);
    // The rest is the frame and what's around the text.
    let (text, width) = wrap(&context, text, most - FRAME - 68);
    let lines = text.lines().count() as i32;
    let title_width = text_width(&context, title, Some("Trebuchet MS Bold 13px"));
    let mut layout = layout(width, lines, title_width, buttons.len() as i32, area);
    layout.default = default;
    show(
        &window,
        owner,
        title,
        &themed(icon),
        &text,
        buttons,
        layout,
        answered,
    );
}

/// An error as shell32 shows it while it moves, copies, deletes and renames files: a MessageBox
/// without comctl32 6, so its button is Windows 2000's.
pub fn file_error(
    owner: Option<&gtk::Window>,
    title: &str,
    text: &str,
    closed: impl FnOnce() + 'static,
) {
    message(owner, title, text, true, ERROR, |_| closed());
    spawn("canberra-gtk-play -i dialog-error");
}

/// A box of the Compressed (zipped) Folders, until it's closed: `file_error`, or with
/// MB_ICONWARNING. Without an owner it holds up nothing.
pub async fn zip_error_shown(owner: Option<&gtk::Window>, title: &str, text: &str, warning: bool) {
    let (closed, wait) = answer_later();
    if warning {
        let warning = ("dialog-warning", &["OK"][..]);
        message(owner, title, text, true, warning, closed);
        spawn("canberra-gtk-play -i dialog-warning");
    } else {
        file_error(owner, title, text, move || closed(0));
    }
    wait.await;
}

/// The Compressed (zipped) Folders' question, zipfldr's own dialog: whether to replace the file
/// `name` in the ZIP file.
pub async fn ask_zip_replace(owner: Option<&gtk::Window>, name: &str) -> Answer {
    let window = gtk::Window::new();
    window.add_css_class("zip-replace");
    let line = |text: &str, y| {
        let label = gtk::Label::builder()
            .label(text)
            .ellipsize(pango::EllipsizeMode::End)
            .build();
        label.set_size_request(306, -1);
        (label.upcast(), (50, y))
    };
    let layout = Layout {
        id: "winxp-zip-replace",
        width: 366,
        height: 133,
        icon: (15, 16),
        text: (50, 16, 306),
        buttons: vec![(11, 99), (99, 99), (188, 99), (278, 99)],
        button_width: 78,
        more: vec![
            line("This folder already contains a file named :", 16),
            line(&format!("\"{name}\""), 42),
            line("Would you like to replace the existing file?", 72),
        ],
        closes: true,
        default: 0,
    };
    let (answered, wait) = answer_later();
    show(
        &window,
        owner,
        "Confirm File Replace",
        &themed("winxp-zip-replace"),
        "",
        SEVERAL.0,
        layout,
        answered,
    );
    SEVERAL.1[wait.await]
}

/// The Extraction Wizard's question, whether to replace the file `name` there.
pub async fn ask_extract_replace(owner: &gtk::Window, name: &str) -> Answer {
    let window = gtk::Window::new();
    window.add_css_class("zip-dialog");
    let text = format!(
        "This folder already contains a file named '{name}'.  Would you like to replace the \
         existing file?"
    );
    let layout = Layout {
        id: "winxp-zip-dialog",
        width: 339,
        height: 98,
        icon: (11, 11),
        text: (50, 11, 278),
        buttons: vec![(11, 63), (92, 63), (173, 63), (254, 63)],
        button_width: 75,
        more: Vec::new(),
        // XP's Close button and Esc do nothing.
        closes: false,
        default: 0,
    };
    let (answered, wait) = answer_later();
    show(
        &window,
        Some(owner),
        "Confirm File Replace",
        &themed("winxp-zip-warning"),
        &wrap(&dialog_context(&window), &text, layout.text.2).0,
        &["_Yes", "Yes _To All", "_No", "Cancel"],
        layout,
        answered,
    );
    SEVERAL.1[wait.await]
}

/// A context to measure text in "MS Shell Dlg" with.
fn dialog_context(window: &gtk::Window) -> pango::Context {
    let context = window.create_pango_context();
    let font = pango::FontDescription::from_string("Microsoft Sans Serif 11px");
    context.set_font_description(&font);
    context
}

const MONITOR_SETTINGS: &str = "winxp-monitor-settings";

/// Display Properties' question after it sets a resolution: whether to keep it. No is the default,
/// and the answer if there's none in 15 seconds.
pub async fn ask_keep_settings(owner: &gtk::Window) -> bool {
    const SECONDS: i32 = 15;
    const TEXT: &str = "Your desktop has been reconfigured.  Do you want to keep these settings?";
    let reverting = |seconds: i32| format!("Reverting in {seconds} seconds");
    let window = gtk::Window::new();
    // labwc places it from there.
    window.set_transient_for(Some(owner));
    let text = wrap(&window.pango_context(), TEXT, 287).0;
    let count = gtk::Label::builder()
        .label(reverting(SECONDS))
        .xalign(0.0)
        .yalign(0.0)
        .build();
    let layout = Layout {
        id: MONITOR_SETTINGS,
        width: 350,
        height: 109,
        icon: (11, 11),
        text: (50, 11, 287),
        buttons: vec![(182, 63), (263, 63)],
        button_width: 75,
        more: vec![(count.clone().upcast(), (11, 75))],
        closes: true,
        default: 1,
    };
    let (answered, wait) = answer_later();
    show(
        &window,
        Some(owner),
        "Monitor Settings",
        &themed("dialog-question"),
        &text,
        QUESTION.1,
        layout,
        answered,
    );
    let (weak, left) = (window.downgrade(), Cell::new(SECONDS));
    let timer = glib::timeout_add_seconds_local(1, move || {
        left.set(left.get() - 1);
        count.set_label(&reverting(left.get()));
        if left.get() == 0
            && let Some(no) = weak.upgrade().and_then(|w| w.default_widget())
        {
            no.activate();
        }
        glib::ControlFlow::Continue
    });
    let keep = wait.await == 0;
    timer.remove();
    keep
}

pub enum Password {
    Given(String),
    Skip,
    Cancel,
}

/// The Extraction Wizard's dialog for the password of the file `name`, which OK waits for.
pub async fn ask_password(owner: &gtk::Window, name: &str) -> Password {
    let window = gtk::Window::new();
    window.add_css_class("zip-dialog");
    let entry = gtk::Entry::builder()
        .visibility(false)
        .activates_default(true)
        .build();
    entry.set_size_request(141, 21);
    let label = gtk::Label::with_mnemonic("_Password:");
    label.set_mnemonic_widget(Some(&entry));
    let text = format!(
        "File '{name}' is password protected.  Please enter the password in the box below. "
    );
    let layout = Layout {
        id: "winxp-zip-dialog",
        width: 342,
        height: 104,
        icon: (5, 10),
        text: (41, 10, 203),
        buttons: vec![(257, 10), (257, 39), (257, 68)],
        button_width: 75,
        more: vec![
            (label.upcast(), (41, 75)),
            (entry.clone().upcast(), (102, 72)),
        ],
        closes: true,
        default: 0,
    };
    let (answered, wait) = answer_later();
    show(
        &window,
        Some(owner),
        "Password needed",
        &themed("winxp-zip-password"),
        &wrap(&dialog_context(&window), &text, layout.text.2).0,
        &["OK", "S_kip File", "Cancel"],
        layout,
        answered,
    );
    gtk::prelude::GtkWindowExt::set_focus(&window, Some(&entry));
    if let Some(ok) = window.default_widget() {
        ok.set_sensitive(false);
        entry.connect_changed(move |entry| ok.set_sensitive(!entry.text().is_empty()));
    }
    match wait.await {
        0 => Password::Given(entry.text().into()),
        1 => Password::Skip,
        _ => Password::Cancel,
    }
}

/// What to do about a file nothing is known to open.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Unknown {
    Web,
    List,
    Cancel,
}

/// shell32's question about the file `name`, whose type no program opens. As in XP,
/// it holds up nothing.
pub async fn ask_unknown(name: &str) -> Unknown {
    let window = gtk::Window::new();
    let context = window.pango_context();
    let web = check_box("Use the _Web service to find the appropriate program");
    let list = check_box("_Select the program from a list");
    list.set_group(Some(&web));
    web.set_active(true);
    for choice in [&web, &list] {
        choice.set_size_request(291, 16);
    }
    let about = "To open this file, Windows needs to know what program created it.  Windows can \
                 go online to look it up automatically, or you can manually select from a list of \
                 programs on your computer.";
    let layout = Layout {
        id: "winxp-confirm-unknown",
        width: 419,
        height: 237,
        icon: (11, 11),
        text: (54, 11, 312),
        buttons: vec![(234, 197), (317, 197)],
        button_width: 75,
        more: vec![
            (static_text("File:"), (54, 37)),
            (static_text(&first_line(&context, name, 312)), (90, 37)),
            (static_text(&wrap(&context, about, 386).0), (14, 63)),
            (static_text("What do you want to do?"), (14, 117)),
            (web.clone().upcast(), (14, 140)),
            (list.clone().upcast(), (14, 161)),
        ],
        closes: true,
        default: 0,
    };
    let (answered, wait) = answer_later();
    show(
        &window,
        None,
        "Windows",
        &themed("winxp-shortcut-gone"),
        "Windows cannot open this file:",
        &["OK", "Cancel"],
        layout,
        answered,
    );
    gtk::prelude::GtkWindowExt::set_focus(&window, Some(&web));
    match wait.await {
        0 if list.is_active() => Unknown::List,
        0 => Unknown::Web,
        _ => Unknown::Cancel,
    }
}

/// shell32's warning before a file of the system's is opened, of the type called `kind`, with its
/// `icon`: whether to go on. It holds up nothing either.
pub async fn caution(icon: &gio::Icon, kind: &str, extension: &str) -> bool {
    let window = gtk::Window::new();
    let context = window.pango_context();
    let lines = |text: &str| wrap(&context, text, 338).0;
    let what = "These files are used by the operating system and by various programs. Editing or \
                modifying them could damage your system.";
    let how = "If you still want to open the file, click Open With, otherwise, click Cancel.";
    let layout = Layout {
        id: "winxp-confirm-centred",
        width: 413,
        height: 154,
        icon: (11, 11),
        text: (57, 11, 338),
        buttons: vec![(236, 120), (321, 120)],
        button_width: 80,
        more: vec![
            (static_text(&lines(what)), (57, 49)),
            (static_text(&lines(how)), (57, 85)),
        ],
        closes: true,
        default: 0,
    };
    let text = format!("You are attempting to open a file of type '{kind}' (.{extension})");
    let (answered, wait) = answer_later();
    show(
        &window,
        None,
        "Caution",
        icon,
        &lines(&text),
        &["_Open With...", "Cancel"],
        layout,
        answered,
    );
    wait.await == 0
}

/// A MessageBox with OK and `icon`, one of "dialog-warning" and "dialog-information", as a
/// program with Luna's buttons shows it, until it's closed.
pub async fn told(owner: &gtk::Window, title: &str, text: &str, icon: &'static str) {
    let (closed, wait) = answer_later();
    message(Some(owner), title, text, false, (icon, &["OK"]), closed);
    spawn(&format!("canberra-gtk-play -i {icon}"));
    wait.await;
}

/// What went wrong, as shell32 says it with MB_ICONINFORMATION, until it's closed.
pub async fn information_shown(owner: &gtk::Window, title: &str, text: &str) {
    let (closed, wait) = answer_later();
    let information = ("dialog-information", &["OK"][..]);
    message(Some(owner), title, text, true, information, closed);
    // XP's SystemAsterisk.
    spawn("canberra-gtk-play -i dialog-information");
    wait.await;
}

/// `file_error`, until it's closed.
pub async fn file_error_shown(owner: &gtk::Window, title: &str, text: &str) {
    let (closed, wait) = answer_later();
    file_error(Some(owner), title, text, move || closed(()));
    wait.await;
}

/// A callback, and a future of what it's called with.
pub fn answer_later<T: 'static>() -> (impl FnOnce(T) + 'static, impl Future<Output = T>) {
    let slot = Rc::new(RefCell::new((None::<T>, None::<Waker>)));
    let set = {
        let slot = slot.clone();
        move |answer| {
            let waker = {
                let mut slot = slot.borrow_mut();
                slot.0 = Some(answer);
                slot.1.take()
            };
            if let Some(waker) = waker {
                waker.wake();
            }
        }
    };
    let wait = poll_fn(move |context| {
        let mut slot = slot.borrow_mut();
        match slot.0.take() {
            Some(answer) => Poll::Ready(answer),
            None => {
                slot.1 = Some(context.waker().clone());
                Poll::Pending
            }
        }
    });
    (set, wait)
}

/// What's asked about before it's deleted.
pub enum Deleted<'a> {
    File {
        name: &'a str,
    },
    ReadOnly {
        name: &'a str,
    },
    Folder {
        name: &'a str,
    },
    Several(usize),
    /// All that's in the Recycle Bin, once it's a hundred items: up to 99 are `Several`.
    All,
}

/// How a file shows in the question about replacing it: its icon, and its size and date.
pub struct Details {
    pub icon: gio::Icon,
    /// Whether the arrow shows over it.
    pub shortcut: bool,
    pub text: String,
}

/// shell32's questions while it moves, copies and deletes files, and opens shortcuts.
pub enum Question<'a> {
    /// Its dialogs 1011 to 1013. `bin` is the Recycle Bin's icon as it is now, None to delete
    /// for good.
    Delete {
        what: Deleted<'a>,
        bin: Option<&'static str>,
    },
    /// Dialog 1016, about a read-only file.
    Move { name: &'a str },
    /// Dialog 1014, `read_only` being the file that's there.
    ReplaceFile {
        name: &'a str,
        read_only: bool,
        old: &'a Details,
        new: &'a Details,
    },
    /// Dialog 1015.
    ReplaceFolder { name: &'a str },
    /// Whether to delete a shortcut to `name`, which isn't there.
    ShortcutGone { name: &'a str },
}

impl Question<'_> {
    fn title(&self) -> &'static str {
        match self {
            Question::Delete { what, .. } => match what {
                Deleted::File { .. } | Deleted::ReadOnly { .. } => "Confirm File Delete",
                Deleted::Folder { .. } => "Confirm Folder Delete",
                Deleted::Several(_) | Deleted::All => "Confirm Multiple File Delete",
            },
            Question::Move { .. } => "Confirm File Move",
            Question::ReplaceFile { .. } => "Confirm File Replace",
            Question::ReplaceFolder { .. } => "Confirm Folder Replace",
            Question::ShortcutGone { .. } => "Problem with Shortcut",
        }
    }

    fn icon(&self) -> &'static str {
        match self {
            Question::Delete { bin, .. } => bin.unwrap_or("winxp-delete"),
            Question::Move { .. } => "winxp-move",
            Question::ReplaceFile { .. } | Question::ReplaceFolder { .. } => "winxp-replace",
            Question::ShortcutGone { .. } => "winxp-shortcut-gone",
        }
    }

    fn text(&self) -> String {
        match self {
            Question::Delete { what, bin } => {
                let bin = bin.is_some();
                match what {
                    Deleted::File { name } if bin => format!(
                        "Are you sure you want to send '{}' to the Recycle Bin?",
                        short(name)
                    ),
                    Deleted::File { name } => {
                        format!("Are you sure you want to delete '{}'?", short(name))
                    }
                    Deleted::ReadOnly { name } => format!(
                        "The file '{}' is a read-only file. Are you sure you want to {}?",
                        short(name),
                        if bin {
                            "move it to the Recycle Bin"
                        } else {
                            "delete it"
                        }
                    ),
                    Deleted::Folder { name } => format!(
                        "Are you sure you want to remove the folder '{}' and {}?",
                        short(name),
                        if bin {
                            "move all its contents to the Recycle Bin"
                        } else {
                            "all its contents"
                        }
                    ),
                    Deleted::Several(n) if bin => format!(
                        "Are you sure you want to send these {} items to the Recycle Bin?",
                        thousands(*n as u64)
                    ),
                    Deleted::Several(n) => format!(
                        "Are you sure you want to delete these {} items?",
                        thousands(*n as u64)
                    ),
                    Deleted::All => "Are you sure you want to delete all of the items in the \
                                     Recycle Bin?"
                        .to_owned(),
                }
            }
            Question::Move { name } => format!(
                "Are you sure you want to move the read-only file '{}'?",
                short(name)
            ),
            Question::ReplaceFile {
                name, read_only, ..
            } => format!(
                "This folder already contains a {} named '{}'.",
                if *read_only { "read-only file" } else { "file" },
                short(name)
            ),
            Question::ReplaceFolder { name } => format!(
                "This folder already contains a folder named '{}'.\n\nIf the files in the \
                 existing folder have the same name as files in the folder you are moving or \
                 copying, they will be replaced.  Do you still want to move or copy the folder?",
                short(name)
            ),
            Question::ShortcutGone { name } => format!(
                "The item '{name}' that this shortcut refers to has been changed or moved, so \
                 this shortcut will no longer work properly.\n\nDo you want to delete this \
                 shortcut?"
            ),
        }
    }

    /// Its template, for Yes and No, or for Yes, Yes to All, No and Cancel.
    fn layout(&self, several: bool) -> Layout {
        // The client area's size, the text's place and width, and the buttons' row.
        let (id, (width, height), text, first, row) = match self {
            Question::Delete { what, .. } => match what {
                Deleted::Several(_) | Deleted::All => {
                    return Layout {
                        id: "winxp-confirm-several",
                        width: 413,
                        height: 110,
                        icon: (15, 16),
                        text: (62, 23, 336),
                        buttons: vec![(221, 74), (315, 74)],
                        button_width: 87,
                        more: Vec::new(),
                        closes: true,
                        default: 0,
                    };
                }
                Deleted::File { .. } => ("winxp-confirm", (413, 108), (62, 16, 330), 62, 74),
                Deleted::ReadOnly { .. } => {
                    ("winxp-confirm-tall", (413, 127), (62, 16, 330), 62, 93)
                }
                Deleted::Folder { .. } => ("winxp-confirm-tall", (413, 127), (57, 16, 330), 62, 93),
            },
            Question::Move { .. } => ("winxp-confirm-centred", (413, 106), (62, 23, 333), 62, 70),
            Question::ReplaceFile { .. } => {
                ("winxp-confirm-centred", (420, 229), (62, 16, 333), 69, 195)
            }
            Question::ReplaceFolder { .. } => {
                ("winxp-confirm-centred", (413, 138), (62, 16, 333), 62, 104)
            }
            Question::ShortcutGone { .. } => {
                return Layout {
                    id: "winxp-confirm-centred",
                    width: 371,
                    height: 135,
                    icon: (11, 11),
                    text: (53, 11, 308),
                    buttons: vec![(203, 101), (285, 101)],
                    button_width: 75,
                    more: Vec::new(),
                    closes: true,
                    default: 0,
                };
            }
        };
        let columns: &[i32] = if several {
            &[0, 87, 174, 261]
        } else {
            &[174, 261]
        };
        // Dialog units round the file question's third and fourth a pixel left.
        let nudge = |x| i32::from(first == 69 && x >= 174);
        let more = match self {
            Question::ReplaceFile { old, new, .. } => {
                let details = |details: &Details, y| {
                    [
                        (static_gicon(&details.icon, details.shortcut, true), (77, y)),
                        (static_text(&details.text), (119, y + 3)),
                    ]
                };
                let line = |text, y| [(static_text(text), (62, y))];
                line("Would you like to replace the existing file", 57)
                    .into_iter()
                    .chain(details(old, 80))
                    .chain(line("with this one?", 122))
                    .chain(details(new, 145))
                    .collect()
            }
            _ => Vec::new(),
        };
        Layout {
            id,
            width,
            height,
            icon: (15, 16),
            text,
            buttons: columns
                .iter()
                .map(|&x| (first + x - nudge(x), row))
                .collect(),
            button_width: 80,
            more,
            closes: true,
            default: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Answer {
    Yes,
    YesToAll,
    No,
    Cancel,
}

/// The buttons of a question about one of several files, and what they answer.
const SEVERAL: (&[&str], &[Answer]) = (
    &["_Yes", "Yes to _All", "_No", "Cancel"],
    &[Answer::Yes, Answer::YesToAll, Answer::No, Answer::Cancel],
);

/// Ask shell32's question, without a sound: Yes or No, or for one of `several` files, and
/// always for a folder to be replaced, also Yes to All or Cancel. `owner` takes no clicks until
/// it's answered.
pub async fn ask(owner: &gtk::Window, question: Question<'_>, several: bool) -> Answer {
    let several = match question {
        Question::Delete {
            what: Deleted::Several(_) | Deleted::All,
            ..
        } => false,
        Question::ReplaceFolder { .. } => true,
        _ => several,
    };
    let (buttons, answers): (&[&str], &[Answer]) = if several {
        SEVERAL
    } else {
        (&["_Yes", "_No"], &[Answer::Yes, Answer::No])
    };
    let window = gtk::Window::new();
    let layout = question.layout(several);
    let (text, _) = wrap(&window.pango_context(), &question.text(), layout.text.2);
    let (answered, wait) = answer_later();
    show(
        &window,
        Some(owner),
        question.title(),
        &themed(question.icon()),
        &text,
        buttons,
        layout,
        answered,
    );
    answers[wait.await]
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AttributeAnswer {
    Ignore,
    IgnoreAll,
    Retry,
    Cancel,
}

/// shell32's error when a file's attributes can't be changed: what to do about it.
pub async fn ask_attribute_error(owner: &gtk::Window, path: &Path, why: &str) -> AttributeAnswer {
    const ANSWERS: [AttributeAnswer; 4] = [
        AttributeAnswer::Ignore,
        AttributeAnswer::IgnoreAll,
        AttributeAnswer::Retry,
        AttributeAnswer::Cancel,
    ];
    let window = gtk::Window::new();
    let path = path.to_string_lossy();
    let path = compact_path(&window.pango_context(), &path, 297);
    // labwc centres it over Properties, and moves it from there: by its ID, which says how tall
    // that is (compositor/labwc/rc.xml).
    window.set_transient_for(Some(owner));
    let layout = Layout {
        id: if owner.height() > 450 {
            "winxp-confirm-attributes-error-tall"
        } else {
            "winxp-confirm-attributes-error"
        },
        width: 362,
        height: 159,
        icon: (11, 11),
        text: (54, 11, 297),
        buttons: vec![(33, 130), (114, 130), (195, 130), (276, 130)],
        button_width: 75,
        more: vec![(static_text(&path), (54, 37)), (static_text(why), (54, 63))],
        closes: true,
        default: 0,
    };
    let (answered, wait) = answer_later();
    show(
        &window,
        Some(owner),
        "Error Applying Attributes",
        &themed("dialog-warning"),
        "An error occurred applying attributes to the file:",
        &["_Ignore", "I_gnore All", "_Retry", "Cancel"],
        layout,
        answered,
    );
    ANSWERS[wait.await]
}

/// Text at a place of its own, its lines as given.
fn static_text(text: &str) -> gtk::Widget {
    gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .yalign(0.0)
        .build()
        .upcast()
}

/// A count as XP writes it, a comma before every three digits.
pub fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut text = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// A name of more than 64 characters as shell32 shows it: 61 and "...".
fn short(name: &str) -> String {
    if name.chars().count() <= 64 {
        return name.to_owned();
    }
    name.chars().take(61).chain("...".chars()).collect()
}

/// The screen less the taskbar.
pub fn work_area() -> (i32, i32) {
    monitor().map_or((800, 570), |m| {
        (m.geometry().width(), m.geometry().height() - 30)
    })
}

/// The first screen, where the taskbar is.
pub fn monitor() -> Option<gdk::Monitor> {
    gdk::Display::default()?
        .monitors()
        .item(0)
        .and_downcast::<gdk::Monitor>()
}

/// How wide a MessageBox gets, frame and all, before its text wraps: 5/8 of the screen.
fn widest(area: (i32, i32)) -> i32 {
    area.0 * 5 / 8
}

/// Give a box's owner the keyboard back, as XP does when the box closes.
pub fn give_keyboard(owner: &gtk::Window) {
    if owner.is_layer_window() {
        take_keyboard(owner);
    } else {
        owner.present();
    }
}

/// Give the desktop the keyboard back. A layer surface gets it
/// only when pressed, or by turning exclusive, after which labwc lets the desktop keep it
/// (compositor/labwc/patches/layer-focus.patch).
fn take_keyboard(desktop: &gtk::Window) {
    let handler = Rc::new(Cell::new(None));
    let id = desktop.connect_is_active_notify({
        let handler = handler.clone();
        move |desktop| {
            if desktop.is_active()
                && let Some(id) = handler.take()
            {
                desktop.disconnect(id);
                desktop.set_keyboard_mode(KeyboardMode::OnDemand);
            }
        }
    });
    handler.set(Some(id));
    desktop.set_keyboard_mode(KeyboardMode::Exclusive);
}

/// Fill `window` in and show it. `answered` gets the button's index: Esc and the Close button press
/// the last.
#[allow(clippy::too_many_arguments)]
fn show(
    window: &gtk::Window,
    owner: Option<&gtk::Window>,
    title: &str,
    icon: &gio::Icon,
    text: &str,
    buttons: &[&str],
    layout: Layout,
    answered: impl FnOnce(usize) + 'static,
) {
    window.set_title(Some(title));
    window.set_resizable(false);
    window.add_css_class("message-box");
    let fixed = gtk::Fixed::new();
    fixed.set_size_request(layout.width, layout.height);
    let put = |widget: &gtk::Widget, (x, y): (i32, i32)| {
        fixed.put(widget, f64::from(x), f64::from(y));
    };
    // user32 shows its icons at their size; shell32's templates stretch theirs by a row, and
    // themeui's to 27x33.
    let stretched = layout.id.starts_with("winxp-confirm");
    let narrow = (layout.id == MONITOR_SETTINGS).then(|| icon_sized(icon, (27, 33)));
    let shown = (narrow.flatten()).unwrap_or_else(|| static_gicon(icon, false, stretched));
    put(&shown, layout.icon);
    let label = gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .yalign(0.0)
        .build();
    label.set_size_request(layout.text.2, -1);
    put(label.upcast_ref(), (layout.text.0, layout.text.1));
    for (widget, at) in &layout.more {
        put(widget, *at);
    }

    // Runs once: a pressed button closes the window, which would answer again.
    let answered = Rc::new(RefCell::new(Some(answered)));
    let answer = {
        let window = window.downgrade();
        let owner = owner.map(|o| o.downgrade());
        move |i| {
            let answered = answered.borrow_mut().take();
            if let Some(window) = window.upgrade() {
                window.destroy();
                if let Some(owner) = owner.as_ref().and_then(|o| o.upgrade()) {
                    give_keyboard(&owner);
                }
            }
            if let Some(answered) = answered {
                answered(i);
            }
        }
    };
    let (last, closes) = (buttons.len() - 1, layout.closes);
    let mut access = Vec::new();
    for (i, (text, &at)) in buttons.iter().zip(&layout.buttons).enumerate() {
        let button = gtk::Button::with_mnemonic(text);
        button.set_size_request(layout.button_width, 23);
        button.connect_clicked({
            let answer = answer.clone();
            move |_| answer(i)
        });
        put(button.upcast_ref(), at);
        if i == layout.default {
            window.set_default_widget(Some(&button));
        }
        let key = text.split('_').nth(1).and_then(|s| s.chars().next());
        access.push(key.map(|c| c.to_ascii_lowercase()));
    }
    window.connect_close_request({
        let answer = answer.clone();
        move |_| {
            if closes {
                answer(last);
            }
            glib::Propagation::Stop
        }
    });
    // As in any Win32 dialog without an edit, a button's access key alone presses it.
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(move |_, key, _, state| {
        let typed = key.to_unicode().map(|c| c.to_ascii_lowercase());
        let pressed = if key == gdk::Key::Escape {
            closes.then_some(last)
        } else if state.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SUPER_MASK)
        {
            None
        } else {
            access.iter().position(|a| a.is_some() && *a == typed)
        };
        match pressed {
            Some(i) => {
                answer(i);
                glib::Propagation::Stop
            }
            None => glib::Propagation::Proceed,
        }
    });
    window.add_controller(keys);

    if let Some(owner) = owner {
        modal_to(window, owner);
    }
    window.set_child(Some(&fixed));
    gtk::prelude::GtkWindowExt::set_focus(window, window.default_widget().as_ref());
    // GTK hides them again as any key is let go: Enter's, that opened the box, too.
    follow_input(window);
    show_cues(window);
    window.connect_focus_visible_notify(show_cues);
    window.connect_mnemonics_visible_notify(show_cues);
    window.present();
    // GDK takes the ID only now that the toplevel exists; labwc reads it when it maps, after
    // the first frame.
    if let Some(toplevel) = window
        .surface()
        .and_downcast::<gdk4_wayland::WaylandToplevel>()
    {
        // Boxes with Luna's buttons never have a taskbar button, whatever their title.
        let luna = layout.id.starts_with("winxp-message-box") && !window.has_css_class("classic");
        toplevel.set_application_id(&format!("{}{}", layout.id, if luna { "-luna" } else { "" }));
    }
}

/// Keep `window` over `owner`, which takes no input meanwhile.
pub fn over(window: &gtk::Window, owner: &gtk::Window) {
    window.set_transient_for(Some(owner));
    modal_to(window, owner);
}

/// Make `window` modal to its owner alone, not to the taskbar: a grab holds within a window group.
/// It can have several owners.
pub fn modal_to(window: &gtk::Window, owner: &gtk::Window) {
    let group = if window.has_group() {
        window.group()
    } else {
        gtk::WindowGroup::new()
    };
    group.add_window(owner);
    group.add_window(window);
    window.set_modal(true);
    // Pressing the owner, disabled in XP, leaves XP's box active: labwc gives the keyboard
    // to what's pressed, so take it back.
    let handler = owner.connect_is_active_notify({
        let window = window.downgrade();
        move |owner| {
            if let Some(window) = window
                .upgrade()
                .filter(|w| owner.is_active() && w.is_mapped())
            {
                window.present();
            }
        }
    });
    let handler = Cell::new(Some(handler));
    window.connect_unmap({
        let owner = owner.downgrade();
        move |_| {
            if let (Some(owner), Some(handler)) = (owner.upgrade(), handler.take()) {
                owner.disconnect(handler);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_are_xps() {
        for (n, text) in [
            (2, "2"),
            (999, "999"),
            (1178, "1,178"),
            (21014, "21,014"),
            (1_000_000, "1,000,000"),
        ] {
            assert_eq!(thousands(n), text);
        }
    }

    /// Boxes XP laid out (`xp.sh probe message`): text and title widths, lines and buttons,
    /// then the client area, the text's place and width, and the buttons' places.
    #[test]
    fn layouts_are_xps() {
        let check = |(text, lines, title, buttons), client, at, places: &[(i32, i32)]| {
            let l = layout(text, lines, title, buttons, (800, 570));
            assert_eq!((l.width, l.height), client);
            assert_eq!(l.text, at);
            assert_eq!(l.buttons, places);
            assert_eq!(l.icon, (11, 11));
        };
        check((8, 1, 6, 1), (98, 94), (62, 20, 30), &[(11, 60)]);
        check(
            (8, 1, 6, 2),
            (179, 94),
            (62, 20, 111),
            &[(11, 60), (92, 60)],
        );
        check((127, 1, 6, 1), (197, 94), (62, 20, 129), &[(60, 60)]);
        check((128, 1, 6, 1), (197, 94), (62, 20, 129), &[(62, 60)]);
        check((139, 1, 6, 1), (209, 94), (62, 20, 141), &[(66, 60)]);
        check((157, 1, 6, 1), (227, 94), (62, 20, 159), &[(75, 60)]);
        check((8, 1, 345, 1), (381, 94), (62, 20, 314), &[(153, 60)]);
        check((424, 2, 6, 1), (494, 94), (62, 15, 426), &[(209, 60)]);
        check((424, 3, 900, 1), (494, 101), (62, 11, 426), &[(209, 67)]);
        check((8, 4, 6, 1), (98, 114), (62, 11, 30), &[(11, 80)]);
        check((8, 3, 6, 1), (98, 101), (62, 11, 30), &[(11, 67)]);
    }

    /// Where XP put client areas of these sizes at 800x600.
    #[test]
    fn places_are_xps() {
        for (width, height, x, y) in [
            (98, 94, 354, 279),
            (230, 75, 288, 289),
            (276, 94, 266, 279),
            (381, 94, 212, 279),
            (491, 114, 158, 270),
            (98, 114, 354, 270),
            (363, 101, 221, 276),
            (471, 88, 167, 283),
            (486, 94, 161, 279),
            (494, 101, 156, 276),
        ] {
            assert_eq!(place((800, 570), width, height), (x, y), "{width}x{height}");
            // labwc's rule for the ID gets there too (compositor/labwc/rc.xml).
            let id = message_box_id((800, 570), width, height);
            let right = i32::from(id.contains("-right"));
            let down = i32::from(id.contains("-down"));
            let centred = (
                (800 - width) / 2 + 3 + right,
                (570 - height) / 2 + 41 + down,
            );
            assert_eq!(centred, (x, y), "{width}x{height}");
        }
    }

    /// Where XP put the buttons of its questions about one file and about several.
    #[test]
    fn questions_are_xps() {
        let row = |q: &Question, several| -> Vec<i32> {
            q.layout(several).buttons.iter().map(|b| b.0).collect()
        };
        let folder = Question::ReplaceFolder { name: "c" };
        assert_eq!(row(&folder, true), [62, 149, 236, 323]);
        assert_eq!(row(&folder, false), [236, 323]);
        assert_eq!(
            row(&Question::Move { name: "e" }, true),
            [62, 149, 236, 323]
        );
    }

    #[test]
    fn long_names_are_cut() {
        assert_eq!(short(&"x".repeat(64)), "x".repeat(64));
        assert_eq!(short(&"x".repeat(65)), format!("{}...", "x".repeat(61)));
    }
}
