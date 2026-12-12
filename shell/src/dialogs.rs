//! System dialogs: Run and Turn Off Computer.

use gtk::prelude::*;

use crate::spawn;

pub fn run_dialog(app: &gtk::Application) {
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("Run")
        .resizable(false)
        .css_classes(["xp-dialog", "run-dialog"])
        .build();

    let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
    content.append(&gtk::Label::new(Some(
        "Type the name of a program, folder, document, or Internet resource, \
         and Windows will open it for you.",
    )));
    let entry = gtk::Entry::builder().activates_default(true).build();
    let open_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    open_row.append(&gtk::Label::new(Some("Open:")));
    entry.set_hexpand(true);
    open_row.append(&entry);
    content.append(&open_row);

    let buttons = gtk::Box::builder()
        .spacing(6)
        .halign(gtk::Align::End)
        .build();
    let ok = gtk::Button::with_label("OK");
    let cancel = gtk::Button::with_label("Cancel");
    buttons.append(&ok);
    buttons.append(&cancel);
    content.append(&buttons);

    let run = {
        let window = window.downgrade();
        let entry = entry.downgrade();
        move || {
            if let (Some(w), Some(e)) = (window.upgrade(), entry.upgrade()) {
                let text = e.text();
                if !text.trim().is_empty() {
                    spawn(&text);
                }
                w.close();
            }
        }
    };
    ok.connect_clicked({
        let run = run.clone();
        move |_| run()
    });
    entry.connect_activate(move |_| run());
    cancel.connect_clicked({
        let window = window.downgrade();
        move |_| {
            if let Some(w) = window.upgrade() {
                w.close();
            }
        }
    });

    window.set_child(Some(&content));
    window.set_default_widget(Some(&ok));
    window.present();
}

/// Placeholder for the full-screen "Turn off computer" dialog. The XP version also fades the
/// desktop behind it to grayscale (phase 4).
pub fn turn_off_dialog(app: &gtk::Application) {
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("Turn off computer")
        .resizable(false)
        .css_classes(["xp-dialog", "turn-off-dialog"])
        .build();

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
