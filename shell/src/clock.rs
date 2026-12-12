//! Notification-area clock ("3:07 PM"), with the long date as its tooltip.

use gtk::glib;
use gtk::prelude::*;

pub fn new() -> gtk::Label {
    let label = gtk::Label::builder().css_classes(["clock"]).build();
    update(&label);
    glib::timeout_add_seconds_local(1, {
        let label = label.downgrade();
        move || match label.upgrade() {
            Some(label) => {
                update(&label);
                glib::ControlFlow::Continue
            }
            None => glib::ControlFlow::Break,
        }
    });
    label
}

fn update(label: &gtk::Label) {
    let Ok(now) = glib::DateTime::now_local() else {
        return;
    };
    if let Ok(time) = now.format("%-I:%M %p") {
        label.set_text(&time);
    }
    if let Ok(date) = now.format("%A, %B %d, %Y") {
        label.set_tooltip_text(Some(&date));
    }
}
