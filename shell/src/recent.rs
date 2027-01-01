//! My Recent Documents: what programs record in GTK's `recently-used.xbel`, chosen by XP's rule.
//!
//! XP's menu lists the 15 documents opened most recently, by name, and at most 10 of one type
//! (its extension): opening another drops the oldest of its type, or else the oldest of all.
//! Folders opened don't show, nor count (as `xp.sh probe recent` showed). GTK keeps every item
//! for its own time instead, so the rule is applied here, to the most recently used first.

use std::cmp::Ordering;
use std::collections::HashMap;

use gtk::prelude::*;
use gtk::{gio, glib};

use crate::desktop::{file_icon, logical_cmp};

/// How many documents XP lists.
const MAX: usize = 15;
/// How many of one type it holds.
const MAX_OF_TYPE: usize = 10;

pub struct Document {
    /// The file's name without its extension, as XP names its shortcut.
    pub name: String,
    pub icon: gio::Icon,
    pub uri: String,
    /// When it was last used, in seconds.
    pub used: i64,
}

/// The documents to list, sorted as XP sorts them.
pub fn documents() -> Vec<Document> {
    let mut items: Vec<gtk::RecentInfo> = gtk::RecentManager::default()
        .items()
        .into_iter()
        .filter(|i| i.mime_type() != "inode/directory")
        .collect();
    items.sort_by_key(|i| std::cmp::Reverse(i.modified().to_unix()));
    let named: Vec<(String, gtk::RecentInfo)> = items
        .into_iter()
        .map(|info| {
            let file_name = gio::File::for_uri(&info.uri())
                .basename()
                .map(|b| glib::filename_display_name(b).to_string())
                .unwrap_or_else(|| info.display_name().to_string());
            (file_name, info)
        })
        .collect();
    let kinds: Vec<String> = named
        .iter()
        .map(|(name, _)| extension(name).to_lowercase())
        .collect();
    let kept = kept(kinds.iter().map(String::as_str));
    let mut documents: Vec<Document> = named
        .iter()
        .zip(kept)
        .filter(|(_, keep)| *keep)
        .map(|((file_name, info), _)| {
            let mime = info.mime_type();
            let content_type = gio::content_type_from_mime_type(&mime).unwrap_or(mime);
            Document {
                name: stem(file_name).to_owned(),
                icon: file_icon(gio::content_type_get_icon(&content_type)),
                uri: info.uri().to_string(),
                used: info.modified().to_unix(),
            }
        })
        .collect();
    documents.sort_by(|a, b| match logical_cmp(&a.name, &b.name) {
        Ordering::Equal => a.uri.cmp(&b.uri),
        o => o,
    });
    documents
}

/// The folders `documents` are in, each used when the last of them was: XP records them too, but
/// shows them only where the folder itself does, in the Open dialog.
pub fn folders(documents: &[Document]) -> Vec<(gio::File, i64)> {
    let mut folders: Vec<(gio::File, i64)> = Vec::new();
    for document in documents {
        let Some(dir) = gio::File::for_uri(&document.uri).parent() else {
            continue;
        };
        match folders.iter_mut().find(|(known, _)| known.equal(&dir)) {
            Some((_, used)) => *used = document.used.max(*used),
            None => folders.push((dir, document.used)),
        }
    }
    folders
}

/// Which documents XP lists, given each one's type (its extension), most recently used first.
fn kept<'a>(kinds: impl Iterator<Item = &'a str>) -> Vec<bool> {
    let mut held = 0;
    let mut of_type: HashMap<&str, usize> = HashMap::new();
    kinds
        .map(|kind| {
            let n = of_type.entry(kind).or_default();
            if held == MAX || *n == MAX_OF_TYPE {
                return false;
            }
            held += 1;
            *n += 1;
            true
        })
        .collect()
}

/// The extension of a file name, without its dot: "" for none.
fn extension(name: &str) -> &str {
    name.rsplit_once('.')
        .filter(|(stem, _)| !stem.is_empty())
        .map_or("", |(_, ext)| ext)
}

fn stem(name: &str) -> &str {
    name.rsplit_once('.')
        .filter(|(stem, _)| !stem.is_empty())
        .map_or(name, |(stem, _)| stem)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// XP's own: an .rtf file, doc1 to doc12, Banana and apple, opened in that order (with
    /// folders between, which don't count), left the .rtf and the last ten .txt files.
    #[test]
    fn keeps_ten_of_a_type() {
        let mut opened = vec!["rtf"];
        opened.extend(["txt"; 14]);
        opened.reverse();
        let kept = kept(opened.into_iter());
        assert!(kept[..10].iter().all(|&k| k) && !kept[10..14].iter().any(|&k| k) && kept[14]);
    }

    /// Then six more .rtf files: doc5 went, and the older .rtf.
    #[test]
    fn keeps_fifteen() {
        let mut opened = vec!["rtf"];
        opened.extend(["txt"; 14]);
        opened.extend(["rtf"; 6]);
        opened.reverse();
        let kept = kept(opened.into_iter());
        assert!(kept[..15].iter().all(|&k| k) && !kept[15..].iter().any(|&k| k));
    }

    #[test]
    fn names() {
        assert_eq!(stem("notes.txt"), "notes");
        assert_eq!(stem("archive.tar.gz"), "archive.tar");
        assert_eq!(stem(".bashrc"), ".bashrc");
        assert_eq!(extension(".bashrc"), "");
        assert_eq!(extension("A.TXT"), "TXT");
    }
}
