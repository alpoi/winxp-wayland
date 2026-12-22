//! Which tray icons hide, as XP decides with Hide inactive icons, its default. Read from
//! explorer.exe (`CTrayNotify::_TrayItemPos`, `_SetItemTimer`, and the defaults of the values
//! under `HKCU\…\Explorer\TrayNotify`), and confirmed on XP: a new icon shows for an hour
//! (`TrayIconResidentInterval`), counted only while the user is active, in 5-minute ticks
//! (`IconDemoteTimerTick`, an IUserEventTimer's), and then hides behind the chevron
//! (tray_area.rs). A click on it, with any button, shows it for 9 hours; a balloon (ours: a
//! call for attention) for at least the hour. The wheel doesn't count. XP remembers each
//! icon's state across sessions, so an icon left hidden starts hidden.
//!
//! Each icon also has XP's three behaviours, as its Customize Notifications dialog sets them:
//! hide when inactive (`auto`), always hide (`hide`) and always show (`show`).
//!
//! Stored in `$XDG_STATE_HOME/winxp-wayland/tray-icons`, a line per icon ever shown: its
//! behaviour, the seconds of the user's activity left before it hides (0: hidden), and its id
//! (the item's `Id`, else its title). It's read for each change, so an edit from outside
//! counts at once.

use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Duration;

/// How long a new icon shows: `TrayIconResidentInterval`.
const RESIDENT_SECS: u64 = 60 * 60;
/// How long an icon shows after a click: the interval and 8 hours more.
const CLICKED_SECS: u64 = RESIDENT_SECS + 8 * 60 * 60;
/// How often the user's activity is checked: `IconDemoteTimerTick`.
pub const TICK: Duration = Duration::from_secs(5 * 60);

#[derive(Clone, Copy, PartialEq)]
enum Behaviour {
    Auto,
    Hide,
    Show,
}

struct Icon {
    behaviour: Behaviour,
    left: u64,
    id: String,
}

impl Icon {
    fn hidden(&self) -> bool {
        match self.behaviour {
            Behaviour::Auto => self.left == 0,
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
            let left = words.next()?.parse().ok()?;
            let id = words.next()?.to_owned();
            Some(Icon {
                behaviour,
                left,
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
            format!("{behaviour} {} {}\n", icon.left, icon.id)
        })
        .collect();
    crate::save_state(&path(), &text);
}

/// Whether the icon `id` hides while the tray is collapsed. A new one is remembered, shown.
pub fn hidden(id: &str) -> bool {
    let mut icons = load();
    if let Some(icon) = icons.iter().find(|icon| icon.id == id) {
        return icon.hidden();
    }
    icons.push(Icon {
        behaviour: Behaviour::Auto,
        left: RESIDENT_SECS,
        id: id.to_owned(),
    });
    save(&icons);
    false
}

/// Show the icon `id` for at least `secs`.
fn keep(id: &str, secs: u64) {
    let mut icons = load();
    let Some(icon) = icons.iter_mut().find(|icon| icon.id == id) else {
        return;
    };
    if icon.left >= secs {
        return;
    }
    icon.left = secs;
    save(&icons);
}

/// The user clicked the icon `id`.
pub fn clicked(id: &str) {
    keep(id, CLICKED_SECS);
}

/// The icon `id` asks for attention, as XP's icons show a balloon.
pub fn attention(id: &str) {
    keep(id, RESIDENT_SECS);
}

/// A tick of the user's activity went by with the icons `present` in the tray.
pub fn tick(present: &HashSet<String>) {
    let mut icons = load();
    let mut changed = false;
    for icon in icons
        .iter_mut()
        .filter(|icon| icon.left > 0 && present.contains(&icon.id))
    {
        icon.left = icon.left.saturating_sub(TICK.as_secs());
        changed = true;
    }
    if changed {
        save(&icons);
    }
}
