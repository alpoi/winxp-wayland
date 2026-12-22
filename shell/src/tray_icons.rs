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
//! behaviour, the seconds of the user's activity left before it hides (0: hidden), its id (the
//! item's `Id`, else its title) and, after a tab, its name (its tooltip, as XP lists it). It's
//! read for each change, so an edit from outside counts at once. Each icon's image is kept
//! beside it, in `tray-icons.d/`, for the dialog's Past Items, as XP keeps them in its
//! `IconStreams`.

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
pub enum Behaviour {
    Auto,
    Hide,
    Show,
}

struct Icon {
    behaviour: Behaviour,
    left: u64,
    id: String,
    name: Option<String>,
}

/// An icon ever shown, as the Customize Notifications dialog lists it.
pub struct Known {
    pub id: String,
    pub name: Option<String>,
    pub behaviour: Behaviour,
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
            let rest = words.next()?;
            let (id, name) = match rest.split_once('\t') {
                Some((id, name)) => (id, Some(name.to_owned())),
                None => (rest, None),
            };
            Some(Icon {
                behaviour,
                left,
                id: id.to_owned(),
                name,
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
            match &icon.name {
                Some(name) => format!("{behaviour} {} {}\t{name}\n", icon.left, icon.id),
                None => format!("{behaviour} {} {}\n", icon.left, icon.id),
            }
        })
        .collect();
    crate::save_state(&path(), &text);
}

/// Whether inactive icons hide at all: Hide inactive icons, in Taskbar and Start Menu
/// Properties (XP's `EnableAutoTray`), on unless `$XDG_CONFIG_HOME/winxp-wayland/taskbar` has
/// the line `hide-inactive-icons off`. Off, every icon shows, and there's no chevron.
pub fn hiding() -> bool {
    std::fs::read_to_string(settings_path())
        .unwrap_or_default()
        .lines()
        .all(|line| line.trim() != "hide-inactive-icons off")
}

pub fn set_hiding(on: bool) {
    let path = settings_path();
    let mut text: String = std::fs::read_to_string(&path)
        .unwrap_or_default()
        .lines()
        .filter(|line| !line.starts_with("hide-inactive-icons "))
        .map(|line| format!("{line}\n"))
        .collect();
    if !on {
        text.push_str("hide-inactive-icons off\n");
    }
    crate::save_state(&path, &text);
}

fn settings_path() -> PathBuf {
    crate::config_path("taskbar")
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
        name: None,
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

/// Remember the icon `id`'s name and image, for when it's gone.
pub fn seen(id: &str, name: &str, png: Option<&[u8]>) {
    // One line, without the tab that ends the id.
    let name = name.lines().next().unwrap_or_default().replace('\t', " ");
    let mut icons = load();
    if let Some(icon) = icons.iter_mut().find(|icon| icon.id == id)
        && icon.name.as_deref() != Some(&name)
    {
        icon.name = Some(name);
        save(&icons);
    }
    let Some(png) = png else {
        return;
    };
    let path = image_path(id);
    if std::fs::read(&path).is_ok_and(|old| old == png) {
        return;
    }
    let saved = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&path, png));
    if let Err(e) = saved {
        eprintln!("winxp-shell: cannot save {}: {e}", path.display());
    }
}

/// Where the icon `id`'s image is kept: its id, with what a file name can't hold escaped.
pub fn image_path(id: &str) -> PathBuf {
    let mut file = String::new();
    for byte in id.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.".contains(&byte) {
            file.push(byte as char);
        } else {
            file.push_str(&format!("%{byte:02X}"));
        }
    }
    crate::state_path("tray-icons.d").join(format!("{file}.png"))
}

/// Every icon ever shown, first seen first.
pub fn known() -> Vec<Known> {
    load()
        .into_iter()
        .map(|icon| Known {
            id: icon.id,
            name: icon.name,
            behaviour: icon.behaviour,
        })
        .collect()
}

/// Give the icons their behaviours, as the dialog's OK does.
pub fn set_behaviours(behaviours: &[(String, Behaviour)]) {
    let mut icons = load();
    for icon in &mut icons {
        if let Some((_, behaviour)) = behaviours.iter().find(|(id, _)| *id == icon.id) {
            icon.behaviour = *behaviour;
        }
    }
    save(&icons);
}
