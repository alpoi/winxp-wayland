//! An Internet shortcut's page in its Properties (file_properties.rs), Web Document: its address,
//! hot key and icon. Laid out as XP's (`xp.sh probe windows`, scenes `web-document*`).
//!
//! - The address is completed when it's applied: "www.a.org" becomes "http://www.a.org/".
//! - One whose scheme no program opens is asked about; an empty one is refused.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};

use crate::dialogs::check_box;
use crate::file_properties::{button, label, line, put, value_in};
use crate::hot_key::{HotKey, HotKeyBox};
use crate::message_box;
use crate::shortcut;
use crate::shortcut_fields::{self, Change, Refused, Shown};
use crate::shortcut_properties::{Field, IconChoice, PROBLEM, cannot_save, caption};

pub struct WebPage {
    pub page: gtk::Fixed,
    window: glib::WeakRef<gtk::ApplicationWindow>,
    file: RefCell<gio::File>,
    address: Field,
    hot_key: Rc<HotKeyBox>,
    /// The hot key last applied.
    applied: Cell<Option<HotKey>>,
    icon: Rc<IconChoice>,
}

impl WebPage {
    /// The page of a shortcut that shows as `name` with `icon`. `changed` is called at a change.
    pub fn new(
        window: &gtk::ApplicationWindow,
        file: &gio::File,
        shown: &Shown,
        (name, icon): (&str, &gio::Icon),
        changed: impl Fn() + Clone + 'static,
    ) -> Rc<WebPage> {
        let page = gtk::Fixed::new();
        page.set_size_request(341, 408);
        page.add_css_class("web-document");
        let icon = IconChoice::new(icon, &shown.icon, false);
        put(&page, &icon.frame, 11, 11);
        value_in(&page, name, (51, 20, 258), 3);
        line(&page, 55);
        let address = Field::new(
            &page,
            &shown.target,
            (86, 68, 245),
            &caption(&page, "_URL:", 11, 73),
        );
        let hot_key = HotKeyBox::new(window, shown.start.hot_key, changed.clone());
        hot_key.entry.set_size_request(245, 23);
        put(&page, &hot_key.entry, 86, 96);
        caption(&page, "Shortcut _key:", 11, 101).set_mnemonic_widget(Some(&hot_key.entry));
        label(&page, "Visits:", 11, 130);
        // XP's too, for a page Internet Explorer hasn't counted.
        label(&page, "Unknown", 86, 130);
        line(&page, 154);
        // No browser here keeps pages for it.
        let offline = check_box("Make this page available _offline");
        offline.set_size_request(218, 16);
        offline.set_sensitive(false);
        put(&page, &offline, 11, 167);
        let change = button(&page, "_Change Icon...", 240, 164, 90);

        let this = Rc::new(WebPage {
            page,
            window: window.downgrade(),
            file: RefCell::new(file.clone()),
            address,
            hot_key,
            applied: Cell::new(shown.start.hot_key),
            icon,
        });
        this.icon.connect(&change, window, || None, changed.clone());
        this.address.entry.connect_changed(move |_| changed());
        this
    }

    /// Give it the keyboard, as XP does when the page shows.
    pub fn focus(&self) {
        self.address.entry.grab_focus();
    }

    /// Make the changes, and give the shortcut's file, which may be another; or say why not.
    pub async fn apply(&self) -> Option<gio::File> {
        let window = self.window.upgrade()?;
        let target = match self.address.change() {
            Some(text) => Some(self.complete(window.upcast_ref(), &text).await?),
            None => None,
        };
        let hot_key = self.hot_key.chosen();
        let change = Change {
            target,
            hot_key: (hot_key != self.applied.get()).then_some(hot_key),
            icon: self.icon.picked(),
            ..Change::default()
        };
        let file = self.file.borrow().clone();
        if change.is_empty() {
            return Some(file);
        }
        match shortcut_fields::save(&file, &change) {
            Ok(now) => {
                self.file.replace(now.clone());
                if let Some(address) = &change.target {
                    self.address.show(address);
                    self.address.entry.select_region(0, -1);
                }
                self.applied.set(hot_key);
                if let Some(shown) = shortcut_fields::read(&now) {
                    self.icon.applied(shown.icon);
                }
                Some(now)
            }
            Err(refused) => {
                // The address is one, and there's no folder.
                if let Refused::File(e) = refused {
                    cannot_save(window.upcast_ref(), &file, &e);
                }
                None
            }
        }
    }

    /// The address meant, if it's one, and one to keep.
    async fn complete(&self, window: &gtk::Window, text: &str) -> Option<String> {
        let entry = self.address.entry.downgrade();
        let back = move || {
            if let Some(entry) = entry.upgrade() {
                entry.grab_focus();
            }
        };
        let Some(address) = address(text) else {
            let why = format!(
                "The name \"{}\" specified in the Target URL box is not valid. Make sure the \
                 name is correct.",
                text.trim()
            );
            message_box::warning(window, PROBLEM, &why, back);
            return None;
        };
        let scheme = glib::Uri::peek_scheme(&address).unwrap_or_default();
        if scheme == "file" || gio::AppInfo::default_for_uri_scheme(&scheme).is_some() {
            return Some(address);
        }
        let question = format!(
            "The protocol \"{scheme}\" does not have a registered program. Do you want to keep \
             this target anyway?"
        );
        let kept = message_box::warned_yes(window, PROBLEM, &question).await;
        if !kept {
            back();
        }
        kept.then_some(address)
    }
}

/// What XP makes of an address typed: a path is a file's, and one without a scheme a web
/// server's. None for what can't be one, for which XP searches the web (with MSN, long gone).
fn address(text: &str) -> Option<String> {
    let text = text.trim();
    if text.starts_with(['/', '~']) {
        let path = shortcut::from_home(text);
        return Some(gio::File::for_path(path).uri().into());
    }
    let (scheme, rest) = match glib::Uri::peek_scheme(text) {
        // In lower case.
        Some(scheme) => match text[scheme.len() + 1..].strip_prefix("//") {
            Some(rest) => (scheme.to_string(), rest),
            None => return Some(format!("{scheme}{}", &text[scheme.len()..])),
        },
        None => ("http".to_owned(), text),
    };
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (host, rest) = rest.split_at(end);
    if scheme != "file" && (host.is_empty() || host.contains(char::is_whitespace)) {
        return None;
    }
    let slash = if rest.starts_with('/') { "" } else { "/" };
    Some(format!("{scheme}://{}{slash}{rest}", host.to_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As XP's page shows them once applied.
    #[test]
    fn completed_as_xps() {
        for (typed, shown) in [
            ("www.foo.com", "http://www.foo.com/"),
            ("foo", "http://foo/"),
            ("example.org/x", "http://example.org/x"),
            ("www.foo.com/a b", "http://www.foo.com/a b"),
            ("http://example.org", "http://example.org/"),
            ("HTTP://Example.ORG/A", "http://example.org/A"),
            ("mailto:a@b.c", "mailto:a@b.c"),
            ("xyz:abc", "xyz:abc"),
            ("localhost:80", "localhost:80"),
            ("/no where", "file:///no%20where"),
            ("file:///etc", "file:///etc"),
        ] {
            assert_eq!(address(typed).as_deref(), Some(shown));
        }
        for bad in ["", "  ", "foo bar", "http://"] {
            assert_eq!(address(bad), None);
        }
    }
}
