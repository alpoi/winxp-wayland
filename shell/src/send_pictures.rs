//! XP's Send Pictures via E-Mail (sendmail.dll's dialog 352), which Send To's Mail Recipient opens
//! on pictures: whether to make them smaller, and once "Show more options..." is clicked, to what
//! size. Each control is at its place and size in the 377x151 client area, 250px high with the
//! sizes (`xp.sh probe windows`, scenes `mail-*`). XP forgets the answer: it always asks as the
//! first time.

use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;

use gdk4_wayland::prelude::*;
use gtk::gdk_pixbuf::Pixbuf;
use gtk::prelude::*;
use gtk::{gdk, gio, glib};

use crate::{dialogs, message_box};

/// The windows that pictures can be made to fit in.
const SIZES: [((i32, i32), &str); 3] = [
    ((640, 480), "_Small (fits in a 640 by 480 window)"),
    ((800, 600), "_Medium (fits in a 800 by 600 window)"),
    ((1024, 768), "_Large (fits in a 1024 by 768 window)"),
];
/// The white box with the first picture.
const BOX: (i32, i32) = (72, 78);
const WIDTH: i32 = 377;

/// What to do with the pictures.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Answer {
    /// Make them fit in a window of this size.
    Fit(i32, i32),
    Keep,
    Cancel,
}

/// A picture's size made to fit in `most`, its shape kept; as it is if it fits already.
pub fn fitted((width, height): (i32, i32), most: (i32, i32)) -> (i32, i32) {
    let scale = (f64::from(most.0) / f64::from(width))
        .min(f64::from(most.1) / f64::from(height))
        .min(1.0);
    let scaled = |side: i32| ((f64::from(side) * scale).round() as i32).max(1);
    (scaled(width), scaled(height))
}

/// Ask what to do with the pictures, the first of which is at `picture`. `opened` gets the window,
/// before it's shown.
pub async fn ask(
    desktop: &gtk::Window,
    picture: &Path,
    opened: impl FnOnce(&gtk::Window),
) -> Answer {
    let window = gtk::ApplicationWindow::builder()
        .title("Send Pictures via E-Mail")
        .resizable(false)
        .build();
    window.set_application(gio::Application::default().and_downcast_ref::<gtk::Application>());
    window.add_css_class("send-pictures");
    dialogs::keep_access_keys(&window, message_box::by_keyboard());
    dialogs::keep_focus(&window, message_box::by_keyboard());
    message_box::follow_input(&window);

    let fixed = gtk::Fixed::new();
    let put = |widget: &gtk::Widget, x: i32, y: i32, width: i32, height: i32| {
        widget.set_size_request(width, height);
        fixed.put(widget, x.into(), y.into());
    };
    let label = |text: &str, x: i32, y: i32| {
        let label = gtk::Label::builder()
            .label(text)
            .xalign(0.0)
            .yalign(0.0)
            .build();
        put(label.upcast_ref(), x, y, -1, -1);
        label
    };
    put(thumbnail(picture).upcast_ref(), 11, 11, BOX.0, BOX.1);
    // Broken where XP wraps it in its 270px.
    label(
        "Windows can resize the pictures you send in e-mail so\n\
         that they transfer faster and are easier to view by the\n\
         recipient.  What do you want to do?",
        96,
        11,
    );
    let radio = |text: &str, y: i32, group: Option<&gtk::CheckButton>| {
        let radio = dialogs::check_box(text);
        radio.set_group(group);
        put(radio.upcast_ref(), 105, y, -1, 16);
        radio
    };
    let smaller = radio("Make _all my pictures smaller", 65, None);
    let keep = radio("Keep the _original sizes", 85, Some(&smaller));
    smaller.set_active(true);
    let mut options: Vec<gtk::Widget> =
        vec![label("Make my pictures this size:", 96, 120).upcast()];
    let mut sizes: Vec<gtk::CheckButton> = Vec::new();
    for ((_, text), y) in SIZES.iter().zip([143, 164, 184]) {
        let size = radio(text, y, sizes.first());
        options.push(size.clone().upcast());
        sizes.push(size);
    }
    sizes[0].set_active(true);
    let link = label("", 11, 0);
    let dots = focus_dots(&link);
    fixed.put(&dots, 11.0, 0.0);
    let button = |text: &str, x: i32| {
        let button = gtk::Button::with_label(text);
        put(button.upcast_ref(), x, 0, 75, 23);
        button
    };
    let (ok, cancel) = (button("OK", 209), button("Cancel", 291));

    let show_sizes = {
        let (fixed, link, dots) = (fixed.downgrade(), link.downgrade(), dots.downgrade());
        let buttons = [ok.downgrade(), cancel.downgrade()];
        let options: Vec<_> = options.iter().map(|w| w.downgrade()).collect();
        move |shown: bool| {
            let (Some(fixed), Some(link), Some(dots)) =
                (fixed.upgrade(), link.upgrade(), dots.upgrade())
            else {
                return;
            };
            for option in options.iter().filter_map(glib::WeakRef::upgrade) {
                option.set_visible(shown);
            }
            let down = if shown { 99.0 } else { 0.0 };
            link.set_markup_with_mnemonic(if shown {
                "<a href=\"sizes\">Show fewer o_ptions...</a>"
            } else {
                "<a href=\"sizes\">Show more o_ptions...</a>"
            });
            fixed.move_(&link, 11.0, 122.0 + down);
            fixed.move_(&dots, 11.0, 122.0 + down);
            // As wide as the link's text.
            dots.set_content_width(if shown { 102 } else { 99 });
            for (button, x) in buttons.iter().zip([209.0, 291.0]) {
                if let Some(button) = button.upgrade() {
                    fixed.move_(&button, x, 117.0 + down);
                }
            }
            fixed.set_size_request(WIDTH, 151 + down as i32);
        }
    };
    show_sizes(false);
    let toggle = {
        let shown = Cell::new(false);
        move || {
            shown.set(!shown.get());
            show_sizes(shown.get());
        }
    };
    link.connect_activate_link({
        let toggle = Rc::new(toggle);
        move |_, _| {
            // Later: GTK still needs the link, which this replaces.
            let toggle = toggle.clone();
            glib::idle_add_local_once(move || toggle());
            glib::Propagation::Stop
        }
    });

    let (answered, wait) = message_box::answer_later();
    // Runs once: closing the window would answer again.
    let answered = Cell::new(Some(answered));
    let done = Rc::new({
        let window = window.downgrade();
        move |ok: bool| {
            if let Some(answered) = answered.take() {
                answered(ok);
            }
            if let Some(window) = window.upgrade() {
                window.destroy();
            }
        }
    });
    let on = |ok: bool| {
        let done = done.clone();
        move |_: &gtk::Button| done(ok)
    };
    ok.connect_clicked(on(true));
    cancel.connect_clicked(on(false));
    window.connect_close_request(move |_| {
        done(false);
        glib::Propagation::Stop
    });
    dialogs::close_on_escape(&window);
    // Enter presses OK on these too, where GTK's would choose them.
    for choice in [&smaller, &keep].into_iter().chain(&sizes) {
        dialogs::enter_presses(choice, &ok);
    }

    window.set_child(Some(&fixed));
    window.set_default_widget(Some(&ok));
    message_box::modal_to(window.upcast_ref(), desktop);
    opened(window.upcast_ref());
    window.present();
    smaller.grab_focus();
    // labwc places it by its ID (compositor/labwc/rc.xml).
    if let Some(toplevel) = window
        .surface()
        .and_downcast::<gdk4_wayland::WaylandToplevel>()
    {
        toplevel.set_application_id("winxp-send-pictures");
    }

    if !wait.await {
        return Answer::Cancel;
    }
    if keep.is_active() {
        return Answer::Keep;
    }
    let chosen = sizes.iter().position(|s| s.is_active()).unwrap_or(0);
    let ((width, height), _) = SIZES[chosen];
    Answer::Fit(width, height)
}

/// The focus rectangle over `link`, while it shows its focus. XP inverts every other pixel round
/// the text, the underline's too, with the dialog's colour.
fn focus_dots(link: &gtk::Label) -> gtk::DrawingArea {
    let dots = gtk::DrawingArea::builder()
        .content_height(13)
        .can_target(false)
        .visible(false)
        .build();
    dots.set_draw_func(|_, cr, width, height| {
        for y in 0..height {
            for x in 0..width {
                let edge = x == 0 || y == 0 || x == width - 1 || y == height - 1;
                if !edge || (x + y) % 2 == 0 {
                    continue;
                }
                if y == height - 1 {
                    // Over the underline, #000080.
                    cr.set_source_rgb(236.0 / 255.0, 233.0 / 255.0, 88.0 / 255.0);
                } else {
                    cr.set_source_rgb(0.0, 0.0, 0.0);
                }
                cr.rectangle(x.into(), y.into(), 1.0, 1.0);
                let _ = cr.fill();
            }
        }
    });
    link.connect_state_flags_changed({
        let dots = dots.downgrade();
        move |link, _| {
            if let Some(dots) = dots.upgrade() {
                let focused = link.state_flags().contains(gtk::StateFlags::FOCUS_VISIBLE);
                dots.set_visible(focused);
            }
        }
    });
    dots
}

/// The picture at `path` in the middle of a white box, made smaller if it must be.
fn thumbnail(path: &Path) -> gtk::Widget {
    let picture = gtk::Picture::new();
    picture.add_css_class("picture");
    picture.set_can_shrink(false);
    picture.set_halign(gtk::Align::Center);
    picture.set_valign(gtk::Align::Center);
    let shown = Pixbuf::file_info(path).and_then(|(_, width, height)| {
        let (width, height) = fitted((width, height), BOX);
        Pixbuf::from_file_at_scale(path, width, height, false).ok()
    });
    if let Some(pixbuf) = shown {
        picture.set_paintable(Some(&gdk::Texture::for_pixbuf(&pixbuf)));
    }
    let white = gtk::CenterBox::new();
    white.add_css_class("thumbnail");
    white.set_center_widget(Some(&picture));
    white.upcast()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fits_as_xp() {
        // As XP attached them (dev/vm/xp-probe/mail.c).
        assert_eq!(fitted((800, 600), (640, 480)), (640, 480));
        assert_eq!(fitted((600, 900), (640, 480)), (320, 480));
        assert_eq!(fitted((800, 600), (800, 600)), (800, 600));
        assert_eq!(fitted((96, 96), (640, 480)), (96, 96));
        assert_eq!(fitted((9000, 2), (640, 480)), (640, 1));
    }
}
