//! Shortcuts' hot keys: XP's box to choose one (comctl32's msctls_hotkey32), and the keys
//! themselves, which labwc binds (compositor/labwc/patches/shortcut-start.patch).
//!
//! The box takes every key but Tab, Enter, Esc and Ctrl+Page Up and Down (`xp.sh probe windows`
//! gives what XP's made of each, `xp.sh probe keys` their names):
//!
//! - F keys and the number pad's are taken with any modifiers or none;
//! - others need two modifiers, or else get Ctrl+Alt;
//! - with Alt alone, the key is an access key too: Alt+F is taken, and presses Find Target;
//! - Caps Lock, Num Lock and Pause are taken as any other, Pause without a name;
//! - Space, Backspace and Delete clear it, as does a modifier alone once it's let go.

use std::cell::RefCell;
use std::rc::Rc;

use glib::translate::IntoGlib;
use gtk::prelude::*;
use gtk::{gdk, glib};

/// The desktop's shortcuts' keys, a line each, for labwc.
const LIST: &str = "winxp-hotkeys";

/// A hot key, or as yet only its modifiers.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HotKey {
    ctrl: bool,
    shift: bool,
    alt: bool,
    key: Option<gdk::Key>,
}

/// A key's name, and whether it's taken without modifiers; none if it can't be one.
fn name(key: gdk::Key) -> Option<(String, bool)> {
    use gdk::Key as K;
    const F: std::ops::RangeInclusive<u32> = 0xffbe..=0xffd5;
    const PAD: std::ops::RangeInclusive<u32> = 0xffb0..=0xffb9;
    let code = key.into_glib();
    if F.contains(&code) {
        return Some((format!("F{}", code - F.start() + 1), true));
    }
    if PAD.contains(&code) {
        return Some((format!("Num {}", code - PAD.start()), true));
    }
    let (name, free) = match key {
        K::KP_Multiply => ("Num *", true),
        K::KP_Add => ("Num +", true),
        K::KP_Subtract => ("Num -", true),
        K::KP_Divide => ("Num /", true),
        K::KP_Decimal => ("Num Del", true),
        // Without Num Lock.
        K::KP_Insert => ("Num 0", false),
        K::KP_End => ("Num 1", false),
        K::KP_Down => ("Num 2", false),
        K::KP_Page_Down => ("Num 3", false),
        K::KP_Left => ("Num 4", false),
        K::KP_Begin => ("Num 5", false),
        K::KP_Right => ("Num 6", false),
        K::KP_Home => ("Num 7", false),
        K::KP_Up => ("Num 8", false),
        K::KP_Page_Up => ("Num 9", false),
        K::Insert => ("Insert", false),
        K::Home => ("Home", false),
        K::End => ("End", false),
        K::Page_Up => ("Page Up", false),
        K::Page_Down => ("Page Down", false),
        K::Left => ("Left", false),
        K::Up => ("Up", false),
        K::Right => ("Right", false),
        K::Down => ("Down", false),
        K::Scroll_Lock => ("Scroll Lock", false),
        K::Caps_Lock => ("Caps Lock", false),
        K::Num_Lock => ("Num Lock", false),
        K::Pause => ("", false),
        _ => {
            let c = key
                .to_unicode()
                .filter(|c| c.is_ascii_graphic() || c.is_alphabetic())?;
            return Some((c.to_uppercase().collect(), false));
        }
    };
    Some((name.to_owned(), free))
}

impl HotKey {
    /// What XP makes of a key pressed with these modifiers.
    fn pressed(key: gdk::Key, held: gdk::ModifierType) -> Option<HotKey> {
        let (_, free) = name(key)?;
        let held = HotKey::held(held);
        let modifiers = if free { held } else { held.ruled() };
        Some(HotKey {
            key: Some(key),
            ..modifiers
        })
    }

    fn held(state: gdk::ModifierType) -> HotKey {
        HotKey {
            ctrl: state.contains(gdk::ModifierType::CONTROL_MASK),
            shift: state.contains(gdk::ModifierType::SHIFT_MASK),
            alt: state.contains(gdk::ModifierType::ALT_MASK),
            key: None,
        }
    }

    /// With Ctrl+Alt in place of fewer than two modifiers.
    fn ruled(self) -> HotKey {
        if [self.ctrl, self.shift, self.alt]
            .iter()
            .filter(|m| **m)
            .count()
            >= 2
        {
            return self;
        }
        HotKey {
            ctrl: true,
            shift: false,
            alt: true,
            key: self.key,
        }
    }

    /// As the box shows it.
    fn text(self) -> String {
        if self == HotKey::default() {
            return "None".to_owned();
        }
        let mut text = String::new();
        for (held, name) in [
            (self.ctrl, "Ctrl + "),
            (self.shift, "Shift + "),
            (self.alt, "Alt + "),
        ] {
            if held {
                text.push_str(name);
            }
        }
        text + &self
            .key
            .and_then(name)
            .map_or_else(String::new, |(name, _)| name)
    }

    /// As labwc writes it: C-A-a.
    pub fn code(self) -> Option<String> {
        let key = self.key?.name()?;
        let modifiers = [(self.ctrl, "C-"), (self.shift, "S-"), (self.alt, "A-")];
        let held = modifiers.iter().filter(|(held, _)| *held);
        Some(held.map(|(_, code)| *code).chain([key.as_str()]).collect())
    }

    pub fn parse(code: &str) -> Option<HotKey> {
        let mut words: Vec<&str> = code.split('-').collect();
        let key = gdk::Key::from_name(words.pop()?)?;
        name(key)?;
        let mut hot_key = HotKey {
            key: Some(key),
            ..HotKey::default()
        };
        for word in words {
            match word {
                "C" => hot_key.ctrl = true,
                "S" => hot_key.shift = true,
                "A" => hot_key.alt = true,
                _ => return None,
            }
        }
        Some(hot_key)
    }
}

/// The box to choose a hot key in.
pub struct HotKeyBox {
    pub entry: gtk::Entry,
    chosen: RefCell<HotKey>,
}

impl HotKeyBox {
    /// In `window`, showing `chosen`, or None; `changed` is called at a change.
    pub fn new(
        window: &gtk::ApplicationWindow,
        chosen: Option<HotKey>,
        changed: impl Fn() + Clone + 'static,
    ) -> Rc<HotKeyBox> {
        let chosen = chosen.unwrap_or_default();
        let entry = gtk::Entry::builder()
            .text(chosen.text())
            .editable(false)
            .css_classes(["hot-key"])
            .build();
        entry.set_cursor_from_name(Some("default"));
        if let Some(text) = entry
            .delegate()
            .and_then(|text| text.dynamic_cast::<gtk::Widget>().ok())
        {
            text.set_cursor_from_name(Some("default"));
            // The caret stays after the text, of which nothing is ever selected.
            text.connect_has_focus_notify({
                let entry = entry.downgrade();
                move |text| {
                    let entry = entry.clone();
                    if text.has_focus() {
                        glib::idle_add_local_once(move || {
                            if let Some(entry) = entry.upgrade() {
                                entry.set_position(-1);
                            }
                        });
                    }
                }
            });
        }
        let this = Rc::new(HotKeyBox {
            entry,
            chosen: RefCell::new(chosen),
        });

        let press = gtk::GestureClick::builder()
            .button(0)
            .propagation_phase(gtk::PropagationPhase::Capture)
            .build();
        press.connect_pressed(|press, _, _, _| {
            press.set_state(gtk::EventSequenceState::Claimed);
            if let Some(entry) = press.widget() {
                entry.grab_focus();
            }
        });
        this.entry.add_controller(press);

        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let choose = {
            let this = Rc::downgrade(&this);
            move |hot_key: HotKey| {
                if let Some(this) = this.upgrade()
                    && this.chosen.replace(hot_key) != hot_key
                {
                    this.entry.set_text(&hot_key.text());
                    this.entry.set_position(-1);
                    changed();
                }
            }
        };
        keys.connect_key_pressed({
            let (choose, this) = (choose.clone(), Rc::downgrade(&this));
            move |keys, key, code, state| {
                if !this.upgrade().is_some_and(|this| this.has_focus()) {
                    return glib::Propagation::Proceed;
                }
                use gdk::Key as K;
                match key {
                    K::Tab | K::ISO_Left_Tab | K::Return | K::KP_Enter | K::Escape => {
                        return glib::Propagation::Proceed;
                    }
                    // To the next page or the last.
                    K::Page_Up | K::Page_Down | K::KP_Page_Up | K::KP_Page_Down
                        if state.contains(gdk::ModifierType::CONTROL_MASK) =>
                    {
                        return glib::Propagation::Proceed;
                    }
                    K::space | K::BackSpace | K::Delete | K::KP_Delete => {
                        choose(HotKey::default());
                    }
                    _ => {
                        if let Some(modifier) = modifier(key) {
                            choose(HotKey::held(state | modifier).ruled());
                        } else if let Some(hot_key) =
                            HotKey::pressed(unshifted(keys, key, code), state)
                        {
                            choose(hot_key);
                            let held = HotKey::held(state);
                            if held.alt && !held.ctrl {
                                return glib::Propagation::Proceed;
                            }
                        }
                    }
                }
                glib::Propagation::Stop
            }
        });
        let leave = choose.clone();
        let weak = Rc::downgrade(&this);
        keys.connect_key_released(move |_, key, _, state| {
            let waiting = weak.upgrade().is_some_and(|this| {
                let chosen = *this.chosen.borrow();
                chosen.key.is_none() && chosen != HotKey::default()
            });
            if let Some(modifier) = modifier(key).filter(|_| waiting) {
                let held = HotKey::held(state - modifier);
                choose(if held == HotKey::default() {
                    held
                } else {
                    held.ruled()
                });
            }
        });
        // Left with a modifier still held, whose release then goes elsewhere.
        if let Some(text) = this.entry.delegate() {
            let this = Rc::downgrade(&this);
            text.connect_has_focus_notify(move |text| {
                if let Some(this) = this.upgrade().filter(|_| !text.has_focus())
                    && this.chosen().is_none()
                {
                    leave(HotKey::default());
                }
            });
        }
        // The window's, to come before its access keys.
        window.add_controller(keys);
        this
    }

    fn has_focus(&self) -> bool {
        (self.entry.focus_child()).is_some_and(|text| text.has_focus())
    }

    pub fn chosen(&self) -> Option<HotKey> {
        Some(*self.chosen.borrow()).filter(|hot_key| hot_key.key.is_some())
    }
}

fn modifier(key: gdk::Key) -> Option<gdk::ModifierType> {
    use gdk::Key as K;
    match key {
        K::Control_L | K::Control_R => Some(gdk::ModifierType::CONTROL_MASK),
        K::Shift_L | K::Shift_R => Some(gdk::ModifierType::SHIFT_MASK),
        K::Alt_L | K::Alt_R | K::Meta_L | K::Meta_R => Some(gdk::ModifierType::ALT_MASK),
        _ => None,
    }
}

/// What a key is without Shift, but on the number pad as Num Lock has it.
fn unshifted(keys: &gtk::EventControllerKey, key: gdk::Key, code: u32) -> gdk::Key {
    const PAD: std::ops::RangeInclusive<u32> = 0xff80..=0xffbd;
    if PAD.contains(&key.into_glib()) {
        return key;
    }
    let layout = keys
        .current_event()
        .and_then(|event| event.downcast::<gdk::KeyEvent>().ok())
        .map_or(0, |event| event.layout());
    (keys.widget())
        .and_then(|widget| widget.display().map_keycode(code))
        .into_iter()
        .flatten()
        .find(|(at, _)| at.level() == 0 && u32::try_from(at.group()) == Ok(layout))
        .map_or(key, |(_, key)| key)
}

/// Have labwc bind these keys, and no others.
pub fn bind(codes: &[String]) {
    thread_local!(static BOUND: RefCell<Option<String>> = const { RefCell::new(None) });
    let text: String = codes.iter().map(|code| format!("{code}\n")).collect();
    if BOUND.with(|bound| bound.borrow().as_ref() == Some(&text)) {
        return;
    }
    let path = glib::user_runtime_dir().join(LIST);
    if let Err(e) = glib::file_set_contents(&path, text.as_bytes()) {
        return log!("cannot save {}: {e}", path.display());
    }
    BOUND.with(|bound| bound.replace(Some(text)));
    let labwc = std::env::var("LABWC_PID")
        .ok()
        .and_then(|pid| pid.parse().ok());
    if let Some(pid) = labwc.filter(|pid| *pid > 1) {
        // SAFETY: it only sends a signal, which our labwc reads the list at.
        unsafe { libc::kill(pid, libc::SIGUSR1) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What XP's box made of each.
    #[test]
    fn chosen_as_xps() {
        use gdk::ModifierType as M;
        let (c, s, a) = (M::CONTROL_MASK, M::SHIFT_MASK, M::ALT_MASK);
        let none = M::empty();
        let text = |key, held| HotKey::pressed(key, held).unwrap().text();
        assert_eq!(text(gdk::Key::a, none), "Ctrl + Alt + A");
        assert_eq!(text(gdk::Key::b, c), "Ctrl + Alt + B");
        assert_eq!(text(gdk::Key::d, s), "Ctrl + Alt + D");
        assert_eq!(text(gdk::Key::c, c | s), "Ctrl + Shift + C");
        assert_eq!(text(gdk::Key::f, s | a), "Shift + Alt + F");
        assert_eq!(text(gdk::Key::F5, none), "F5");
        assert_eq!(text(gdk::Key::F7, a), "Alt + F7");
        assert_eq!(text(gdk::Key::Home, none), "Ctrl + Alt + Home");
        assert_eq!(text(gdk::Key::comma, none), "Ctrl + Alt + ,");
        assert_eq!(text(gdk::Key::KP_Begin, none), "Ctrl + Alt + Num 5");
        assert_eq!(text(gdk::Key::KP_Add, none), "Num +");
        assert_eq!(text(gdk::Key::Pause, none), "Ctrl + Alt + ");
        assert_eq!(text(gdk::Key::Caps_Lock, none), "Ctrl + Alt + Caps Lock");
        assert_eq!(HotKey::held(c).ruled().text(), "Ctrl + Alt + ");
        assert_eq!(HotKey::default().text(), "None");
        assert!(HotKey::pressed(gdk::Key::Print, none).is_none());
    }

    #[test]
    fn codes_are_labwcs() {
        for code in ["C-A-a", "F5", "C-S-Page_Up", "S-F6", "C-A-minus", "KP_Add"] {
            assert_eq!(HotKey::parse(code).unwrap().code().unwrap(), code);
        }
        for bad in ["", "C-A-", "W-a", "C-A-nothing", "Tab"] {
            assert_eq!(HotKey::parse(bad), None);
        }
    }
}
