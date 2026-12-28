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
use std::rc::Rc;

use gdk4_wayland::prelude::*;
use gtk::prelude::*;
use gtk::{gdk, glib, pango};
use gtk4_layer_shell::{KeyboardMode, LayerShell};

use crate::dialogs::static_icon;
use crate::spawn;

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

/// Show the focus and the access keys if the keyboard was used last.
fn show_cues(window: &gtk::Window) {
    let keyboard = KEYBOARD.get();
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
    let first = (width - (buttons * 54 - 4)) / 2;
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
    }
}

/// `text` broken into lines at most `most` px wide, as DrawText breaks it, and how wide it is
/// then: a label that wraps by itself would make its window as tall as it is at its narrowest.
/// As DrawText does, the width counts the space a line breaks at, if it fits.
fn wrap(context: &pango::Context, text: &str, most: i32) -> (String, i32) {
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
    let window = gtk::Window::new();
    let context = window.pango_context();
    let area = work_area();
    let most = widest(area);
    // The rest is the frame and what's around the text.
    let (text, width) = wrap(&context, text, most - FRAME - 68);
    let lines = text.lines().count() as i32;
    let title_width = text_width(&context, title, Some("Trebuchet MS Bold 13px"));
    let layout = layout(width, lines, title_width, 1, area);
    show(
        &window,
        owner,
        title,
        "dialog-error",
        &text,
        &["OK"],
        &layout,
        |_| closed(),
    );
    // XP's SystemHand.
    spawn("canberra-gtk-play -i dialog-error");
}

/// What's asked about before it goes to the Recycle Bin.
pub enum Deleted<'a> {
    File { name: &'a str, read_only: bool },
    Folder { name: &'a str, read_only: bool },
    Several(usize),
}

/// Ask whether to move files to the Recycle Bin, as shell32's dialogs 1011 to 1013 do, without
/// a sound; `yes` runs if so. `bin` is the Recycle Bin's icon as it is now. `owner` takes no clicks until it's answered.
pub fn confirm_delete(
    owner: &gtk::Window,
    deleted: &Deleted,
    bin: &str,
    yes: impl FnOnce() + 'static,
) {
    let (title, text) = match deleted {
        Deleted::File { name, read_only } => (
            "Confirm File Delete",
            if *read_only {
                format!(
                    "The file '{}' is a read-only file. Are you sure you want to move it to the \
                     Recycle Bin?",
                    short(name)
                )
            } else {
                format!(
                    "Are you sure you want to send '{}' to the Recycle Bin?",
                    short(name)
                )
            },
        ),
        Deleted::Folder { name, read_only } => (
            "Confirm Folder Delete",
            format!(
                "{} and move all its contents to the Recycle Bin?",
                if *read_only {
                    format!(
                        "The folder '{}' is a read-only folder. Are you sure you want to remove it",
                        short(name)
                    )
                } else {
                    format!(
                        "Are you sure you want to remove the folder '{}'",
                        short(name)
                    )
                }
            ),
        ),
        Deleted::Several(n) => (
            "Confirm Multiple File Delete",
            format!("Are you sure you want to send these {n} items to the Recycle Bin?"),
        ),
    };
    let layout = match deleted {
        Deleted::Several(_) => Layout {
            id: "winxp-confirm-several",
            width: 413,
            height: 110,
            icon: (15, 16),
            text: (62, 23, 336),
            buttons: vec![(221, 74), (315, 74)],
            button_width: 87,
        },
        Deleted::File {
            read_only: false, ..
        } => Layout {
            id: "winxp-confirm",
            width: 413,
            height: 108,
            icon: (15, 16),
            text: (62, 16, 330),
            buttons: vec![(236, 74), (323, 74)],
            button_width: 80,
        },
        _ => Layout {
            id: "winxp-confirm-tall",
            width: 413,
            height: 127,
            icon: (15, 16),
            text: (
                if matches!(deleted, Deleted::Folder { .. }) {
                    57
                } else {
                    62
                },
                16,
                330,
            ),
            buttons: vec![(236, 93), (323, 93)],
            button_width: 80,
        },
    };
    let window = gtk::Window::new();
    let (text, _) = wrap(&window.pango_context(), &text, layout.text.2);
    show(
        &window,
        Some(owner),
        title,
        bin,
        &text,
        &["_Yes", "_No"],
        &layout,
        |answer| {
            if answer == 0 {
                yes();
            }
        },
    );
}

/// A name of more than 64 characters as shell32 shows it: 61 and "...".
fn short(name: &str) -> String {
    if name.chars().count() <= 64 {
        return name.to_owned();
    }
    name.chars().take(61).chain("...".chars()).collect()
}

/// The screen less the taskbar.
fn work_area() -> (i32, i32) {
    gdk::Display::default()
        .and_then(|d| d.monitors().item(0))
        .and_downcast::<gdk::Monitor>()
        .map_or((800, 570), |m| {
            (m.geometry().width(), m.geometry().height() - 30)
        })
}

/// How wide a MessageBox gets, frame and all, before its text wraps: 5/8 of the screen.
fn widest(area: (i32, i32)) -> i32 {
    area.0 * 5 / 8
}

/// Give the desktop the keyboard back, as XP does when its box closes. A layer surface gets it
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

/// Fill `window` in and show it. `answered` gets the button's index: the first is the default,
/// and Esc and the Close button press the last.
#[allow(clippy::too_many_arguments)]
fn show(
    window: &gtk::Window,
    owner: Option<&gtk::Window>,
    title: &str,
    icon: &str,
    text: &str,
    buttons: &[&str],
    layout: &Layout,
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
    // user32 shows its icons at their size; shell32's templates stretch theirs by a row.
    let stretched = layout.id.starts_with("winxp-confirm");
    put(&static_icon(icon, stretched), layout.icon);
    let label = gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .yalign(0.0)
        .build();
    label.set_size_request(layout.text.2, -1);
    put(label.upcast_ref(), (layout.text.0, layout.text.1));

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
                    take_keyboard(&owner);
                }
            }
            if let Some(answered) = answered {
                answered(i);
            }
        }
    };
    let last = buttons.len() - 1;
    let mut access = Vec::new();
    for (i, (text, &at)) in buttons.iter().zip(&layout.buttons).enumerate() {
        let button = gtk::Button::with_mnemonic(text);
        button.set_size_request(layout.button_width, 23);
        button.connect_clicked({
            let answer = answer.clone();
            move |_| answer(i)
        });
        put(button.upcast_ref(), at);
        if i == 0 {
            window.set_default_widget(Some(&button));
            gtk::prelude::GtkWindowExt::set_focus(window, Some(&button));
        }
        let key = text.split('_').nth(1).and_then(|s| s.chars().next());
        access.push(key.map(|c| c.to_ascii_lowercase()));
    }
    window.connect_close_request({
        let answer = answer.clone();
        move |_| {
            answer(last);
            glib::Propagation::Stop
        }
    });
    // As in any Win32 dialog without an edit, a button's access key alone presses it.
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(move |_, key, _, state| {
        let typed = key.to_unicode().map(|c| c.to_ascii_lowercase());
        let pressed = if key == gdk::Key::Escape {
            Some(last)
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

    // Modal to its owner alone, not to the taskbar: a grab holds within a window group.
    if let Some(owner) = owner {
        let group = gtk::WindowGroup::new();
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
    window.set_child(Some(&fixed));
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
        toplevel.set_application_id(layout.id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn long_names_are_cut() {
        assert_eq!(short(&"x".repeat(64)), "x".repeat(64));
        assert_eq!(short(&"x".repeat(65)), format!("{}...", "x".repeat(61)));
    }
}
