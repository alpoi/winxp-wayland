//! Which programs the user starts from the shell, and how often, for the Start menu's
//! most-used list, as XP's UserAssist keeps it. Stored in `$XDG_STATE_HOME/winxp-wayland/programs`,
//! a line per program, least recently started first: its count, then its desktop file id.

use std::path::PathBuf;

use gio_unix::prelude::*;
use gtk::gio;

fn path() -> PathBuf {
    crate::state_path("programs")
}

fn load() -> Vec<(u32, String)> {
    std::fs::read_to_string(path())
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let (count, id) = line.split_once(' ')?;
            Some((count.parse().ok()?, id.to_owned()))
        })
        .collect()
}

fn record(id: &str) {
    let mut counts = load();
    let count = counts
        .iter()
        .position(|(_, i)| i == id)
        .map_or(0, |i| counts.remove(i).0);
    counts.push((count + 1, id.to_owned()));
    let text: String = counts.iter().map(|(n, id)| format!("{n} {id}\n")).collect();
    crate::save_state(&path(), &text);
}

/// Start `app` and count it.
pub fn launch(app: &impl IsA<gio::AppInfo>) {
    open_with(app, &[]);
}

/// Start `app` with files, and count it.
pub fn open_with(app: &impl IsA<gio::AppInfo>, files: &[gio::File]) {
    let app = app.as_ref();
    if let Err(e) = app.launch(files, None::<&gio::AppLaunchContext>) {
        log!("cannot launch {}: {e}", app.name());
        return;
    }
    count(app);
}

/// Count a start of `app`.
pub fn count(app: &impl IsA<gio::AppInfo>) {
    if let Some(id) = installed(app).and_then(|app| app.id()) {
        record(&id);
    }
}

/// The program as it's installed, for a shortcut or a pin, which are copies of it.
pub fn installed(app: &impl IsA<gio::AppInfo>) -> Option<gio::AppInfo> {
    let app = app.as_ref();
    if app.id().is_some() {
        return Some(app.clone());
    }
    let command = app.commandline()?;
    let runs_it = |a: &gio::AppInfo| a.commandline().is_some_and(|c| c == command);
    gio::AppInfo::all().into_iter().find(runs_it)
}

/// The first terminal there is.
pub fn terminal() -> Option<gio::AppInfo> {
    gio::AppInfo::all().into_iter().find(|a| {
        a.downcast_ref::<gio_unix::DesktopAppInfo>()
            .and_then(|a| a.categories())
            .is_some_and(|c| c.split(';').any(|c| c == "TerminalEmulator"))
    })
}

/// Programs XP would offer before the user has started any: here, the defaults for common
/// files and a terminal.
fn starters() -> Vec<String> {
    let default = |mime: &str| gio::AppInfo::default_for_type(mime, false).and_then(|a| a.id());
    [
        default("text/plain"),
        terminal().and_then(|a| a.id()),
        default("image/png"),
        default("video/mp4"),
        default("audio/mpeg"),
    ]
    .into_iter()
    .flatten()
    .map(String::from)
    .collect()
}

/// Up to `n` programs, most used first (most recent first among equals), leaving out those with
/// the command lines `pinned`. Starter programs fill the rest, as in XP until the user's own push them out.
pub fn most_used(n: usize, pinned: &[PathBuf]) -> Vec<gio_unix::DesktopAppInfo> {
    let mut counts = load();
    counts.reverse();
    counts.sort_by_key(|(n, _)| std::cmp::Reverse(*n));
    let mut apps: Vec<gio_unix::DesktopAppInfo> = Vec::new();
    for id in counts.into_iter().map(|(_, id)| id).chain(starters()) {
        if apps.len() == n {
            break;
        }
        if apps.iter().any(|a| a.id().is_some_and(|i| i == id)) {
            continue;
        }
        if let Some(app) = gio_unix::DesktopAppInfo::new(&id)
            && app.should_show()
            && !app.commandline().is_some_and(|c| pinned.contains(&c))
        {
            apps.push(app);
        }
    }
    apps
}
