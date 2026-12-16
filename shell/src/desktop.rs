//! The desktop: a transparent surface over the wallpaper, below every window.
//!
//! It takes keyboard focus when clicked, as XP's desktop becomes the foreground window, so a
//! click on the wallpaper deactivates the Start menu and closes it. Desktop icons will go here.

use gtk::prelude::*;
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

pub fn build(app: &gtk::Application) {
    let window = gtk::ApplicationWindow::new(app);
    window.add_css_class("desktop");
    window.init_layer_shell();
    window.set_namespace(Some("winxp-desktop"));
    window.set_layer(Layer::Bottom);
    for edge in [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom] {
        window.set_anchor(edge, true);
    }
    // labwc focuses an on-demand layer surface when it's pressed.
    window.set_keyboard_mode(KeyboardMode::OnDemand);
    // With nothing to draw, GTK would never attach a buffer, and labwc maps a layer surface only
    // once it has one. A drawing area always draws, if only transparent pixels.
    let area = gtk::DrawingArea::new();
    area.set_draw_func(|_, _, _, _| {});
    window.set_child(Some(&area));
    window.present();
}
