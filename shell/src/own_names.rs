//! The names the user gave My Documents, My Computer and My Network Places, which the desktop and
//! the Start menu show. As in XP they're only labels: the documents folder keeps its name on the disk, and a
//! name left empty gives XP's back. Kept in `$XDG_STATE_HOME/winxp-wayland/desktop-names`, a
//! line per renamed icon: its key and, after a tab, its name.
//!
//! And which of them the desktop shows: none, as XP, until it's turned on. Kept beside it in
//! `desktop-own-icons`, a line per icon shown, its key.

/// The desktop icons that take a name, by their keys, and XP's names for them.
const OWN: [(&str, &str); 3] = [
    (MY_DOCUMENTS, "My Documents"),
    (MY_COMPUTER, "My Computer"),
    (MY_NETWORK_PLACES, "My Network Places"),
];
pub const MY_DOCUMENTS: &str = "/My Documents";
pub const MY_COMPUTER: &str = "/My Computer";
pub const MY_NETWORK_PLACES: &str = "/My Network Places";

fn path() -> std::path::PathBuf {
    crate::state_path("desktop-names")
}

fn given() -> Vec<(String, String)> {
    std::fs::read_to_string(path())
        .unwrap_or_default()
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .map(|(key, name)| (key.to_owned(), name.to_owned()))
        .collect()
}

pub fn renames(key: &str) -> bool {
    OWN.iter().any(|(k, _)| *k == key)
}

pub fn name(key: &str) -> String {
    let own = OWN.iter().find(|(k, _)| *k == key).map_or("", |(_, n)| n);
    given()
        .into_iter()
        .find(|(k, _)| k == key)
        .map_or_else(|| own.to_owned(), |(_, name)| name)
}

pub fn rename(key: &str, name: &str) {
    let mut names = given();
    names.retain(|(k, _)| k != key);
    if !name.is_empty() && !OWN.contains(&(key, name)) {
        names.push((key.to_owned(), name.to_owned()));
    }
    let text: String = names.iter().map(|(k, n)| format!("{k}\t{n}\n")).collect();
    crate::save_state(&path(), &text);
}

fn shown_path() -> std::path::PathBuf {
    crate::state_path("desktop-own-icons")
}

fn all_shown() -> Vec<String> {
    let text = std::fs::read_to_string(shown_path()).unwrap_or_default();
    text.lines().map(str::to_owned).collect()
}

/// Whether the desktop shows the icon.
pub fn shown(key: &str) -> bool {
    all_shown().iter().any(|k| k == key)
}

/// Put icons on the desktop, or take them off it, by their keys.
pub fn show(icons: &[(&str, bool)]) {
    let mut shown = all_shown();
    shown.retain(|k| !icons.iter().any(|(key, _)| k == key));
    shown.extend(icons.iter().filter(|(_, on)| *on).map(|(k, _)| (*k).into()));
    let text: String = shown.iter().map(|k| format!("{k}\n")).collect();
    crate::save_state(&shown_path(), &text);
}
