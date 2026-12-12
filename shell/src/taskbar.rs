//! The taskbar: Start button, quick launch, task buttons, and the notification area.

use std::rc::Rc;

use gtk::prelude::*;
use gtk4_layer_shell::{Edge, Layer, LayerShell};

use crate::clock;
use crate::start_menu::StartMenu;

pub const HEIGHT: i32 = 30;

pub fn build(app: &gtk::Application, start_menu: Rc<StartMenu>) {
    let window = gtk::ApplicationWindow::new(app);
    window.add_css_class("taskbar");
    window.init_layer_shell();
    window.set_namespace(Some("winxp-taskbar"));
    window.set_layer(Layer::Top);
    for edge in [Edge::Left, Edge::Right, Edge::Bottom] {
        window.set_anchor(edge, true);
    }
    window.set_exclusive_zone(HEIGHT);
    window.set_default_size(-1, HEIGHT);

    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 0);

    let start = gtk::Button::builder()
        .label("start")
        .css_classes(["start-button"])
        .build();
    start.connect_clicked(move |_| start_menu.toggle());
    bar.append(&start);

    let quick_launch = gtk::Box::builder().css_classes(["quick-launch"]).build();
    bar.append(&quick_launch);

    // Task buttons are filled from wlr-foreign-toplevel-management (see PLAN.md).
    let tasks = gtk::Box::builder()
        .css_classes(["tasks"])
        .hexpand(true)
        .build();
    bar.append(&tasks);

    let tray = gtk::Box::builder().css_classes(["tray"]).build();
    tray.append(&clock::new());
    bar.append(&tray);

    window.set_child(Some(&bar));
    window.present();
}
