//! XP's Taskbar and Start Menu Properties (explorer's), from the taskbar's and the notification
//! area's menus: a Taskbar tab and a Start Menu tab, each with its previews, and OK, Cancel and
//! Apply. What works: Hide inactive icons (tray_icons.rs), its Customize..., which opens
//! Customize Notifications over it (notifications.rs), and Apply, which lights up once
//! something changed. The rest shows how our taskbar is, unchangeable: locked, on top, grouping
//! similar buttons, without Quick Launch, with the clock and XP's Start menu.
//!
//! Laid out as XP's, each control at its place and size in the 398x423 client area
//! (`xp.sh probe windows`, scene `taskbar-properties`), in "MS Shell Dlg", which GDI gives as
//! Microsoft Sans Serif. The tab control is 386x380 at 6,7, its pages 378x354 at 10,29 (the GTK
//! theme's notebook). Each preview is a bitmap from explorer.exe in a 1px sunken edge; XP's
//! change with the boxes ticked.

use std::cell::Cell;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;

use crate::dialogs::close_on_escape;
use crate::group_box::GroupBox;
use crate::{luna, notifications, tray, tray_icons};

thread_local! {
    static OPEN: glib::WeakRef<gtk::ApplicationWindow> = glib::WeakRef::new();
}

/// Open the dialog, or bring it forward if it's open; with `customize`, open Customize
/// Notifications over it too, as XP's notification area menu does.
pub fn open(app: &gtk::Application, customize: bool) {
    if let Some(window) = OPEN.with(|open| open.upgrade()) {
        window.present();
        if customize {
            notifications::customize(app, window.upcast_ref());
        }
        return;
    }
    let window = build(app);
    window.present();
    if customize {
        // Once the compositor shows the dialog (its surface enters the screen), or the dialog
        // would come up over it.
        let Some(surface) = window.surface() else {
            return;
        };
        let handler = Rc::new(Cell::new(None));
        let id = surface.connect_enter_monitor({
            let (app, window, handler) = (app.downgrade(), window.downgrade(), handler.clone());
            move |surface, _| {
                if let Some(id) = handler.take() {
                    surface.disconnect(id);
                }
                if let (Some(app), Some(window)) = (app.upgrade(), window.upgrade()) {
                    notifications::customize(&app, window.upcast_ref());
                }
            }
        });
        handler.set(Some(id));
    }
}

struct Dialog {
    hide_inactive: gtk::CheckButton,
    tray_preview: gtk::Picture,
    customize: gtk::Button,
    apply: gtk::Button,
    /// What the boxes said when last applied.
    applied: Cell<bool>,
}

fn build(app: &gtk::Application) -> gtk::ApplicationWindow {
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("Taskbar and Start Menu Properties")
        .resizable(false)
        .build();
    window.add_css_class("taskbar-properties");
    window.set_mnemonics_visible(false);
    OPEN.with(|open| open.set(Some(&window)));

    let fixed = gtk::Fixed::new();
    fixed.set_size_request(398, 423);

    let notebook = gtk::Notebook::new();
    notebook.set_size_request(386, 380);
    fixed.put(&notebook, 6.0, 7.0);

    let button = |label: &str, x: f64| {
        let button = gtk::Button::with_mnemonic(label);
        button.set_size_request(75, 23);
        fixed.put(&button, x, 393.0);
        button
    };
    let ok = button("OK", 155.0);
    let cancel = button("Cancel", 236.0);
    let apply = button("_Apply", 317.0);
    apply.set_sensitive(false);

    let (taskbar, dialog) = taskbar_page(app, &window, apply);
    notebook.append_page(&taskbar, Some(&gtk::Label::with_mnemonic("Taskbar")));
    notebook.append_page(
        &start_menu_page(),
        Some(&gtk::Label::with_mnemonic("Start Menu")),
    );

    dialog.apply.connect_clicked({
        let dialog = dialog.clone();
        move |_| dialog.apply()
    });
    ok.connect_clicked({
        let (window, dialog) = (window.downgrade(), dialog.clone());
        move |_| {
            dialog.apply();
            if let Some(w) = window.upgrade() {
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
    close_on_escape(&window);

    window.set_child(Some(&fixed));
    window.set_default_widget(Some(&ok));
    window
}

/// A page's controls are placed on it as XP's are on its page, from the page's corner.
fn page() -> gtk::Fixed {
    let page = gtk::Fixed::new();
    page.set_size_request(378, 354);
    page
}

/// A preview from explorer.exe, in its 1px sunken edge, the bitmap inside it.
fn preview(page: &gtk::Fixed, name: &str, x: f64, y: f64, width: i32, height: i32) -> gtk::Picture {
    let picture = gtk::Picture::new();
    picture.set_can_shrink(false);
    picture.set_size_request(width, height);
    if let Some(path) = luna::properties_preview(name) {
        picture.set_filename(Some(&path));
    }
    let edge = gtk::Box::builder().css_classes(["preview"]).build();
    edge.append(&picture);
    page.put(&edge, x, y);
    picture
}

fn check(
    page: &gtk::Fixed,
    label: &str,
    x: f64,
    y: f64,
    width: i32,
    active: bool,
) -> gtk::CheckButton {
    let check = gtk::CheckButton::with_mnemonic(label);
    check.set_size_request(width, 16);
    check.set_active(active);
    page.put(&check, x, y);
    check
}

fn group_box(page: &gtk::Fixed, title: &str, x: f64, y: f64, width: i32, height: i32) {
    let group = GroupBox::new(title);
    group.set_size_request(width, height);
    page.put(&group, x, y);
}

fn taskbar_page(
    app: &gtk::Application,
    window: &gtk::ApplicationWindow,
    apply: gtk::Button,
) -> (gtk::Fixed, Rc<Dialog>) {
    let page = page();
    group_box(&page, "Taskbar appearance", 9.0, 10.0, 360, 169);
    preview(&page, "taskbar", 20.0, 29.0, 336, 35);
    // Ours, unchangeable for now: locked, on top, grouped, without Quick Launch.
    for (label, y, active) in [
        ("_Lock the taskbar", 73.0, true),
        ("A_uto-hide the taskbar", 94.0, false),
        ("Keep the _taskbar on top of other windows", 115.0, true),
        ("_Group similar taskbar buttons", 137.0, true),
        ("Show _Quick Launch", 158.0, false),
    ] {
        check(&page, label, 20.0, y, 300, active).set_sensitive(false);
    }

    group_box(&page, "Notification area", 9.0, 185.0, 360, 159);
    let hiding = tray_icons::hiding();
    let tray_preview = preview(&page, tray_preview_name(hiding), 20.0, 205.0, 336, 35);
    check(&page, "Show the cloc_k", 20.0, 249.0, 300, true).set_sensitive(false);
    // Broken where XP wraps it in its 335px.
    let text = gtk::Label::builder()
        .label(
            "You can keep the notification area uncluttered by hiding icons that you\n\
             have not clicked recently.",
        )
        .xalign(0.0)
        .yalign(0.0)
        .build();
    page.put(&text, 20.0, 275.0);
    let hide_inactive = check(&page, "_Hide inactive icons", 20.0, 310.0, 188, hiding);
    let customize = gtk::Button::with_mnemonic("_Customize...");
    customize.set_size_request(75, 23);
    customize.set_sensitive(hiding);
    page.put(&customize, 282.0, 310.0);

    let dialog = Rc::new(Dialog {
        hide_inactive,
        tray_preview,
        customize,
        apply,
        applied: Cell::new(hiding),
    });
    dialog.hide_inactive.connect_toggled({
        let dialog = Rc::downgrade(&dialog);
        move |_| {
            if let Some(dialog) = dialog.upgrade() {
                dialog.changed();
            }
        }
    });
    dialog.customize.connect_clicked({
        let (app, window) = (app.downgrade(), window.downgrade());
        move |_| {
            if let (Some(app), Some(window)) = (app.upgrade(), window.upgrade()) {
                notifications::customize(&app, window.upcast_ref());
            }
        }
    });
    (page, dialog)
}

/// The Start Menu tab: XP's Start menu, the only one we have, so its controls are disabled.
fn start_menu_page() -> gtk::Fixed {
    let page = page();
    preview(&page, "start-menu", 11.0, 11.0, 300, 180);
    let start_menu = gtk::CheckButton::with_mnemonic("_Start menu");
    let classic = gtk::CheckButton::with_mnemonic("Classic Start _menu");
    classic.set_group(Some(&start_menu));
    start_menu.set_active(true);
    let text = |text: &str, y: f64| {
        let label = gtk::Label::builder()
            .label(text)
            .xalign(0.0)
            .yalign(0.0)
            .build();
        page.put(&label, 30.0, y);
    };
    for (radio, y) in [(&start_menu, 219.0), (&classic, 284.0)] {
        radio.set_size_request(158, 16);
        radio.set_sensitive(false);
        page.put(radio, 11.0, y);
        let customize = gtk::Button::with_mnemonic("_Customize...");
        customize.set_size_request(80, 23);
        customize.set_sensitive(false);
        page.put(&customize, 288.0, y - 4.0);
    }
    // Broken where XP wraps them in their 225px.
    text(
        "Select this menu style for easy access to the\nInternet, e-mail, and your favorite programs.",
        236.0,
    );
    text(
        "Select this option to use the menu style from\nearlier versions of Windows.",
        301.0,
    );
    page
}

fn tray_preview_name(hiding: bool) -> &'static str {
    if hiding { "tray-hiding" } else { "tray" }
}

impl Dialog {
    /// A box changed: the previews and Customize follow at once, and Apply lights up.
    fn changed(&self) {
        let hiding = self.hide_inactive.is_active();
        if let Some(path) = luna::properties_preview(tray_preview_name(hiding)) {
            self.tray_preview.set_filename(Some(&path));
        }
        self.customize.set_sensitive(hiding);
        self.apply.set_sensitive(true);
    }

    fn apply(&self) {
        let hiding = self.hide_inactive.is_active();
        if hiding != self.applied.get() {
            tray_icons::set_hiding(hiding);
            tray::behaviours_changed();
            self.applied.set(hiding);
        }
        self.apply.set_sensitive(false);
    }
}
