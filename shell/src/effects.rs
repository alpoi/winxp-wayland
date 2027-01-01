//! Appearance's Effects (themeui.dll's), over Display Properties, and what it sets: shadows under
//! menus, and whether access keys and the focus show before the keyboard is used. Kept in
//! `~/.local/state/winxp-wayland/effects`.
//!
//! Laid out as XP's (`xp.sh probe windows`, scenes `display-effects*`), in "MS Shell Dlg 2", which
//! GDI gives as Tahoma. What can't be set yet is disabled, and shows how it is. Its OK only counts
//! as a change if something differs, and what it leaves is set by Display Properties' Apply.

use std::cell::{Cell, RefCell};

use gtk::gdk;
use gtk::prelude::*;

use crate::dialogs::{self, check_box};
use crate::display_properties::button;
use crate::{message_box, notifications};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Effects {
    /// Under menus and tooltips.
    pub shadows: bool,
    /// Whether access keys and the focus are hidden until the keyboard is used.
    pub hide_keys: bool,
}

/// Every menu's and tooltip's shadow in style.css. Balloons draw their own (balloon.rs).
const NO_SHADOWS: &str = "
popover.tray-tip > contents, popover.xp-menu > contents, popover.group-menu > contents,
.all-programs .flyout.luna {
  box-shadow: none;
}
.all-programs .flyout:not(.luna) {
  box-shadow: inset 0 1px rgb(85, 161, 255), inset 0 -1px rgb(85, 161, 255),
    inset -1px 0 rgb(52, 126, 226);
}";

thread_local! {
    static SET: Cell<Effects> = const { Cell::new(Effects::XP) };
    static STYLE: RefCell<Option<gtk::CssProvider>> = const { RefCell::new(None) };
}

impl Effects {
    const XP: Self = Self {
        shadows: true,
        hide_keys: true,
    };

    fn parse(text: &str) -> Self {
        let mut kept = Self::XP;
        for (name, value) in text.lines().filter_map(|line| line.split_once('\t')) {
            let on = value == "on";
            match name {
                "shadows" => kept.shadows = on,
                "hide-keys" => kept.hide_keys = on,
                _ => {}
            }
        }
        kept
    }

    fn text(self) -> String {
        let on = |on| if on { "on" } else { "off" };
        format!(
            "shadows\t{}\nhide-keys\t{}\n",
            on(self.shadows),
            on(self.hide_keys)
        )
    }

    pub fn keep(self) {
        crate::save_state(&crate::state_path("effects"), &self.text());
        self.set();
    }

    fn set(self) {
        SET.set(self);
        let Some(display) = gdk::Display::default() else {
            return;
        };
        if let Some(style) = STYLE.take() {
            gtk::style_context_remove_provider_for_display(&display, &style);
        }
        if !self.shadows {
            let style = gtk::CssProvider::new();
            style.load_from_string(NO_SHADOWS);
            gtk::style_context_add_provider_for_display(
                &display,
                &style,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 2,
            );
            STYLE.set(Some(style));
        }
    }
}

/// Set what's kept, as the session starts.
pub fn start() {
    let text = std::fs::read_to_string(crate::state_path("effects")).unwrap_or_default();
    Effects::parse(&text).set();
}

/// What's set.
pub fn set() -> Effects {
    SET.get()
}

/// Open the dialog over `owner`, showing `effects`; its OK gives what's chosen.
pub fn open(owner: &gtk::Window, effects: Effects, accepted: impl Fn(Effects) + 'static) {
    let window = gtk::ApplicationWindow::builder()
        .title("Effects")
        .resizable(false)
        .build();
    window.set_application(owner.application().as_ref());
    window.add_css_class("effects");
    dialogs::keep_access_keys(&window, message_box::cues());
    dialogs::keep_focus(&window, message_box::cues());
    message_box::follow_input(&window);

    let fixed = gtk::Fixed::new();
    fixed.set_size_request(408, 284);
    let check = |label: &str, y: i32, width: i32, on: bool| {
        let check = check_box(label);
        check.set_size_request(width, 16);
        check.set_active(on);
        fixed.put(&check, 11.0, y.into());
        check
    };
    let combo = |names: &[&str], y: i32| {
        let combo = gtk::DropDown::from_strings(names);
        combo.set_size_request(120, 21);
        combo.set_sensitive(false);
        notifications::without_scroll_bar(&combo);
        fixed.put(&combo, 30.0, y.into());
    };
    // Menus and tooltips open at once.
    check(
        "_Use the following transition effect for menus and tooltips:",
        11,
        330,
        false,
    )
    .set_sensitive(false);
    combo(&["Fade effect", "Scroll effect"], 31);
    check(
        "U_se the following method to smooth edges of screen fonts:",
        57,
        330,
        true,
    )
    .set_sensitive(false);
    combo(&["Standard", "ClearType"], 76);
    check("Us_e large icons", 109, 330, false).set_sensitive(false);
    let shadows = check("Show sh_adows under menus", 132, 330, effects.shadows);
    check("Show _window contents while dragging", 154, 330, true).set_sensitive(false);
    let hide_keys = check(
        "_Hide underlined letters for keyboard navigation until I press the Alt key",
        177,
        375,
        effects.hide_keys,
    );
    let ok = button(&fixed, "OK", 242, 254, 75);
    let cancel = button(&fixed, "Cancel", 323, 254, 75);

    let first = shadows.clone();
    let weak = window.downgrade();
    ok.connect_clicked(move |_| {
        let chosen = Effects {
            shadows: shadows.is_active(),
            hide_keys: hide_keys.is_active(),
        };
        if chosen != effects {
            accepted(chosen);
        }
        if let Some(window) = weak.upgrade() {
            window.close();
        }
    });
    let weak = window.downgrade();
    cancel.connect_clicked(move |_| {
        if let Some(window) = weak.upgrade() {
            window.close();
        }
    });
    dialogs::close_on_escape(&window);

    window.set_child(Some(&fixed));
    window.set_default_widget(Some(&ok));
    dialogs::default_follows_focus(&window, &ok);
    first.grab_focus();
    let owner_of = owner.downgrade();
    window.connect_unmap(move |_| {
        if let Some(owner) = owner_of.upgrade() {
            message_box::give_keyboard(&owner);
        }
    });
    message_box::over(window.upcast_ref(), owner);
    window.present();
    // labwc centres it over its owner, and moves it from there by its ID (compositor/labwc/rc.xml).
    if let Some(toplevel) = window
        .surface()
        .and_downcast::<gdk4_wayland::WaylandToplevel>()
    {
        toplevel.set_application_id("winxp-effects");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_what_is_set() {
        assert_eq!(Effects::parse(""), Effects::XP);
        for (shadows, hide_keys) in [(true, false), (false, true), (false, false)] {
            let kept = Effects { shadows, hide_keys };
            assert_eq!(Effects::parse(&kept.text()), kept);
        }
    }
}
