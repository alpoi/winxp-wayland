//! The Open dialog's thumbnails, pixel for pixel as shimgvw.dll and shell32 make them (scenes
//! `open-dialog-thumbnails*`).
//!
//! As seen in XP:
//!
//! - A picture is made smaller by averaging the pixels each of its own covers, across, then down.
//!   A smaller one stays as it is. What's see-through is on white.
//! - A JPEG's own thumbnail is used when it has one. Otherwise it's read at the smallest of a half,
//!   a quarter and an eighth of its size that will do, as a folder's pictures always are.
//! - A folder shows its `folder.jpg`, or else its four newest pictures, and is then kept as a JPEG
//!   of quality 90, whose traces show.

use std::cmp::Reverse;
use std::path::{Path, PathBuf};

use gtk::gdk_pixbuf::{Colorspace, Pixbuf, PixbufLoader};
use gtk::prelude::*;
use gtk::{gdk, gio, glib};

use crate::luna;

/// The square a thumbnail is in.
pub const SIZE: i32 = 96;
/// Where a folder's four pictures go, in squares, and where one `folder.jpg` does.
const IN_FOLDER: [(i32, i32); 4] = [(7, 11), (49, 11), (7, 52), (49, 52)];
const IN_FOLDER_SIZE: i32 = 40;
const ONE_IN_FOLDER: i32 = 82;
const QUALITY: &str = "90";

/// A picture's pixels, red, green and blue, which unlike a pixbuf can come from another thread.
#[derive(Clone, Debug, PartialEq)]
pub struct Pixels {
    width: usize,
    height: usize,
    bytes: Vec<u8>,
}

/// A file's thumbnail, if it's a picture or a folder of some.
pub fn of(path: &Path) -> Option<Pixels> {
    // A link's own name says nothing of its type.
    let path = path.canonicalize().ok()?;
    if path.is_dir() {
        return folder(&path);
    }
    if !is_picture(&path) {
        return None;
    }
    picture(&path, SIZE, true)
}

/// A shortcut's arrow for icons of 48px, which XP doesn't have: its 32px one stretched, each pixel
/// between those around it, but what's see-through as the nearest is. `over` a thumbnail, its white
/// is see-through too.
pub fn large_arrow(arrow: &Pixbuf, over: bool) -> Option<Pixbuf> {
    const TO: usize = 48;
    let (from, channels) = (arrow.width() as usize, arrow.n_channels() as usize);
    if channels != 4 || from != arrow.height() as usize {
        return None;
    }
    let (read, stride) = (arrow.read_pixel_bytes(), arrow.rowstride() as usize);
    let pixel = |x: usize, y: usize| &read[y * stride + 4 * x..][..4];
    let level = |x: usize, y: usize, channel: usize| {
        let pixel = pixel(x.min(from - 1), y.min(from - 1));
        f64::from(pixel[channel]) * f64::from(pixel[3]) / 255.0
    };
    let step = (from - 1) as f64 / (TO - 1) as f64;
    let mut bytes = Vec::with_capacity(4 * TO * TO);
    for (y, x) in (0..TO).flat_map(|y| (0..TO).map(move |x| (y, x))) {
        let (across, down) = (x as f64 * step, y as f64 * step);
        let (left, top) = (across as usize, down as usize);
        for channel in 0..3 {
            let row = |y: usize| {
                let (a, b) = (level(left, y, channel), level(left + 1, y, channel));
                (a + (b - a) * across.fract()).floor()
            };
            bytes.push((row(top) + (row(top + 1) - row(top)) * down.fract()) as u8);
        }
        let nearest = |at: usize| (2 * at + 1) * from / (2 * TO);
        let alpha = pixel(nearest(x), nearest(y))[3];
        let white = bytes.ends_with(&[255; 3]);
        bytes.push(if over && white { 0 } else { alpha });
    }
    let size = TO as i32;
    let bytes = glib::Bytes::from_owned(bytes);
    Some(Pixbuf::from_bytes(
        &bytes,
        Colorspace::Rgb,
        true,
        8,
        size,
        size,
        4 * size,
    ))
}

fn is_picture(path: &Path) -> bool {
    let (kind, _) = gio::content_type_guess(Some(path), None::<&[u8]>);
    gio::content_type_get_mime_type(&kind).is_some_and(|mime| mime.starts_with("image/"))
}

/// A picture, no side of it longer than `most`.
fn picture(path: &Path, most: i32, own: bool) -> Option<Pixels> {
    let (_, width, height) = Pixbuf::file_info(path)?;
    let (to_width, to_height) = fitted(width, height, most);
    let bytes = std::fs::read(path).ok()?;
    let embedded = own.then(|| embedded(&bytes)).flatten();
    let embedded = embedded.and_then(|jpeg| load(jpeg, None));
    let embedded =
        embedded.filter(|own| own.width >= to_width as usize && own.height >= to_height as usize);
    let pixels = match embedded {
        Some(pixels) => pixels,
        None => {
            let jpeg = bytes.starts_with(&[0xff, 0xd8]);
            let part = [8, 4, 2].into_iter().find(|part| {
                jpeg && (width + part - 1) / part >= to_width
                    && (height + part - 1) / part >= to_height
            });
            let size = part.map(|part| ((width + part - 1) / part, (height + part - 1) / part));
            load(&bytes, size)?
        }
    };
    Some(pixels.averaged(to_width as usize, to_height as usize))
}

/// The size a picture has when no side of it may be longer than `most`.
fn fitted(width: i32, height: i32, most: i32) -> (i32, i32) {
    let longest = width.max(height);
    if longest <= most {
        return (width, height);
    }
    let fit = |side: i32| {
        let (side, most, longest) = (i64::from(side), i64::from(most), i64::from(longest));
        ((2 * side * most + longest) / (2 * longest)).max(1) as i32
    };
    (fit(width), fit(height))
}

/// A picture on white, read at `size`.
fn load(bytes: &[u8], size: Option<(i32, i32)>) -> Option<Pixels> {
    let loader = PixbufLoader::new();
    if let Some((width, height)) = size {
        loader.connect_size_prepared(move |loader, _, _| loader.set_size(width, height));
    }
    let written = loader.write(bytes);
    // It must be closed, whatever it has read.
    let closed = loader.close();
    written.and(closed).ok()?;
    Some(Pixels::on_white(&loader.pixbuf()?))
}

/// The thumbnail in a JPEG: Photoshop's, or a camera's.
fn embedded(jpeg: &[u8]) -> Option<&[u8]> {
    let mut rest = jpeg.strip_prefix(&[0xff, 0xd8])?;
    while let [0xff, marker, high, low, ..] = *rest {
        // The picture itself: no more about it.
        if marker == 0xda {
            break;
        }
        let end = 2 + usize::from(u16::from_be_bytes([high, low]));
        let segment = rest.get(4..end)?;
        let found = match marker {
            0xed => segment.strip_prefix(b"Photoshop 3.0\0").and_then(photoshop),
            0xe1 => segment.strip_prefix(b"Exif\0\0").and_then(exif),
            _ => None,
        };
        if found.is_some() {
            return found;
        }
        rest = &rest[end..];
    }
    None
}

/// Image resource 1036, a JPEG after a header of 28 bytes.
fn photoshop(mut rest: &[u8]) -> Option<&[u8]> {
    while let Some(resource) = rest.strip_prefix(b"8BIM") {
        let id = u16::from_be_bytes(resource.get(..2)?.try_into().ok()?);
        // Its name, with its length, and its data are padded to even.
        let name = (usize::from(*resource.get(2)?) + 2) & !1;
        let data = resource.get(2 + name..)?;
        let size = u32::from_be_bytes(data.get(..4)?.try_into().ok()?) as usize;
        let data = &data[4..];
        if id == 1036 {
            return data.get(28..size);
        }
        rest = data.get(size.checked_next_multiple_of(2)?..)?;
    }
    None
}

/// The second directory's JPEGInterchangeFormat and its length.
fn exif(tiff: &[u8]) -> Option<&[u8]> {
    let little = tiff.starts_with(b"II");
    let number = |at: usize, size: usize| -> Option<usize> {
        let bytes = tiff.get(at..at.checked_add(size)?)?;
        let add = |sum: usize, byte: &u8| sum << 8 | usize::from(*byte);
        Some(if little {
            bytes.iter().rev().fold(0, add)
        } else {
            bytes.iter().fold(0, add)
        })
    };
    let first = number(4, 4)?;
    let second = number(first + 2 + 12 * number(first, 2)?, 4)?;
    if second == 0 {
        return None;
    }
    let value = |tag: usize| {
        let mut entries = (0..number(second, 2)?).map(|i| second + 2 + 12 * i);
        number(entries.find(|&at| number(at, 2) == Some(tag))? + 8, 4)
    };
    let start = value(0x201)?;
    tiff.get(start..start.checked_add(value(0x202)?)?)
}

/// A folder with pictures: XP's large folder, with them on it. Without XP's, only its icon shows.
fn folder(dir: &Path) -> Option<Pixels> {
    let mut ground = Pixels::on_white(&luna::open_folder()?);
    let mut pictures: Vec<(PathBuf, _)> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| is_picture(path) && path.is_file())
        .filter(|path| {
            !path
                .file_name()
                .is_some_and(|n| n.as_encoded_bytes()[0] == b'.')
        })
        .map(|path| {
            let modified = path.metadata().and_then(|about| about.modified()).ok();
            (path, modified)
        })
        .collect();
    let one = pictures.iter().find(|(path, _)| {
        path.file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case("folder.jpg"))
    });
    if let Some(one) = one.and_then(|(path, _)| picture(path, ONE_IN_FOLDER, false)) {
        let (x, y) = IN_FOLDER[0];
        ground.put(&one, (x, y), ONE_IN_FOLDER);
        return ground.kept();
    }
    pictures.sort_by(|(a, _), (b, _)| a.cmp(b));
    pictures.sort_by_key(|&(_, modified)| Reverse(modified));
    let shown = pictures
        .iter()
        .filter_map(|(path, _)| picture(path, IN_FOLDER_SIZE, false));
    let shown: Vec<Pixels> = shown.take(IN_FOLDER.len()).collect();
    if shown.is_empty() {
        return None;
    }
    for (picture, at) in shown.iter().zip(IN_FOLDER) {
        ground.put(picture, at, IN_FOLDER_SIZE);
    }
    ground.kept()
}

impl Pixels {
    fn on_white(pixbuf: &Pixbuf) -> Pixels {
        let (width, height) = (pixbuf.width() as usize, pixbuf.height() as usize);
        let (stride, channels) = (pixbuf.rowstride() as usize, pixbuf.n_channels() as usize);
        let from = pixbuf.read_pixel_bytes();
        let mut bytes = Vec::with_capacity(3 * width * height);
        for row in from.chunks(stride).take(height) {
            for pixel in row.chunks_exact(channels).take(width) {
                let alpha = pixel.get(3).map_or(255, |&alpha| u32::from(alpha));
                bytes.extend(pixel[..3].iter().map(|&level| {
                    ((u32::from(level) * alpha + 255 * (255 - alpha) + 127) / 255) as u8
                }));
            }
        }
        Pixels {
            width,
            height,
            bytes,
        }
    }

    pub fn pixbuf(self) -> Pixbuf {
        let (width, height) = (self.width as i32, self.height as i32);
        let bytes = glib::Bytes::from_owned(self.bytes);
        Pixbuf::from_bytes(&bytes, Colorspace::Rgb, false, 8, width, height, 3 * width)
    }

    /// Made smaller, each pixel the mean of those it covers, rounded across and then down.
    fn averaged(self, width: usize, height: usize) -> Pixels {
        if (width, height) == (self.width, self.height) {
            return self;
        }
        let mut across = Vec::with_capacity(3 * width * self.height);
        let covered = covers(self.width, width);
        for row in self.bytes.chunks_exact(3 * self.width) {
            for cover in &covered {
                across.extend(
                    (0..3).map(|channel| mean(cover, self.width, |x| row[3 * x + channel])),
                );
            }
        }
        let mut bytes = Vec::with_capacity(3 * width * height);
        for cover in &covers(self.height, height) {
            bytes.extend(
                (0..3 * width).map(|at| mean(cover, self.height, |y| across[3 * width * y + at])),
            );
        }
        Pixels {
            width,
            height,
            bytes,
        }
    }

    /// Put another over it, in the middle of a square `size` wide, half a pixel going down.
    fn put(&mut self, other: &Pixels, (x, y): (i32, i32), size: i32) {
        let left = (x + (size - other.width as i32) / 2) as usize;
        let top = (y + (size - other.height as i32) / 2) as usize;
        for (i, row) in other.bytes.chunks_exact(3 * other.width).enumerate() {
            let start = 3 * ((top + i) * self.width + left);
            self.bytes[start..start + row.len()].copy_from_slice(row);
        }
    }

    /// As it's read back from Thumbs.db.
    fn kept(self) -> Option<Pixels> {
        let (width, height) = (self.width, self.height);
        let jpeg = self
            .pixbuf()
            .save_to_bufferv("jpeg", &[("quality", QUALITY)])
            .inspect_err(|e| log!("cannot write a thumbnail: {e}"))
            .ok()?;
        // GTK's reader smooths the colours between pixels as XP does, gdk-pixbuf's doesn't.
        let texture = gdk::Texture::from_bytes(&glib::Bytes::from_owned(jpeg)).ok()?;
        let mut downloader = gdk::TextureDownloader::new(&texture);
        downloader.set_format(gdk::MemoryFormat::R8g8b8);
        let (read, stride) = downloader.download_bytes();
        let rows = read.chunks(stride).take(height);
        Some(Pixels {
            width,
            height,
            bytes: rows.flat_map(|row| &row[..3 * width]).copied().collect(),
        })
    }
}

/// Which of `from` pixels each of `to` covers, and how much of each, in `to`ths.
fn covers(from: usize, to: usize) -> Vec<Vec<(usize, usize)>> {
    let cover = |i: usize| {
        let (start, end) = (i * from, (i + 1) * from);
        let pixels = start / to..end.div_ceil(to);
        pixels
            .map(|at| (at, end.min((at + 1) * to) - start.max(at * to)))
            .collect()
    };
    (0..to).map(cover).collect()
}

fn mean(cover: &[(usize, usize)], from: usize, level: impl Fn(usize) -> u8) -> u8 {
    let sum: usize = cover
        .iter()
        .map(|&(at, part)| usize::from(level(at)) * part)
        .sum();
    ((sum + from / 2) / from) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_xps() {
        assert_eq!(fitted(800, 600, SIZE), (96, 72));
        assert_eq!(fitted(120, 160, SIZE), (72, 96));
        assert_eq!(fitted(48, 48, SIZE), (48, 48));
        assert_eq!(fitted(800, 600, ONE_IN_FOLDER), (82, 62));
    }

    #[test]
    fn pixels_are_averaged() {
        assert_eq!(
            covers(4, 3),
            [[(0, 3), (1, 1)], [(1, 2), (2, 2)], [(2, 1), (3, 3)]]
        );
        let bytes = [0, 40, 80, 120].iter().flat_map(|&l| [l; 3]).collect();
        let row = Pixels {
            width: 4,
            height: 1,
            bytes,
        };
        let bytes = [10, 60, 110].iter().flat_map(|&l| [l; 3]).collect();
        let smaller = Pixels {
            width: 3,
            height: 1,
            bytes,
        };
        assert_eq!(row.averaged(3, 1), smaller);
    }

    #[test]
    fn thumbnails_are_found() {
        // Another resource first, its name and its data of odd lengths.
        let mut resources = b"8BIM\x04\x0d\x02ab\0\0\0\0\x01x\0".to_vec();
        resources.extend(b"8BIM\x04\x0c\0\0\0\0\0\x1e");
        resources.extend([0; 28]);
        resources.extend(b"hi");
        let mut jpeg = b"\xff\xd8\xff\xe0\0\x04ab\xff\xed".to_vec();
        jpeg.extend((resources.len() as u16 + 16).to_be_bytes());
        jpeg.extend(b"Photoshop 3.0\0");
        jpeg.extend(resources);
        assert_eq!(embedded(&jpeg), Some(&b"hi"[..]));
        let mut tiff = b"MM\0\x2a\0\0\0\x08\0\0\0\0\0\x0e\0\x02".to_vec();
        tiff.extend(b"\x02\x01\0\x04\0\0\0\x01\0\0\0\x2e");
        tiff.extend(b"\x02\x02\0\x04\0\0\0\x01\0\0\0\x02\0\0\0\0\0\0hi");
        assert_eq!(exif(&tiff), Some(&b"hi"[..]));
        assert_eq!(embedded(b"\xff\xd8\xff\xda\0\x02"), None);
    }
}
