//! The desktop's background, which Display Properties' Desktop tab (display_properties.rs) sets
//! and the desktop draws: a picture or none, its position and the colour around it. Kept in
//! `$XDG_STATE_HOME/winxp-wayland/background`, a line for each with a tab after its name; Bliss,
//! stretched, over Luna's blue until it's set.
//!
//! Pictures are drawn as XP was measured to, with test pictures at 800x600 (`xp.sh probe`, and
//! their pixels compared):
//!
//! - Center and Tile unscaled, tiled from the screen's top-left corner, each over the whole
//!   screen, the taskbar's part too.
//! - Stretch over the whole screen whatever the picture's shape, between the nearest four pixels,
//!   the picture's corner pixels on the screen's. XP's differ by less than 1 level on average,
//!   4 at most.
//! - In Display Properties, on a monitor whose screen is 152x112 and in Themes' sample, scaled as
//!   the screen to that, each pixel the nearest one.

use std::path::{Path, PathBuf};

use gtk::gdk_pixbuf::Pixbuf;
use gtk::prelude::*;
use gtk::{cairo, glib};

/// Luna's blue, [SysMetrics]' Background.
const BLUE: [u8; 3] = [0x00, 0x4e, 0x98];
/// The screen of Display Properties' monitor.
pub const PREVIEW: (i32, i32) = (152, 112);
/// The pictures XP takes, by their names' ends, but for Web pages.
pub const SUFFIXES: [&str; 6] = ["bmp", "gif", "jpg", "jpeg", "dib", "png"];
/// A picture wider or higher than this is stretched when it's chosen, others tiled: XP tiles its
/// own patterns, up to 256x256, and stretched test pictures from 266x200 and 100x600 up.
const TILED: i32 = 256;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Position {
    Center,
    Tile,
    Stretch,
}

impl Position {
    /// In the order of Display Properties' list.
    pub const ALL: [(Position, &str); 3] = [
        (Position::Center, "Center"),
        (Position::Tile, "Tile"),
        (Position::Stretch, "Stretch"),
    ];

    /// What XP gives a picture when it's chosen.
    pub fn of(picture: &Pixbuf) -> Self {
        if picture.width() > TILED || picture.height() > TILED {
            Self::Stretch
        } else {
            Self::Tile
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Background {
    pub picture: Option<PathBuf>,
    pub position: Position,
    pub color: [u8; 3],
}

impl Default for Background {
    fn default() -> Self {
        Self {
            picture: None,
            position: Position::Stretch,
            color: BLUE,
        }
    }
}

fn path() -> PathBuf {
    crate::state_path("background")
}

/// XP's own pictures, in the first data folder that has any.
fn own() -> Option<PathBuf> {
    (glib::system_data_dirs().iter())
        .map(|dir| dir.join("winxp/wallpaper"))
        .find(|dir| dir.is_dir())
}

/// Bliss, if it was extracted: a .bmp as XP installs it, or the CD's .jpg.
fn bliss() -> Option<PathBuf> {
    let dir = own()?;
    ["Bliss.bmp", "Bliss.jpg"]
        .iter()
        .map(|name| dir.join(name))
        .find(|path| path.is_file())
}

/// The pictures Display Properties lists, by name: XP's own and My Pictures', not those in its
/// folders.
pub fn pictures() -> Vec<PathBuf> {
    let dirs = own()
        .into_iter()
        .chain(glib::user_special_dir(glib::UserDirectory::Pictures));
    let mut pictures: Vec<PathBuf> = dirs
        .filter_map(|dir| std::fs::read_dir(dir).ok())
        .flat_map(|files| files.flatten().map(|file| file.path()))
        .filter(|path| is_picture(path) && path.is_file())
        .collect();
    pictures.sort_by_key(|path| name(path).to_lowercase());
    pictures
}

fn is_picture(path: &Path) -> bool {
    let suffix = path.extension().and_then(|suffix| suffix.to_str());
    suffix.is_some_and(|suffix| SUFFIXES.iter().any(|s| s.eq_ignore_ascii_case(suffix)))
}

/// What the list calls a picture.
pub fn name(path: &Path) -> String {
    path.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// The size of the screen a widget is on.
pub fn screen(widget: &impl IsA<gtk::Widget>) -> Option<(i32, i32)> {
    let surface = widget.native()?.surface()?;
    let monitor = widget.display().monitor_at_surface(&surface)?;
    Some((monitor.geometry().width(), monitor.geometry().height()))
}

impl Background {
    pub fn kept() -> Self {
        match std::fs::read_to_string(path()) {
            Ok(text) => Self::parse(&text),
            Err(_) => Self::first(),
        }
    }

    /// The one before any is set, the Windows XP theme's.
    pub fn first() -> Self {
        Self {
            picture: bliss(),
            ..Self::default()
        }
    }

    fn parse(text: &str) -> Self {
        let mut kept = Self::default();
        for (name, value) in text.lines().filter_map(|line| line.split_once('\t')) {
            match name {
                "picture" if !value.is_empty() => kept.picture = Some(value.into()),
                "position" => {
                    if let Some((position, _)) = Position::ALL.iter().find(|(_, n)| *n == value) {
                        kept.position = *position;
                    }
                }
                "color" => {
                    if let Ok(rgb) = u32::from_str_radix(value, 16) {
                        let [_, r, g, b] = rgb.to_be_bytes();
                        kept.color = [r, g, b];
                    }
                }
                _ => {}
            }
        }
        kept
    }

    fn text(&self) -> String {
        let picture = self.picture.as_deref().unwrap_or(Path::new(""));
        let position = Position::ALL.iter().find(|(p, _)| *p == self.position);
        let [r, g, b] = self.color;
        format!(
            "picture\t{}\nposition\t{}\ncolor\t{r:02x}{g:02x}{b:02x}\n",
            picture.display(),
            position.map_or("", |(_, name)| name),
        )
    }

    pub fn keep(&self) {
        crate::save_state(&path(), &self.text());
    }

    /// Its picture, if it has one that can be read.
    pub fn load(&self) -> Option<Pixbuf> {
        let path = self.picture.as_ref()?;
        Pixbuf::from_file(path)
            .inspect_err(|e| log!("cannot load {}: {e}", path.display()))
            .ok()
    }

    /// It as a `screen` shows it, `size` from its top-left corner.
    pub fn paint(
        &self,
        picture: Option<&Pixbuf>,
        size: (i32, i32),
        screen: (i32, i32),
    ) -> Result<cairo::ImageSurface, cairo::Error> {
        let Some(picture) = picture.map(|p| Pixels::of(p, self.color)) else {
            return surface(size, |_, _| self.color);
        };
        if self.position == Position::Stretch {
            let along = |from: i32, to: i32| {
                let step = f64::from(from - 1) / f64::from((to - 1).max(1));
                move |at: i32| {
                    let at = f64::from(at) * step;
                    (at as i32, ((at as i32 + 1).min(from - 1)), at.fract())
                }
            };
            let across = along(picture.width, screen.0);
            let down = along(picture.height, screen.1);
            return surface(size, |x, y| {
                let ((left, right, over), (top, bottom, under)) = (across(x), down(y));
                let corners = [(left, top), (right, top), (left, bottom), (right, bottom)]
                    .map(|(x, y)| picture.at(x, y).map(f64::from));
                let mix = |a: f64, b: f64, much: f64| a + (b - a) * much;
                std::array::from_fn(|c| {
                    let [a, b, d, e] = corners.map(|corner| corner[c]);
                    mix(mix(a, b, over), mix(d, e, over), under) as u8
                })
            });
        }
        self.place(&picture, (picture.width, picture.height), size, screen)
    }

    /// It in Display Properties, where `size` stands for a `screen`.
    pub fn preview(
        &self,
        picture: Option<&Pixbuf>,
        size: (i32, i32),
        screen: (i32, i32),
    ) -> Result<cairo::ImageSurface, cairo::Error> {
        let Some(picture) = picture.map(|p| Pixels::of(p, self.color)) else {
            return surface(size, |_, _| self.color);
        };
        let scaled = |size: i32, to: i32, screen: i32| {
            let scaled = f64::from(size) * f64::from(to) / f64::from(screen);
            (scaled.round() as i32).max(1)
        };
        let to = match self.position {
            Position::Stretch => size,
            _ => (
                scaled(picture.width, size.0, screen.0),
                scaled(picture.height, size.1, screen.1),
            ),
        };
        self.place(&picture, to, size, size)
    }

    /// The picture scaled `to` a size, each pixel the nearest, in the middle of the screen or
    /// tiled over it.
    fn place(
        &self,
        picture: &Pixels,
        to: (i32, i32),
        size: (i32, i32),
        screen: (i32, i32),
    ) -> Result<cairo::ImageSurface, cairo::Error> {
        let nearest = |at: i32, to: i32, from: i32| {
            let at = (2 * i64::from(at) + 1) * i64::from(from) / (2 * i64::from(to));
            at as i32
        };
        let (left, top) = ((screen.0 - to.0) / 2, (screen.1 - to.1) / 2);
        surface(size, |x, y| {
            let (x, y) = if self.position == Position::Tile {
                (x % to.0, y % to.1)
            } else {
                (x - left, y - top)
            };
            if (0..to.0).contains(&x) && (0..to.1).contains(&y) {
                let x = nearest(x, to.0, picture.width);
                picture.at(x, nearest(y, to.1, picture.height))
            } else {
                self.color
            }
        })
    }
}

/// A picture's pixels, its see-through parts over a colour.
struct Pixels {
    width: i32,
    height: i32,
    pixels: Vec<[u8; 3]>,
}

impl Pixels {
    fn of(picture: &Pixbuf, under: [u8; 3]) -> Self {
        let (width, height) = (picture.width(), picture.height());
        let channels = picture.n_channels() as usize;
        let bytes = picture.read_pixel_bytes();
        let row =
            |y: i32| &bytes[(y * picture.rowstride()) as usize..][..width as usize * channels];
        let pixel = |p: &[u8]| {
            let alpha = p.get(3).map_or(255, |a| u32::from(*a));
            std::array::from_fn(|c| {
                let mixed = u32::from(p[c]) * alpha + u32::from(under[c]) * (255 - alpha);
                ((mixed + 127) / 255) as u8
            })
        };
        let pixels = (0..height)
            .flat_map(|y| row(y).chunks_exact(channels).map(pixel))
            .collect();
        Self {
            width,
            height,
            pixels,
        }
    }

    fn at(&self, x: i32, y: i32) -> [u8; 3] {
        self.pixels[y as usize * self.width as usize + x as usize]
    }
}

/// A surface, each of its pixels as `pixel` says.
pub fn surface(
    (width, height): (i32, i32),
    pixel: impl Fn(i32, i32) -> [u8; 3],
) -> Result<cairo::ImageSurface, cairo::Error> {
    let mut surface = cairo::ImageSurface::create(cairo::Format::Rgb24, width, height)?;
    let stride = surface.stride() as usize;
    {
        let mut data = surface.data().map_err(|_| cairo::Error::SurfaceFinished)?;
        for (y, row) in (0..height).zip(data.chunks_exact_mut(stride)) {
            for (x, out) in (0..width).zip(row.as_chunks_mut::<4>().0) {
                let [r, g, b] = pixel(x, y);
                *out = u32::from_be_bytes([0, r, g, b]).to_ne_bytes();
            }
        }
    }
    Ok(surface)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gtk::gdk_pixbuf::Colorspace;

    /// A picture whose red is its column and green its row.
    fn picture(width: i32, height: i32) -> Pixbuf {
        let picture = Pixbuf::new(Colorspace::Rgb, false, 8, width, height).unwrap();
        for y in 0..height {
            for x in 0..width {
                picture.put_pixel(x as u32, y as u32, x as u8, y as u8, 0, 255);
            }
        }
        picture
    }

    fn at(surface: &mut cairo::ImageSurface, x: usize, y: usize) -> [u8; 3] {
        let stride = surface.stride() as usize;
        let data = surface.data().unwrap();
        let pixel = data[y * stride + x * 4..][..4].try_into().unwrap();
        let [_, r, g, b] = u32::from_ne_bytes(pixel).to_be_bytes();
        [r, g, b]
    }

    fn placed(position: Position) -> Background {
        Background {
            position,
            ..Background::default()
        }
    }

    #[test]
    fn keeps_what_was_set() {
        let set = Background {
            picture: Some("/home/a b/c.png".into()),
            position: Position::Tile,
            color: [0xff, 0, 0x80],
        };
        assert_eq!(Background::parse(&set.text()), set);
        let none = Background::default();
        assert_eq!(Background::parse(&none.text()), none);
    }

    #[test]
    fn stretches_corner_to_corner() {
        let stretched = placed(Position::Stretch);
        let mut s = (stretched.paint(Some(&picture(3, 2)), (5, 4), (5, 4))).unwrap();
        assert_eq!(at(&mut s, 0, 0), [0, 0, 0]);
        assert_eq!(at(&mut s, 2, 0), [1, 0, 0]);
        assert_eq!(at(&mut s, 4, 3), [2, 1, 0]);
    }

    #[test]
    fn centres_and_tiles_unscaled() {
        let picture = picture(4, 4);
        let mut s = (placed(Position::Center).paint(Some(&picture), (8, 6), (8, 8))).unwrap();
        assert_eq!(at(&mut s, 1, 3), BLUE);
        assert_eq!(at(&mut s, 2, 2), [0, 0, 0]);
        assert_eq!(at(&mut s, 5, 5), [3, 3, 0]);
        let mut s = (placed(Position::Tile).paint(Some(&picture), (8, 6), (8, 8))).unwrap();
        assert_eq!(at(&mut s, 7, 5), [3, 1, 0]);
    }

    /// The columns XP took of a 1600x1200 picture, and where it put one of 400x200.
    #[test]
    fn previews_as_xps() {
        let wide = picture(250, 250);
        let mut s = (placed(Position::Tile).preview(Some(&wide), PREVIEW, (125, 125))).unwrap();
        // 250 columns to 304, each the one under its middle.
        assert_eq!(at(&mut s, 0, 0)[0], 0);
        assert_eq!(at(&mut s, 151, 0)[0], 124);
        let small = picture(200, 100);
        let mut s = (placed(Position::Center).preview(Some(&small), PREVIEW, (400, 300))).unwrap();
        assert_eq!(at(&mut s, 37, 50), BLUE);
        assert_eq!(at(&mut s, 38, 37)[0], 1);
        assert_eq!(at(&mut s, 38, 36), BLUE);
    }
}
