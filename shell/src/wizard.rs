//! What XP's wizards (comctl32's property sheets) have in common: the pages' tops, their pictures
//! and progress bars, laid out as the Extraction Wizard's (extraction_wizard.rs) and the Photo
//! Printing Wizard's (photo_wizard.rs).

use gtk::prelude::*;

use crate::file_progress;

/// From one of a bar's blocks to the next.
const STEP: i32 = 8;

/// A page of the wizard's, `width` by `height`.
pub fn page(fixed: &gtk::Fixed, (width, height): (i32, i32)) -> gtk::Fixed {
    let page = gtk::Fixed::new();
    page.set_size_request(width, height);
    fixed.put(&page, 0.0, 0.0);
    page
}

/// A box drawn by the style sheet, at X, Y, WIDTH, HEIGHT.
pub fn panel(
    page: &gtk::Fixed,
    class: &str,
    (x, y, width, height): (i32, i32, i32, i32),
) -> gtk::Box {
    let panel = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    panel.add_css_class(class);
    panel.set_size_request(width, height);
    page.put(&panel, x.into(), y.into());
    panel
}

/// One of the wizard's pictures, or what stands for it.
pub fn picture(bitmap: Option<gtk::gdk::Texture>, width: i32, height: i32) -> gtk::Box {
    let picture = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    picture.add_css_class("picture");
    picture.set_size_request(width, height);
    if let Some(bitmap) = bitmap {
        picture.append(&gtk::Picture::for_paintable(&bitmap));
    }
    picture
}

pub fn label(page: &gtk::Fixed, text: &str, x: i32, y: i32) -> gtk::Label {
    let label = gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .yalign(0.0)
        .build();
    page.put(&label, x.into(), y.into());
    label
}

pub fn button(page: &gtk::Fixed, label: &str, x: i32, y: i32) -> gtk::Button {
    let button = gtk::Button::with_mnemonic(label);
    button.set_size_request(75, 23);
    page.put(&button, x.into(), y.into());
    button
}

/// The top of a page after the first, `width` across, with the wizard's small picture.
pub fn header(
    page: &gtk::Fixed,
    width: i32,
    title: &str,
    subtitle: &str,
    bitmap: Option<gtk::gdk::Texture>,
) {
    panel(page, "white", (0, 0, width, 58));
    label(page, title, 22, 10).add_css_class("title");
    label(page, subtitle, 44, 25);
    page.put(&picture(bitmap, 49, 49), (width - 54).into(), 5.0);
    panel(page, "etched", (0, 58, width, 2));
}

/// A progress bar, and its blocks: every STEP px from its left, the last cut short.
pub fn bar(page: &gtk::Fixed, (x, y, width, height): (i32, i32, i32, i32)) -> Vec<gtk::Box> {
    panel(page, "track", (x, y, width, height));
    (0..(width - 8 + STEP - 1) / STEP)
        .map(|i| {
            let left = 4 + i * STEP;
            let size = ((width - 4 - left).min(6), height - 6);
            let block = panel(page, "block", (x + left, y + 3, size.0, size.1));
            block.set_visible(false);
            block
        })
        .collect()
}

/// Fill a bar `width` across to `done` of `of`.
pub fn fill(blocks: &[gtk::Box], width: i32, done: usize, of: usize) {
    let lit = file_progress::blocks(width as u64, done as u64, of as u64);
    for (i, block) in blocks.iter().enumerate() {
        block.set_visible((i as u64) < lit);
    }
}
