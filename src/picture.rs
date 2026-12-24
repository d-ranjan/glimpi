//! A picture in memory: loading, saving and shrinking it.

use std::fs::File;
use std::io::{BufReader, BufWriter};
use std::path::Path;

/// Three bytes for each pixel: red, green, blue.
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<u8>,
}

/// The most room there is for a picture, in pixels: width and height.
pub type Room = (usize, usize);

impl Picture {
    /// Reads a PNG file. `None` if it isn't one that `grim` makes.
    pub fn load(path: &Path) -> Option<Self> {
        let mut decoder = png::Decoder::new(BufReader::new(File::open(path).ok()?));
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = decoder.read_info().ok()?;
        let mut bytes = vec![0; reader.output_buffer_size()?];
        let info = reader.next_frame(&mut bytes).ok()?;
        bytes.truncate(info.buffer_size());
        let rgb = match info.color_type {
            png::ColorType::Rgb => bytes,
            png::ColorType::Rgba => (bytes.as_chunks::<4>().0.iter())
                .flat_map(|&[red, green, blue, _]| [red, green, blue])
                .collect(),
            _ => return None,
        };
        Some(Self {
            width: info.width.try_into().ok()?,
            height: info.height.try_into().ok()?,
            rgb,
        })
    }

    pub fn save(&self, path: &Path) -> Result<(), png::EncodingError> {
        let size = |pixels: usize| u32::try_from(pixels).unwrap_or(u32::MAX);
        let file = BufWriter::new(File::create(path)?);
        let mut encoder = png::Encoder::new(file, size(self.width), size(self.height));
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(&self.rgb)?;
        writer.finish()
    }

    /// Shrinks the picture until it fits, and never makes it bigger. Every
    /// pixel counts, so small text stays readable.
    pub fn fit(self, (most_wide, most_high): Room) -> Self {
        if self.width <= most_wide && self.height <= most_high {
            return self;
        }
        // Compares width/height with the room's, without rounding.
        let wide = self.width * most_high > self.height * most_wide;
        let (width, height) = if wide {
            (most_wide, self.height * most_wide / self.width)
        } else {
            (self.width * most_high / self.height, most_high)
        };
        let (width, height) = (width.max(1), height.max(1));

        let columns: Vec<_> = (0..width).map(|x| share(x, width, self.width)).collect();
        let mut rgb = Vec::with_capacity(width * height * 3);
        for y in 0..height {
            let rows = share(y, height, self.height);
            for columns in &columns {
                rgb.extend(self.average(columns, &rows));
            }
        }
        Self { width, height, rgb }
    }

    fn average(&self, columns: &[Part], rows: &[Part]) -> [u8; 3] {
        let (mut sums, mut total) = ([0; 3], 0);
        for row in rows {
            for column in columns {
                let weight = row.weight * column.weight;
                let start = (row.place * self.width + column.place) * 3;
                for (sum, &color) in sums.iter_mut().zip(&self.rgb[start..start + 3]) {
                    *sum += u64::from(color) * weight;
                }
                total += weight;
            }
        }
        sums.map(|sum| u8::try_from((sum + total / 2) / total).unwrap_or(u8::MAX))
    }
}

/// An old pixel, and how much of it lies under a new one.
struct Part {
    place: usize,
    weight: u64,
}

/// The old pixels under new pixel number `place`, when `old` become `new`.
fn share(place: usize, new: usize, old: usize) -> Vec<Part> {
    // Counted in steps of 1/new of an old pixel, to stay with whole numbers.
    let (start, end) = (place * old, (place + 1) * old);
    (start / new..end.div_ceil(new))
        .map(|place| Part {
            place,
            weight: (end.min((place + 1) * new) - start.max(place * new)) as u64,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: Room = (416, 252);

    fn plain(width: usize, height: usize) -> Picture {
        Picture {
            width,
            height,
            rgb: vec![200; width * height * 3],
        }
    }

    #[test]
    fn a_small_picture_stays_as_it_is() {
        let picture = Picture {
            width: 2,
            height: 1,
            rgb: vec![1, 2, 3, 4, 5, 6],
        };
        let small = picture.fit(ROOM);
        assert_eq!((small.width, small.height), (2, 1));
        assert_eq!(small.rgb, [1, 2, 3, 4, 5, 6]);
    }

    #[test]
    fn a_big_picture_shrinks_to_fill_the_room() {
        for (width, height) in [(1920, 1080), (801, 479), (417, 252), (200, 3000), (3000, 5)] {
            let small = plain(width, height).fit(ROOM);
            assert!(small.width == ROOM.0 || small.height == ROOM.1);
            assert!(small.width <= ROOM.0 && small.height <= ROOM.1);
            assert_eq!(small.rgb.len(), small.width * small.height * 3);
            assert!(small.rgb.iter().all(|&color| color == 200));
        }
    }

    #[test]
    fn shrinking_mixes_neighbours_by_how_much_of_them_is_covered() {
        let picture = Picture {
            width: 3,
            height: 1,
            rgb: vec![0, 0, 0, 90, 90, 90, 240, 240, 240],
        };
        let small = picture.fit((2, 1));
        assert_eq!(small.rgb, [30, 30, 30, 190, 190, 190]);
    }

    #[test]
    fn a_saved_picture_loads_again() {
        let path = std::env::temp_dir().join(format!("glimpi-{}.png", std::process::id()));
        plain(7, 5).save(&path).expect("can save");
        let picture = Picture::load(&path).expect("can load");
        assert_eq!((picture.width, picture.height), (7, 5));
        assert_eq!(picture.rgb, plain(7, 5).rgb);
        std::fs::remove_file(&path).expect("can clean up");
    }
}
