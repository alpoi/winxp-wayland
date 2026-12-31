//! The Photo Printing Wizard's layouts (photowiz.dll's TMPLDATA.XML), and drawing a page of
//! pictures in one: on the preview and on paper alike. Lengths are in inches.

use gtk::cairo;
use gtk::gdk_pixbuf::{Pixbuf, PixbufRotation};
use gtk::pango;
use gtk::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// The printer's paper, and what it can print on of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Paper {
    /// As CUPS names it: `na_letter_8.5x11in`.
    pub media: String,
    pub width: f64,
    pub height: f64,
    pub printable: Rect,
}

/// What a layout does with a picture that hasn't its place's shape.
#[derive(Clone, Copy, PartialEq)]
enum Fit {
    /// Show all of it, turned.
    Turned,
    /// Fill the place, turned.
    CroppedTurned,
    /// Fill the place.
    Cropped,
    /// Show all of it, its name below.
    Named,
}

pub struct Layout {
    pub group: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    /// photowiz.dll's picture of it: photo-layout-*.gif (tools/extract-assets).
    pub picture: &'static str,
    fit: Fit,
    /// The size of all the places together, or none if there's one, all of the page.
    area: Option<(f64, f64)>,
    /// Where each picture goes in it: x, y, width, height.
    places: &'static [(f64, f64, f64, f64)],
}

const FULL_PAGE: [Layout; 2] = [
    Layout {
        group: "Full Page Prints",
        title: "Full page fax print:",
        description: "centered and rotated to fit",
        picture: "fullpage",
        fit: Fit::Turned,
        area: None,
        places: &[],
    },
    Layout {
        group: "Full Page Prints",
        title: "Full page photo print:",
        description: "cropped and rotated to fit",
        picture: "fullpage",
        fit: Fit::CroppedTurned,
        area: None,
        places: &[],
    },
];

/// Five across, seven down.
const CONTACT_SHEET: Layout = Layout {
    group: "Contact Sheet Prints",
    title: "Contact sheet:",
    description: "35 prints per page",
    picture: "contact",
    fit: Fit::Named,
    area: Some((8.0, 9.9995)),
    places: &{
        let mut places = [(0.0, 0.0, 1.5, 1.0); 35];
        let mut i = 0;
        while i < 35 {
            places[i].0 = (i % 5) as f64 * 1.625;
            places[i].1 = (i / 5) as f64 * 1.4285;
            i += 1;
        }
        places
    },
};

const CENTIMETRES: [Layout; 6] = [
    cutouts(
        "20 x 25 cm. Prints",
        "20 x 25 cm. cutout print:",
        "8x10",
        (7.874, 9.8425),
        &[(0.0, 0.0, 7.874, 9.8425)],
    ),
    cutouts(
        "13 x 18 cm. Prints",
        "13 x 18 cm. cutout prints:",
        "5x7",
        (7.0866, 10.433),
        &[(0.0, 0.0, 7.0866, 5.1181), (0.0, 5.3149, 7.0866, 5.1181)],
    ),
    cutouts(
        "10 x 15 cm. Prints",
        "10 x 15 cm. cutout prints:",
        "4x6",
        (7.9725, 9.8425),
        &[
            (0.0, 0.0, 3.937, 5.9055),
            (4.0355, 0.0, 3.937, 5.9055),
            (1.0335, 6.2992, 5.9055, 3.937),
        ],
    ),
    album(
        "10 x 15 cm. Prints",
        "10 x 15 cm. album prints:",
        (5.9055, 8.6614),
        &[(0.0, 0.0, 5.9055, 3.937), (0.0, 4.7244, 5.9055, 3.937)],
    ),
    cutouts(
        "9 x 13 cm. Prints",
        "9 x 13 cm. cutout prints:",
        "3x5",
        (7.2834, 10.433),
        &[
            (0.0, 0.0, 3.5433, 5.1181),
            (3.7401, 0.0, 3.5433, 5.1181),
            (0.0, 5.3149, 3.5433, 5.1181),
            (3.7401, 5.3149, 3.5433, 5.1181),
        ],
    ),
    cutouts(
        "Wallet Prints",
        "Wallet prints:",
        "wallet",
        (7.4408, 9.803),
        &[
            (0.0, 0.0, 2.3622, 3.1496),
            (2.5393, 0.0, 2.3622, 3.1496),
            (5.0786, 0.0, 2.3622, 3.1496),
            (0.0, 3.3267, 2.3622, 3.1496),
            (2.5393, 3.3267, 2.3622, 3.1496),
            (5.0786, 3.3267, 2.3622, 3.1496),
            (0.0, 6.6534, 2.3622, 3.1496),
            (2.5393, 6.6534, 2.3622, 3.1496),
            (5.0786, 6.6534, 2.3622, 3.1496),
        ],
    ),
];

const INCHES: [Layout; 6] = [
    cutouts(
        "8 x 10 in. Prints",
        "8 x 10 in. cutout print:",
        "8x10",
        (8.0, 10.0),
        &[(0.0, 0.0, 8.0, 10.0)],
    ),
    cutouts(
        "5 x 7 in. Prints",
        "5 x 7 in. cutout prints:",
        "5x7",
        (7.0, 10.25),
        &[(0.0, 0.0, 7.0, 5.0), (0.0, 5.25, 7.0, 5.0)],
    ),
    cutouts(
        "4 x 6 in. Prints",
        "4 x 6 in. cutout prints:",
        "4x6",
        (8.05, 10.375),
        &[
            (0.0, 0.0, 4.0, 6.0),
            (4.05, 0.0, 4.0, 6.0),
            (1.05, 6.375, 6.0, 4.0),
        ],
    ),
    album(
        "4 x 6 in. Prints",
        "4 x 6 in. album prints:",
        (6.0, 8.5),
        &[(0.0, 0.0, 6.0, 4.0), (0.0, 4.5, 6.0, 4.0)],
    ),
    cutouts(
        "3.5 x 5 in. Prints",
        "3.5 x 5 in. cutout prints:",
        "3x5",
        (7.25, 10.25),
        &[
            (0.0, 0.0, 3.5, 5.0),
            (3.75, 0.0, 3.5, 5.0),
            (0.0, 5.25, 3.5, 5.0),
            (3.75, 5.25, 3.5, 5.0),
        ],
    ),
    cutouts(
        "Wallet Prints",
        "Wallet prints:",
        "wallet",
        (7.75, 10.0),
        &[
            (0.0, 0.0, 2.5, 3.25),
            (2.625, 0.0, 2.5, 3.25),
            (5.25, 0.0, 2.5, 3.25),
            (0.0, 3.375, 2.5, 3.25),
            (2.625, 3.375, 2.5, 3.25),
            (5.25, 3.375, 2.5, 3.25),
            (0.0, 6.75, 2.5, 3.25),
            (2.625, 6.75, 2.5, 3.25),
            (5.25, 6.75, 2.5, 3.25),
        ],
    ),
];

const fn cutouts(
    group: &'static str,
    title: &'static str,
    picture: &'static str,
    area: (f64, f64),
    places: &'static [(f64, f64, f64, f64)],
) -> Layout {
    Layout {
        group,
        title,
        description: "cropped and rotated to fit",
        picture,
        fit: Fit::CroppedTurned,
        area: Some(area),
        places,
    }
}

const fn album(
    group: &'static str,
    title: &'static str,
    area: (f64, f64),
    places: &'static [(f64, f64, f64, f64)],
) -> Layout {
    Layout {
        group,
        title,
        description: "cropped to fit",
        picture: "4x6album",
        fit: Fit::Cropped,
        area: Some(area),
        places,
    }
}

/// The layouts for a country that measures in inches or not, those of a group together.
pub fn all(metric: bool) -> Vec<&'static Layout> {
    let sized: &[Layout] = if metric { &CENTIMETRES } else { &INCHES };
    FULL_PAGE
        .iter()
        .chain([&CONTACT_SHEET])
        .chain(sized)
        .collect()
}

/// A picture to print: its name, and the picture itself, upright.
pub struct Picture {
    pub name: String,
    pub pixbuf: Pixbuf,
}

impl Layout {
    /// How many pictures go on a page.
    pub fn per_page(&self) -> usize {
        self.places.len().max(1)
    }

    /// Whether all its places are on what can be printed on. Those that aren't are cut off, as
    /// XP does: the sizes are what they say.
    pub fn fits(&self, paper: &Paper) -> bool {
        self.area.is_none_or(|(width, height)| {
            width <= paper.printable.width && height <= paper.printable.height
        })
    }

    /// Where the pictures go on a sheet of paper: in the middle of what can be printed on.
    pub fn places(&self, paper: &Paper) -> Vec<Rect> {
        let page = paper.printable;
        let Some((width, height)) = self.area else {
            return vec![page];
        };
        let left = page.x + (page.width - width) / 2.0;
        let top = page.y + (page.height - height) / 2.0;
        self.places
            .iter()
            .map(|&(x, y, width, height)| Rect {
                x: left + x,
                y: top + y,
                width,
                height,
            })
            .collect()
    }

    /// Whether a picture lies across the place it goes in, so it's turned a quarter to the right.
    pub fn turns(&self, (width, height): (i32, i32), place: Rect) -> bool {
        matches!(self.fit, Fit::Turned | Fit::CroppedTurned)
            && (width >= height) != (place.width >= place.height)
    }

    /// Draw a picture in its place, as `scale` maps inches to the units of `cr`, on whole ones if
    /// they're the screen's (`whole`): then a side partly over a pixel covers it.
    pub fn draw(
        &self,
        cr: &cairo::Context,
        picture: &Picture,
        place: Rect,
        scale: (f64, f64),
        whole: bool,
    ) -> Result<(), cairo::Error> {
        let turned = self
            .turns((picture.pixbuf.width(), picture.pixbuf.height()), place)
            .then(|| picture.pixbuf.rotate_simple(PixbufRotation::Clockwise))
            .flatten();
        let pixbuf = turned.as_ref().unwrap_or(&picture.pixbuf);
        let (width, height) = (f64::from(pixbuf.width()), f64::from(pixbuf.height()));
        let mut to = place;
        if matches!(self.fit, Fit::Turned | Fit::Named) {
            let scale = (place.width / width).min(place.height / height);
            to.width = width * scale;
            to.height = height * scale;
            to.x += (place.width - to.width) / 2.0;
            to.y += (place.height - to.height) / 2.0;
        }
        let edges = |from: f64, size: f64, scale: f64| {
            let (from, to) = (from * scale, (from + size) * scale);
            match self.fit {
                _ if !whole => (from, to),
                // XP's contact sheet's end a pixel sooner.
                Fit::Named => (from.floor(), to.floor()),
                _ => (from.floor(), to.ceil()),
            }
        };
        let (left, right) = edges(to.x, to.width, scale.0);
        let (top, bottom) = edges(to.y, to.height, scale.1);
        // The picture's middle, as much as has the place's shape.
        let zoom = ((right - left) / width).max((bottom - top) / height);
        cr.save()?;
        cr.rectangle(left, top, right - left, bottom - top);
        cr.clip();
        cr.translate(f64::midpoint(left, right), f64::midpoint(top, bottom));
        cr.scale(zoom, zoom);
        cr.set_source_pixbuf(pixbuf, -width / 2.0, -height / 2.0);
        cr.source().set_extend(cairo::Extend::Pad);
        cr.paint()?;
        cr.restore()?;
        if self.fit == Fit::Named {
            draw_name(cr, &picture.name, place, scale)?;
        }
        Ok(())
    }
}

/// A picture's name in the middle, a twentieth of an inch below it, in 8-point Arial, as XP sends
/// it to a PostScript printer.
fn draw_name(
    cr: &cairo::Context,
    name: &str,
    place: Rect,
    scale: (f64, f64),
) -> Result<(), cairo::Error> {
    let layout = pangocairo::functions::create_layout(cr);
    let mut font = pango::FontDescription::from_string("Arial");
    font.set_absolute_size(8.0 / 72.0 * scale.1 * f64::from(pango::SCALE));
    layout.set_font_description(Some(&font));
    layout.set_text(name);
    layout.set_width((place.width * scale.0 * f64::from(pango::SCALE)) as i32);
    layout.set_alignment(pango::Alignment::Center);
    layout.set_ellipsize(pango::EllipsizeMode::End);
    cr.set_source_rgb(0.0, 0.0, 0.0);
    cr.move_to(place.x * scale.0, (place.y + place.height + 0.05) * scale.1);
    pangocairo::functions::show_layout(cr, &layout);
    cr.status()
}

/// `pictures` as they come one after another, each as often as it's used, in pages.
pub fn pages(pictures: usize, uses: usize, per_page: usize) -> Vec<Vec<usize>> {
    let each: Vec<usize> = (0..pictures)
        .flat_map(|i| std::iter::repeat_n(i, uses))
        .collect();
    each.chunks(per_page.max(1))
        .map(<[usize]>::to_vec)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The reference XP's printer's paper, on its 176x228 preview, 1px of it the edge.
    fn letter() -> Paper {
        Paper {
            media: "na_letter_8.5x11in".to_owned(),
            width: 8.5,
            height: 11.0,
            printable: Rect {
                x: 0.25,
                y: 1.0 / 6.0,
                width: 8.0,
                height: 11.0 - 1.0 / 3.0,
            },
        }
    }

    #[test]
    fn places_are_xps() {
        let on_preview = |place: Rect| {
            let (sx, sy) = (174.0 / 8.5, 226.0 / 11.0);
            let (left, top) = ((1.0 + place.x * sx).floor(), (1.0 + place.y * sy).floor());
            let right = (1.0 + (place.x + place.width) * sx).ceil();
            let bottom = (1.0 + (place.y + place.height) * sy).ceil();
            (
                left as i32,
                top as i32,
                (right - left) as i32,
                (bottom - top) as i32,
            )
        };
        let layouts = all(true);
        let places = |i: usize| -> Vec<_> {
            let places = layouts[i].places(&letter());
            places.into_iter().map(on_preview).collect()
        };
        assert_eq!(places(1), [(6, 4, 164, 220)]);
        assert_eq!(places(3), [(7, 12, 162, 204)]);
        assert_eq!(places(4), [(15, 6, 146, 106), (15, 116, 146, 106)]);
        assert_eq!(places(6), [(27, 25, 122, 81), (27, 122, 122, 81)]);
        assert_eq!(
            places(7)[..3],
            [(13, 6, 73, 106), (90, 6, 73, 106), (13, 116, 73, 106)]
        );
    }

    /// XP's PostScript printer, whose A4 has wider margins than some layouts leave.
    #[test]
    fn a_layout_keeps_its_size_on_paper_too_small() {
        let points = 72.0;
        let paper = Paper {
            media: "iso_a4_210x297mm".to_owned(),
            width: 210.0 / 25.4,
            height: 297.0 / 25.4,
            printable: Rect {
                x: 21.0 / points,
                y: 18.0 / points,
                width: 544.0 / points,
                height: 770.0 / points,
            },
        };
        let layouts = all(true);
        let fits: Vec<bool> = layouts.iter().map(|l| l.fits(&paper)).collect();
        assert_eq!(fits[..6], [true, true, false, false, true, false]);
        let place = layouts[3].places(&paper)[0];
        assert_eq!((place.width, place.height), (7.874, 9.8425));
        // 3px and 14px into XP's 161x228 preview.
        assert_eq!((1.0 + place.x * 159.0 / paper.width).floor(), 3.0);
        assert_eq!((1.0 + place.y * 226.0 / paper.height).floor(), 14.0);
    }

    #[test]
    fn pictures_are_used_in_turn() {
        assert_eq!(pages(2, 2, 3), [vec![0, 0, 1], vec![1]]);
        assert_eq!(pages(1, 1, 35), [vec![0]]);
        assert!(pages(0, 3, 1).is_empty());
    }
}
