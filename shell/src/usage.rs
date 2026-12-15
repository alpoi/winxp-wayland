//! Which programs the user starts from the shell, and how often, for the Start menu's
//! most-used list, as XP's UserAssist keeps it. Stored in `$XDG_STATE_HOME/winxp-wayland/programs`,
//! a line per program, least recently started first: its count, then its desktop file id.

use std::path::PathBuf;

use gio_unix::prelude::*;
use gtk::{gio, glib};

fn path() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| glib::home_dir().join(".local/state"))
        .join("winxp-wayland/programs")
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
    let path = path();
    let saved = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .map_err(|e| e.to_string())
        .and_then(|()| glib::file_set_contents(&path, text.as_bytes()).map_err(|e| e.to_string()));
    if let Err(e) = saved {
        eprintln!("winxp-shell: cannot save {}: {e}", path.display());
    }
}

/// Start `app` and count it.
pub fn launch(app: &impl IsA<gio::AppInfo>) {
    let app = app.as_ref();
    if let Err(e) = app.launch(&[], None::<&gio::AppLaunchContext>) {
        eprintln!("winxp-shell: cannot launch {}: {e}", app.name());
        return;
    }
    if let Some(id) = app.id() {
        record(&id);
    }
}

/// Programs XP would offer before the user has started any: here, the defaults for common
/// files and a terminal.
fn starters() -> Vec<String> {
    let default = |mime: &str| gio::AppInfo::default_for_type(mime, false).and_then(|a| a.id());
    let terminal = gio::AppInfo::all().into_iter().find(|a| {
        a.downcast_ref::<gio_unix::DesktopAppInfo>()
            .and_then(|a| a.categories())
            .is_some_and(|c| c.split(';').any(|c| c == "TerminalEmulator"))
    });
    [
        default("text/plain"),
        terminal.and_then(|a| a.id()),
        default("image/png"),
        default("video/mp4"),
        default("audio/mpeg"),
    ]
    .into_iter()
    .flatten()
    .map(String::from)
    .collect()
}

/// Up to `n` programs, most used first (most recent first among equals), leaving out
/// `pinned`. Starter programs fill the rest, as in XP until the user's own push them out.
pub fn most_used(n: usize, pinned: &[String]) -> Vec<gio_unix::DesktopAppInfo> {
    let mut counts = load();
    counts.reverse();
    counts.sort_by_key(|(n, _)| std::cmp::Reverse(*n));
    let mut apps: Vec<gio_unix::DesktopAppInfo> = Vec::new();
    for id in counts.into_iter().map(|(_, id)| id).chain(starters()) {
        if apps.len() == n {
            break;
        }
        if pinned.contains(&id) || apps.iter().any(|a| a.id().is_some_and(|i| i == id)) {
            continue;
        }
        if let Some(app) = gio_unix::DesktopAppInfo::new(&id)
            && app.should_show()
        {
            apps.push(app);
        }
    }
    apps
}
