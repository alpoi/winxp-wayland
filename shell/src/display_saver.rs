//! Display Properties' Screen Saver tab: which one, after how long, and how it looks, small on its
//! monitor or, with Preview, on the screen (screen_saver.rs).
//!
//! Laid out as XP's, and does as it was seen to (scenes `display-saver*`): choosing what's chosen
//! already changes nothing, while typing what's there enables Apply; without a saver, all about it
//! is disabled and the monitor shows the desktop drawn on it, as it does while the saver's
//! Settings or Preview are open.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::gdk_pixbuf::{InterpType, Pixbuf};
use gtk::glib;
use gtk::prelude::*;

use crate::display_properties::{self, button};
use crate::group_box::GroupBox;
use crate::screen_saver::{self, MOST_WAIT, Playing, Saver, ScreenSaver};
use crate::spin_box::SpinBox;
use crate::{dialogs, message_box, notifications};

/// The Windows XP saver's logo on the monitor, and where it starts there.
const LOGO: (i32, i32) = (35, 22);
const START: (i32, i32) = (82, 19);

pub struct SaverTab {
    monitor: gtk::DrawingArea,
    savers: gtk::DropDown,
    wait: Rc<SpinBox>,
    /// What's of use with a saver, besides `wait`.
    about: [gtk::Widget; 4],
    playing: RefCell<Option<Playing>>,
    /// Whether anything was changed since the last Apply.
    changed: Cell<bool>,
}

impl SaverTab {
    /// Lay the tab out on its page; `changed` is called as anything on it is.
    pub fn new(page: &gtk::Fixed, changed: impl Fn() + 'static) -> Rc<Self> {
        let kept = ScreenSaver::kept();
        let monitor = display_properties::monitor(page);
        let group = |title: &str, y: i32, height: i32| {
            let group = GroupBox::new(title);
            group.set_size_request(357, height);
            page.put(&group, 11.0, y.into());
            group
        };
        let put = |text: &str, x: i32, y: i32| {
            let label = gtk::Label::with_mnemonic(text);
            page.put(&label, x.into(), y.into());
            label
        };

        let saver = group("_Screen saver", 184, 78);
        let names: Vec<&str> = std::iter::once("(None)")
            .chain(Saver::ALL.map(Saver::name))
            .collect();
        let savers = gtk::DropDown::from_strings(&names);
        savers.set_size_request(173, 21);
        let at = Saver::ALL.iter().position(|s| Some(*s) == kept.saver);
        savers.set_selected(at.map_or(0, |at| at as u32 + 1));
        notifications::without_scroll_bar(&savers);
        dialogs::combo_keys(&savers);
        page.put(&savers, 20.0, 202.0);
        saver.label().set_mnemonic_widget(Some(&savers));
        let settings = button(page, "Se_ttings", 198, 200, 75);
        let preview = button(page, "Pre_view", 279, 200, 75);
        let wait_label = put("_Wait:", 20, 234);
        let wait = SpinBox::new(page, (48, 231, 50), true, kept.wait, MOST_WAIT);
        wait_label.set_mnemonic_widget(Some(&wait.entry));
        let minutes = put("minutes", 104, 234);
        // Until there's a lock to ask for the password.
        let resume = dialogs::check_box("On resume, _password protect");
        resume.set_size_request(203, 15);
        resume.set_sensitive(false);
        page.put(&resume, 146.0, 234.0);

        group("Monitor power", 265, 85);
        put(
            "To adjust monitor power settings and save energy,\nclick Power.",
            108,
            283,
        );
        button(page, "P_ower...", 281, 319, 75).set_sensitive(false);

        let tab = Rc::new(Self {
            monitor,
            savers,
            wait,
            about: [
                settings.clone().upcast(),
                preview.clone().upcast(),
                wait_label.upcast(),
                minutes.upcast(),
            ],
            playing: RefCell::default(),
            changed: Cell::new(false),
        });
        let weak = Rc::downgrade(&tab);
        let changed = Rc::new(move || {
            if let Some(tab) = weak.upgrade() {
                tab.changed.set(true);
                changed();
            }
        });
        let weak = Rc::downgrade(&tab);
        tab.savers.connect_selected_notify({
            let changed = changed.clone();
            move |_| {
                if let Some(tab) = weak.upgrade() {
                    tab.show();
                    changed();
                }
            }
        });
        tab.wait.entry.connect_changed(move |_| changed());
        let focus = gtk::EventControllerFocus::new();
        let wait = Rc::downgrade(&tab.wait);
        focus.connect_leave(move |_| {
            if let Some(wait) = wait.upgrade() {
                let value = wait.value().to_string();
                if wait.entry.text() != value {
                    wait.entry.set_text(&value);
                }
            }
        });
        tab.wait.entry.add_controller(focus);

        let weak = Rc::downgrade(&tab);
        settings.connect_clicked(move |_| {
            if let Some(tab) = weak.upgrade() {
                tab.settings();
            }
        });
        let weak = Rc::downgrade(&tab);
        preview.connect_clicked(move |_| {
            if let Some(saver) = weak.upgrade().and_then(|tab| tab.saver()) {
                screen_saver::show(saver);
            }
        });
        // From the start, whenever the tab is turned to.
        let weak = Rc::downgrade(&tab);
        page.connect_map(move |_| {
            if let Some(tab) = weak.upgrade() {
                tab.show();
            }
        });
        let weak = Rc::downgrade(&tab);
        page.connect_unmap(move |_| {
            if let Some(tab) = weak.upgrade() {
                tab.playing.take();
            }
        });
        tab.show();
        tab
    }

    /// Choose a saver, as a theme does.
    pub fn choose(&self, saver: Saver) {
        let at = Saver::ALL.iter().position(|s| *s == saver);
        self.savers.set_selected(at.map_or(0, |at| at as u32 + 1));
    }

    pub fn saver(&self) -> Option<Saver> {
        let at = self.savers.selected().checked_sub(1)?;
        Saver::ALL.get(at as usize).copied()
    }

    /// Show what's chosen.
    fn show(&self) {
        let saver = self.saver();
        for widget in &self.about {
            widget.set_sensitive(saver.is_some());
        }
        self.wait.set_sensitive(saver.is_some());
        self.monitor.set_visible(saver.is_some());
        self.playing.take();
        self.playing
            .replace(saver.map(|saver| screen_saver::play(&self.monitor, small(saver), START)));
    }

    /// Neither saver has any, which it says itself.
    fn settings(self: &Rc<Self>) {
        let window = self.monitor.root().and_downcast::<gtk::Window>();
        let (Some(saver), Some(window)) = (self.saver(), window) else {
            return;
        };
        self.playing.take();
        self.monitor.set_visible(false);
        let tab = self.clone();
        glib::spawn_future_local(async move {
            let text = "This screen saver has no options that you can set.";
            message_box::told(&window, saver.title(), text, "dialog-warning").await;
            tab.show();
        });
    }

    /// Keep what's been chosen.
    pub fn apply(&self) {
        if self.changed.take() {
            let (saver, wait) = (self.saver(), self.wait.value());
            ScreenSaver { saver, wait }.keep();
        }
    }
}

/// A saver's picture as its preview on the monitor has it.
fn small(saver: Saver) -> Option<Pixbuf> {
    let (width, height) = LOGO;
    saver
        .picture()?
        .scale_simple(width, height, InterpType::Bilinear)
}
