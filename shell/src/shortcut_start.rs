//! How a shortcut opens: its Properties' Run and Shortcut key, and Advanced's Run with different
//! credentials, kept in its desktop entry (shortcut_fields.rs).
//!
//! XP tells a program it starts how to show its first window, and what hot key that has. labwc
//! does it here, told by the program's environment (compositor/labwc/patches/
//! shortcut-start.patch). Pressed again, the hot key goes to that window, until it closes.

use gtk::prelude::*;
use gtk::{gio, glib};

use crate::hot_key::HotKey;
use crate::shortcut::{GROUP, NONE};

pub const RUN: &str = "X-WinXP-Run";
pub const HOT_KEY: &str = "X-WinXP-Hot-Key";
pub const RUN_AS: &str = "X-WinXP-Run-As";

/// What labwc finds in a program's environment: an ID, which counts once, as the program's own
/// children inherit it; how its window shows; and its hot key, or "-".
const START: &str = "WINXP_START";

/// How a program's first window shows, in the order of Properties' list.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Run {
    #[default]
    Normal,
    Minimized,
    Maximized,
}

impl Run {
    pub const ALL: [Run; 3] = [Run::Normal, Run::Minimized, Run::Maximized];

    /// As it's written.
    pub fn word(self) -> &'static str {
        match self {
            Run::Normal => "normal",
            Run::Minimized => "minimized",
            Run::Maximized => "maximized",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Start {
    pub run: Run,
    pub hot_key: Option<HotKey>,
    /// Whether opening it asks as whom to run it.
    pub run_as: bool,
}

impl Start {
    fn of(value: impl Fn(&str) -> Option<glib::GString>) -> Start {
        let run = value(RUN);
        Start {
            run: (Run::ALL.into_iter())
                .find(|known| run.as_deref() == Some(known.word()))
                .unwrap_or_default(),
            hot_key: value(HOT_KEY).and_then(|code| HotKey::parse(&code)),
            run_as: value(RUN_AS).as_deref() == Some("true"),
        }
    }

    pub fn of_entry(entry: &glib::KeyFile) -> Start {
        Start::of(|key| entry.string(GROUP, key).ok())
    }

    /// A program's shortcut's, or none for one that isn't a shortcut.
    pub fn of_program(app: &gio::AppInfo) -> Start {
        (app.downcast_ref::<gio_unix::DesktopAppInfo>())
            .map_or_else(Start::default, |app| Start::of(|key| app.string(key)))
    }

    /// A shortcut's file's, if it's a desktop entry.
    pub fn of_file(file: &gio::File) -> Start {
        let path = file
            .path()
            .filter(|path| path.extension().is_some_and(|e| e == "desktop"));
        let entry = glib::KeyFile::new();
        match path {
            Some(path)
                if entry
                    .load_from_file(&path, glib::KeyFileFlags::NONE)
                    .is_ok() =>
            {
                Start::of_entry(&entry)
            }
            _ => Start::default(),
        }
    }

    /// What a program started so has in its environment.
    pub fn variable(self) -> Option<(&'static str, String)> {
        let code = self.hot_key.and_then(HotKey::code);
        if self.run == Run::Normal && code.is_none() {
            return None;
        }
        let (id, run) = (glib::monotonic_time(), self.run.word());
        let code = code.as_deref().unwrap_or("-");
        Some((START, format!("{id} {run} {code}")))
    }

    /// Start `app` so, with files.
    pub fn launch(self, app: &gio::AppInfo, files: &[gio::File]) -> Result<(), glib::Error> {
        let Some((name, value)) = self.variable() else {
            return app.launch(files, None::<&gio::AppLaunchContext>);
        };
        let context = gio::AppLaunchContext::new();
        context.setenv(name, value);
        match without_dbus(app) {
            Some(app) => app.launch(files, Some(&context)),
            None => app.launch(files, Some(&context)),
        }
    }

    /// Open `uri` so, in its default program.
    pub fn open(self, uri: &str) -> Result<(), glib::Error> {
        if self.variable().is_none() {
            return gio::AppInfo::launch_default_for_uri(uri, None::<&gio::AppLaunchContext>);
        }
        let file = gio::File::for_uri(uri);
        self.launch(&file.query_default_handler(NONE)?, &[file])
    }
}

/// `app`, if it's one that D-Bus would start, as one that isn't: D-Bus passes no environment on.
fn without_dbus(app: &gio::AppInfo) -> Option<gio_unix::DesktopAppInfo> {
    let app = app.downcast_ref::<gio_unix::DesktopAppInfo>()?;
    if !app.boolean("DBusActivatable") {
        return None;
    }
    let entry = glib::KeyFile::new();
    entry
        .load_from_file(app.filename()?, glib::KeyFileFlags::NONE)
        .ok()?;
    entry.remove_key(GROUP, "DBusActivatable").ok()?;
    gio_unix::DesktopAppInfo::from_keyfile(&entry)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_and_passed_on() {
        let entry = glib::KeyFile::new();
        entry.set_string(GROUP, RUN, "minimized");
        entry.set_string(GROUP, HOT_KEY, "C-A-a");
        let start = Start::of_entry(&entry);
        assert_eq!((start.run, start.run_as), (Run::Minimized, false));
        let (_, value) = start.variable().unwrap();
        let words: Vec<&str> = value.split(' ').collect();
        assert_eq!(words[1..], ["minimized", "C-A-a"]);
        entry.set_string(GROUP, RUN, "normal");
        entry.set_string(GROUP, HOT_KEY, "what");
        entry.set_string(GROUP, RUN_AS, "true");
        let start = Start::of_entry(&entry);
        assert!(start.run_as && start.variable().is_none());
    }
}
