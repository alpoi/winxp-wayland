//! The taskbar: Start button, quick launch, task buttons, and the notification area.

use std::rc::Rc;

use gtk::prelude::*;
use gtk4_layer_shell::{Edge, Layer, LayerShell};

use crate::popup_menu::{self, Entry, Item};
use crate::start_menu::StartMenu;
use crate::stretched::Stretched;
use crate::{clock, luna, properties, tasks, tray};

pub const HEIGHT: i32 = 30;

pub fn build(app: &gtk::Application, start_menu: Rc<StartMenu>) -> tasks::Tasks {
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

    let start = start_button(start_menu.clone());
    bar.append(&start);

    let quick_launch = gtk::Box::builder().css_classes(["quick-launch"]).build();
    bar.append(&quick_launch);

    let (band, tasks) = tasks::build();
    bar.append(&band);

    let tray = gtk::Box::builder().css_classes(["tray"]).build();
    tray.append(&tray::new(app.dbus_connection()));
    tray.append(&clock::new());
    connect_menu(&bar, &tray, app);
    bar.append(&tray_background(tray));

    window.set_child(Some(&bar));
    close_on_press(&window, &start, start_menu);
    window.present();
    tasks
}

/// A press anywhere on the taskbar but the Start button closes the Start menu, as in XP. The
/// taskbar takes no keyboard focus, so the menu doesn't lose focus and close by itself.
fn close_on_press(window: &gtk::ApplicationWindow, start: &gtk::Button, start_menu: Rc<StartMenu>) {
    let gesture = gtk::GestureClick::builder()
        .button(0)
        .propagation_phase(gtk::PropagationPhase::Capture)
        .build();
    let window_ref = window.downgrade();
    let start = start.downgrade();
    gesture.connect_pressed(move |_, _, x, y| {
        let (Some(window), Some(start)) = (window_ref.upgrade(), start.upgrade()) else {
            return;
        };
        let on_start = window
            .pick(x, y, gtk::PickFlags::DEFAULT)
            .is_some_and(|w| w == start || w.is_ancestor(&start));
        if !on_start {
            start_menu.close();
        }
    });
    window.add_controller(gesture);
}

/// The taskbar's menu, from a right-click on it but on a button or the notification area,
/// whose menu is the same with Adjust Date/Time and Customize Notifications (`xp.sh probe
/// items`). Each opens on release, at the pointer, as XP's context menus. What's still to come
/// is disabled, where XP's works: Toolbars, Adjust Date/Time, Show the Desktop and Task
/// Manager; Lock the Taskbar stays checked, as ours is always locked. XP grays Cascade and the
/// Tiles without windows; labwc gives no way to do them.
fn menu(app: &gtk::Application, tray: bool) -> Vec<Entry> {
    let item = |label, enabled, action: Box<dyn Fn()>| Item {
        action,
        ..Item::new(label, enabled, || {})
    };
    let properties = |customize| -> Box<dyn Fn()> {
        let app = app.downgrade();
        Box::new(move || {
            if let Some(app) = app.upgrade() {
                properties::open(&app, customize);
            }
        })
    };
    let mut entries = vec![
        Entry::Item(Item::submenu("_Toolbars", false, Vec::new())),
        Entry::Separator,
    ];
    if tray {
        entries.extend([
            Entry::Item(item("_Adjust Date/Time", false, Box::new(|| {}))),
            Entry::Item(item("_Customize Notifications...", true, properties(true))),
            Entry::Separator,
        ]);
    }
    entries.extend([
        Entry::Item(item("Ca_scade Windows", false, Box::new(|| {}))),
        Entry::Item(item("Tile Windows _Horizontally", false, Box::new(|| {}))),
        Entry::Item(item("Tile Windows V_ertically", false, Box::new(|| {}))),
        Entry::Item(item("_Show the Desktop", false, Box::new(|| {}))),
        Entry::Separator,
        Entry::Item(item("Tas_k Manager", false, Box::new(|| {}))),
        Entry::Separator,
        Entry::Item(Item {
            checked: true,
            ..item("_Lock the Taskbar", false, Box::new(|| {}))
        }),
        Entry::Item(item("P_roperties", true, properties(false))),
    ]);
    entries
}

/// A right-click on the taskbar opens its menu, or the notification area's on that; not on a
/// button (the Start button, a task's, the chevron) or a tray icon, which have their own.
fn connect_menu(bar: &gtk::Box, tray: &gtk::Box, app: &gtk::Application) {
    let click = gtk::GestureClick::builder()
        .button(gtk::gdk::BUTTON_SECONDARY)
        .build();
    let (app, tray) = (app.downgrade(), tray.downgrade());
    click.connect_released(move |gesture, _, x, y| {
        let (Some(bar), Some(app), Some(tray)) = (gesture.widget(), app.upgrade(), tray.upgrade())
        else {
            return;
        };
        let Some(target) = bar.pick(x, y, gtk::PickFlags::DEFAULT) else {
            return;
        };
        let mut widget = Some(target.clone());
        while let Some(w) = widget {
            if w.is::<gtk::Button>() || w.has_css_class("tray-icon") {
                return;
            }
            widget = w.parent();
        }
        let on_tray = target == tray || target.is_ancestor(&tray);
        let origin = tray::screen_origin(&bar);
        popup_menu::popup_at(&bar, origin, x, y, menu(&app, on_tray), false);
    });
    bar.add_controller(click);
}

/// With the Luna bitmaps, the tray's middle is stretched between its ends (SizingMargins 34 and
/// 10, see luna.rs) as XP does, without smoothing; the ends are the tray's CSS background.
fn tray_background(tray: gtk::Box) -> gtk::Widget {
    let Some(middle) = luna::tray_middle() else {
        return tray.upcast();
    };
    let middle = Stretched::new(middle);
    middle.set_margin_start(34);
    middle.set_margin_end(10);
    let overlay = gtk::Overlay::builder().child(&middle).build();
    overlay.add_overlay(&tray);
    overlay.set_measure_overlay(&tray, true);
    overlay.upcast()
}

/// The Start button: the flag (when extracted, see luna.rs) and "start". It looks pressed
/// while the Start menu is open, as XP's does.
fn start_button(start_menu: Rc<StartMenu>) -> gtk::Button {
    // The flag overlays the label's left padding rather than sitting beside it, so the text can
    // be placed to the pixel whatever the font's side bearing (see .start-button .flagged).
    let label = gtk::Label::new(Some("start"));
    // Without the flag, "start" is centered in the button.
    let content = gtk::Overlay::builder().child(&label).build();
    if let Some(flag) = luna::start_flag() {
        // Drawn at its own 25x20 pixels, never scaled to fill the button.
        let picture = gtk::Picture::for_filename(flag);
        picture.set_can_shrink(false);
        picture.set_content_fit(gtk::ContentFit::ScaleDown);
        picture.set_halign(gtk::Align::Start);
        picture.set_valign(gtk::Align::Center);
        content.add_overlay(&picture);
        content.set_halign(gtk::Align::Start);
        label.add_css_class("flagged");
    }

    let button = gtk::Button::builder()
        .child(&content)
        .css_classes(["start-button"])
        .build();
    start_menu.connect_visible({
        let button = button.downgrade();
        move |open| {
            if let Some(button) = button.upgrade() {
                if open {
                    button.add_css_class("open");
                } else {
                    button.remove_css_class("open");
                }
            }
        }
    });
    button.connect_clicked(move |_| start_menu.toggle(false));
    button
}
