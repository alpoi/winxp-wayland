//! Which tray icons hide, as XP decides with Hide inactive icons, its default: a new icon
//! shows, one the user hasn't used for a while hides behind the chevron (tray_area.rs), and
//! using it again (a click, its menu, the wheel) or its asking for attention shows it again.
//! XP remembers each icon's state across sessions, so an icon long unused starts hidden.
//!
//! Each icon also has XP's three behaviours, as its Customize Notifications dialog sets them:
//! hide when inactive (`auto`), always hide (`hide`) and always show (`show`).
//!
//! Stored in `$XDG_STATE_HOME/winxp-wayland/tray-icons`, a line per icon ever shown: its
//! behaviour, the seconds it has gone unused while the session ran, and its id (the item's
//! `Id`, else its title). It's read for each change, so an edit from outside counts at once.

use std::collections::HashSet;
use std::path::PathBuf;

/// How long an icon goes unused before it hides. XP's is longer than 27 minutes of use, and
/// unmeasured beyond that (PLAN.md).
pub const INACTIVE_SECS: u64 = 60 * 60;

#[derive(Clone, Copy, PartialEq)]
enum Behaviour {
    Auto,
    Hide,
    Show,
}

struct Icon {
    behaviour: Behaviour,
    unused: u64,
    id: String,
}

impl Icon {
    fn hidden(&self) -> bool {
        match self.behaviour {
            Behaviour::Auto => self.unused >= INACTIVE_SECS,
            Behaviour::Hide => true,
            Behaviour::Show => false,
        }
    }
}

fn path() -> PathBuf {
    crate::state_path("tray-icons")
}

fn load() -> Vec<Icon> {
    std::fs::read_to_string(path())
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let mut words = line.splitn(3, ' ');
            let behaviour = match words.next()? {
                "auto" => Behaviour::Auto,
                "hide" => Behaviour::Hide,
                "show" => Behaviour::Show,
                _ => return None,
            };
            let unused = words.next()?.parse().ok()?;
            let id = words.next()?.to_owned();
            Some(Icon {
                behaviour,
                unused,
                id,
            })
        })
        .collect()
}

fn save(icons: &[Icon]) {
    let text: String = icons
        .iter()
        .map(|icon| {
            let behaviour = match icon.behaviour {
                Behaviour::Auto => "auto",
                Behaviour::Hide => "hide",
                Behaviour::Show => "show",
            };
            format!("{behaviour} {} {}\n", icon.unused, icon.id)
        })
        .collect();
    crate::save_state(&path(), &text);
}

/// Whether the icon `id` hides while the tray is collapsed. A new one is remembered.
pub fn hidden(id: &str) -> bool {
    let mut icons = load();
    if let Some(icon) = icons.iter().find(|icon| icon.id == id) {
        return icon.hidden();
    }
    icons.push(Icon {
        behaviour: Behaviour::Auto,
        unused: 0,
        id: id.to_owned(),
    });
    save(&icons);
    false
}

/// The user used the icon `id`, or it asks for attention: it's active again.
pub fn used(id: &str) {
    let mut icons = load();
    let Some(icon) = icons.iter_mut().find(|icon| icon.id == id) else {
        return;
    };
    if icon.unused == 0 {
        return;
    }
    icon.unused = 0;
    save(&icons);
}

/// `seconds` went by with the icons `present` in the tray, unused.
pub fn tick(present: &HashSet<String>, seconds: u64) {
    let mut icons = load();
    let mut changed = false;
    for icon in icons.iter_mut().filter(|icon| present.contains(&icon.id)) {
        icon.unused += seconds;
        changed = true;
    }
    if changed {
        save(&icons);
    }
}
