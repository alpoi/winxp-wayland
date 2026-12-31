//! The icons in a file, as XP's ExtractIcon counts them: the icon groups of a Windows program or
//! library, in the order of its resources, or an icon file's one; or a picture, as a single icon.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use gtk::gdk_pixbuf::{Colorspace, InterpType, Pixbuf, PixbufLoader};
use gtk::glib;
use gtk::prelude::*;

/// RT_ICON and RT_GROUP_ICON.
const ICON: u32 = 3;
const GROUP_ICON: u32 = 14;

/// One of an icon's images, a square: a DIB as resources keep it, or a PNG.
struct Image {
    size: i32,
    depth: u16,
    data: Vec<u8>,
}

pub struct Icon(Kind);

enum Kind {
    Images(Vec<Image>),
    Picture(PathBuf),
}

/// The file's icons: none if it has none, or can't be read.
pub fn read(path: &Path) -> Vec<Icon> {
    let mut magic = [0; 4];
    let known = File::open(path).and_then(|mut file| file.read_exact(&mut magic));
    let groups = match (&known, magic) {
        (Ok(()), [b'M', b'Z', ..]) => (std::fs::read(path).ok()).and_then(|data| programs(&data)),
        (Ok(()), [0, 0, 1, 0]) => std::fs::read(path)
            .ok()
            .and_then(|data| Some(vec![icon_file(&data)?])),
        (Ok(()), _) if Pixbuf::file_info(path).is_some() => {
            return vec![Icon(Kind::Picture(path.to_owned()))];
        }
        _ => None,
    };
    (groups.unwrap_or_default().into_iter())
        .map(|images| Icon(Kind::Images(images)))
        .collect()
}

impl Icon {
    /// It at `size`: the deepest image of that size, or else the next larger, or the largest,
    /// scaled.
    pub fn at(&self, size: i32) -> Option<Pixbuf> {
        let images = match &self.0 {
            Kind::Images(images) => images,
            Kind::Picture(path) => return Pixbuf::from_file_at_size(path, size, size).ok(),
        };
        let image = images.iter().min_by_key(|image| {
            let far = if image.size < size {
                i32::MAX - image.size
            } else {
                image.size - size
            };
            (far, u16::MAX - image.depth)
        })?;
        let pixbuf = image.decode()?;
        if (pixbuf.width(), pixbuf.height()) == (size, size) {
            return Some(pixbuf);
        }
        pixbuf.scale_simple(size, size, InterpType::Bilinear)
    }
}

impl Image {
    fn decode(&self) -> Option<Pixbuf> {
        if self.data.starts_with(b"\x89PNG") {
            let loader = PixbufLoader::new();
            loader.write(&self.data).ok()?;
            loader.close().ok()?;
            return loader.pixbuf()?.add_alpha(false, 0, 0, 0).ok();
        }
        let (width, height, pixels) = decode_dib(&self.data)?;
        Some(Pixbuf::from_bytes(
            &glib::Bytes::from_owned(pixels),
            Colorspace::Rgb,
            true,
            8,
            width,
            height,
            width * 4,
        ))
    }
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    let bytes = data.get(at..at.checked_add(2)?)?;
    Some(u16::from_le_bytes(bytes.try_into().ok()?))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    let bytes = data.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}

fn slice(data: &[u8], at: u32, len: u32) -> Option<&[u8]> {
    data.get(at as usize..(at as usize).checked_add(len as usize)?)
}

/// A directory of images says 0 for 256.
fn side(byte: u8) -> i32 {
    if byte == 0 { 256 } else { byte.into() }
}

/// An uncompressed DIB of twice the height, the image over a mask that is set where it's
/// transparent, which one with an alpha channel doesn't need: its width, height and RGBA.
fn decode_dib(data: &[u8]) -> Option<(i32, i32, Vec<u8>)> {
    let header = u32_at(data, 0)? as usize;
    let (width, height) = (u32_at(data, 4)? as usize, u32_at(data, 8)? as usize / 2);
    let depth = usize::from(u16_at(data, 14)?);
    if u32_at(data, 16)? != 0 || !(1..=256).contains(&width) || !(1..=256).contains(&height) {
        return None;
    }
    let colors = match (depth, u32_at(data, 32)? as usize) {
        (1 | 4 | 8, 0) => 1 << depth,
        (1 | 4 | 8, used) => used.min(1 << depth),
        (24 | 32, _) => 0,
        _ => return None,
    };
    let palette = data.get(header..)?.get(..colors * 4)?;
    let bits = data.get(header + colors * 4..)?;
    let stride = (width * depth).div_ceil(32) * 4;
    let mask_stride = width.div_ceil(32) * 4;
    let (image, mask) = bits.split_at_checked(stride * height)?;

    let mut out = Vec::with_capacity(width * height * 4);
    for y in (0..height).rev() {
        let row = &image[y * stride..][..stride];
        for x in 0..width {
            let bgra = match depth {
                32 => row[x * 4..][..4].try_into().ok()?,
                24 => [row[x * 3], row[x * 3 + 1], row[x * 3 + 2], 0],
                _ => {
                    let shift = 8 - depth - x * depth % 8;
                    let index = usize::from(row[x * depth / 8] >> shift) & ((1 << depth) - 1);
                    // Black, past a short palette's end.
                    let color = palette.get(index * 4..index * 4 + 3);
                    color.map_or([0; 4], |c| [c[0], c[1], c[2], 0])
                }
            };
            let [b, g, r, a] = bgra;
            out.extend([r, g, b, a]);
        }
    }
    if out.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 0) {
        for (i, pixel) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (x, y) = (i % width, height - 1 - i / width);
            let masked = mask.get(y * mask_stride + x / 8)? >> (7 - x % 8) & 1 == 1;
            if masked {
                pixel.fill(0);
            } else {
                pixel[3] = 255;
            }
        }
    }
    Some((width as i32, height as i32, out))
}

/// An .ico file's images.
fn icon_file(data: &[u8]) -> Option<Vec<Image>> {
    let count = usize::from(u16_at(data, 4)?);
    let images: Vec<Image> = (0..count)
        .filter_map(|i| {
            let entry = data.get(6 + i * 16..)?.get(..16)?;
            Some(Image {
                size: side(entry[0]),
                depth: u16_at(entry, 6)?,
                data: slice(data, u32_at(entry, 12)?, u32_at(entry, 8)?)?.to_vec(),
            })
        })
        .collect();
    (!images.is_empty()).then_some(images)
}

/// A program's resources.
struct Resources<'a> {
    file: &'a [u8],
    /// Its sections: where each is in memory, its size, and where it is in the file.
    sections: Vec<(u32, u32, u32)>,
    /// Where the resources' directory is in the file.
    root: usize,
}

/// A program's icon groups, each its images.
fn programs(file: &[u8]) -> Option<Vec<Vec<Image>>> {
    let resources = Resources::new(file)?;
    let root = resources.root;
    let kind = |id| {
        let entries = resources.entries(root)?;
        let (_, at) = entries.into_iter().find(|(name, _)| *name == id)?;
        resources.entries(resources.subdirectory(at)?)
    };
    let images = kind(ICON)?;
    let groups = kind(GROUP_ICON)?;
    let groups = groups.into_iter().map(|(_, at)| {
        let group = resources.data(at).unwrap_or_default();
        let count = u16_at(group, 4).unwrap_or(0);
        (0..usize::from(count))
            .filter_map(|i| {
                let entry = group.get(6 + i * 14..)?.get(..14)?;
                let id = u32::from(u16_at(entry, 12)?);
                let (_, at) = images.iter().find(|(name, _)| *name == id)?;
                Some(Image {
                    size: side(entry[0]),
                    depth: u16_at(entry, 6)?,
                    data: resources.data(*at)?.to_vec(),
                })
            })
            .collect()
    });
    Some(groups.collect())
}

impl<'a> Resources<'a> {
    fn new(file: &'a [u8]) -> Option<Self> {
        let pe = u32_at(file, 0x3c)? as usize;
        if file.get(pe..)?.get(..4)? != b"PE\0\0" {
            return None;
        }
        let count = usize::from(u16_at(file, pe + 6)?);
        let optional = pe + 24;
        // PE32+ has longer fields before its directories; resources are the third.
        let directories = match u16_at(file, optional)? {
            0x20b => optional + 112,
            _ => optional + 96,
        };
        let table = optional + usize::from(u16_at(file, pe + 20)?);
        let sections = (0..count)
            .map_while(|i| {
                let section = table + i * 40;
                Some((
                    u32_at(file, section + 12)?,
                    u32_at(file, section + 16)?,
                    u32_at(file, section + 20)?,
                ))
            })
            .collect();
        let mut resources = Self {
            file,
            sections,
            root: 0,
        };
        resources.root = resources.offset(u32_at(file, directories + 2 * 8)?)? as usize;
        Some(resources)
    }

    /// Where an address in memory is in the file.
    fn offset(&self, address: u32) -> Option<u32> {
        (self.sections.iter()).find_map(|&(start, size, at)| {
            let into = address.checked_sub(start).filter(|into| *into < size)?;
            at.checked_add(into)
        })
    }

    /// A directory's entries, in its order: their IDs, or for names their high bit set, and
    /// where they lead.
    fn entries(&self, at: usize) -> Option<Vec<(u32, u32)>> {
        let named = u16_at(self.file, at + 12)?;
        let count = usize::from(named) + usize::from(u16_at(self.file, at + 14)?);
        (0..count)
            .map(|i| {
                let entry = at + 16 + i * 8;
                Some((u32_at(self.file, entry)?, u32_at(self.file, entry + 4)?))
            })
            .collect()
    }

    fn subdirectory(&self, to: u32) -> Option<usize> {
        const DIRECTORY: u32 = 1 << 31;
        (to & DIRECTORY != 0).then_some(self.root + (to & !DIRECTORY) as usize)
    }

    /// A resource, in the first of its languages.
    fn data(&self, to: u32) -> Option<&'a [u8]> {
        let (_, language) = *self.entries(self.subdirectory(to)?)?.first()?;
        let entry = self.root + language as usize;
        let at = self.offset(u32_at(self.file, entry)?)?;
        slice(self.file, at, u32_at(self.file, entry + 4)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 2x2 image of `depth`, its bottom left pixel transparent by the mask.
    fn dib(depth: u16, palette: &[u8], rows: &[u8]) -> Vec<u8> {
        let mut dib = Vec::new();
        for field in [40u32, 2, 4] {
            dib.extend(field.to_le_bytes());
        }
        dib.extend(1u16.to_le_bytes());
        dib.extend(depth.to_le_bytes());
        dib.extend([0; 24]);
        dib.extend(palette);
        dib.extend(rows);
        dib.extend([0b1000_0000, 0, 0, 0, 0, 0, 0, 0]);
        dib
    }

    #[test]
    fn dibs_are_upside_down_with_a_mask() {
        let palette = [0, 0, 0, 0, 3, 2, 1, 0];
        let dib = dib(1, &palette, &[0b1000_0000, 0, 0, 0, 0b0100_0000, 0, 0, 0]);
        let (width, height, pixels) = decode_dib(&dib).unwrap();
        assert_eq!((width, height), (2, 2));
        let expected = [[0, 0, 0, 255], [1, 2, 3, 255], [0; 4], [0, 0, 0, 255]];
        assert_eq!(pixels, expected.concat());
    }

    #[test]
    fn alpha_comes_before_the_mask() {
        let rows = [[1, 2, 3, 4], [0; 4], [0; 4], [5, 6, 7, 255]].concat();
        let (_, _, pixels) = decode_dib(&dib(32, &[], &rows)).unwrap();
        let expected = [[0; 4], [7, 6, 5, 255], [3, 2, 1, 4], [0; 4]];
        assert_eq!(pixels, expected.concat());
    }

    #[test]
    fn broken_files_have_no_icons() {
        assert!(programs(b"MZ").is_none());
        assert!(icon_file(&[0, 0, 1, 0, 9, 0]).is_none());
        assert!(decode_dib(&[40, 0, 0, 0]).is_none());
        let mut program = vec![0; 0x40];
        program[0x3c] = 0xff;
        assert!(programs(&program).is_none());
    }
}
