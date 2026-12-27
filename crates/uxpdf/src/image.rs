//! Pictures: JPEG as it is, PNG with its transparency.

use crate::{Error, deflate};

/// A picture as the file has it.
pub(crate) struct Picture {
    pub width: usize,
    pub height: usize,
    /// What the dictionary says about colors and compression.
    pub about: String,
    pub data: Vec<u8>,
    /// How much of each point is seen, packed, one byte for each.
    pub mask: Option<Vec<u8>>,
}

/// More than a printed page can show, and a limit for damaged files.
const MOST_POINTS: usize = 100_000_000;

impl Picture {
    pub fn read(file: &[u8]) -> Result<Picture, Error> {
        let wrong = |what: &str| Error::Image(what.into());
        match file {
            [] => Err(wrong("it has no `data`")),
            [0xFF, 0xD8, ..] => jpeg(file).ok_or_else(|| wrong("the JPEG is damaged")),
            [0x89, b'P', b'N', b'G', ..] => png(file)?.ok_or_else(|| wrong("the PNG is damaged")),
            _ => Err(wrong("only JPEG and PNG can be shown")),
        }
    }
}

fn number(file: &[u8], at: usize, bytes: usize) -> Option<usize> {
    Some(file.get(at..at + bytes)?.iter().fold(0, |sum, byte| sum << 8 | usize::from(*byte)))
}

fn jpeg(file: &[u8]) -> Option<Picture> {
    let mut at = 2;
    loop {
        if *file.get(at)? != 0xFF {
            return None;
        }
        let marker = *file.get(at + 1)?;
        match marker {
            0xFF => at += 1,
            // The start of the picture, in one of its variants.
            0xC0..=0xCF if !matches!(marker, 0xC4 | 0xC8 | 0xCC) => {
                let (height, width) = (number(file, at + 5, 2)?, number(file, at + 7, 2)?);
                let colors = match file.get(at + 9)? {
                    1 => "/DeviceGray",
                    3 => "/DeviceRGB",
                    // Programs for print write these the other way round.
                    4 => "/DeviceCMYK /Decode [1 0 1 0 1 0 1 0]",
                    _ => return None,
                };
                let about = format!("/ColorSpace {colors} /BitsPerComponent 8 /Filter /DCTDecode");
                return (width > 0 && height > 0).then(|| Picture {
                    width,
                    height,
                    about,
                    data: file.to_vec(),
                    mask: None,
                });
            }
            _ => at += 2 + number(file, at + 2, 2)?,
        }
    }
}

fn png(file: &[u8]) -> Result<Option<Picture>, Error> {
    if number(file, 28, 1) == Some(1) {
        return Err(Error::Image("the PNG is interlaced: save it without that".into()));
    }
    Ok(read_png(file))
}

fn read_png(file: &[u8]) -> Option<Picture> {
    let (width, height) = (number(file, 16, 4)?, number(file, 20, 4)?);
    let (depth, colors) = (number(file, 24, 1)?, number(file, 25, 1)?);
    if width == 0 || height == 0 || width.checked_mul(height)? > MOST_POINTS || !matches!(depth, 1 | 2 | 4 | 8 | 16) {
        return None;
    }
    let (mut data, mut palette, mut clear) = (Vec::new(), &[][..], None);
    let mut at = 8;
    loop {
        let length = number(file, at, 4)?;
        let part = file.get(at + 8..(at + 8).checked_add(length)?)?;
        match file.get(at + 4..at + 8)? {
            b"PLTE" => palette = part,
            b"tRNS" => clear = Some(part),
            b"IDAT" => data.extend(part),
            b"IEND" => break,
            _ => {}
        }
        at += 12 + length;
    }
    let channels = match colors {
        0 | 3 => 1,
        2 => 3,
        4 => 2,
        6 => 4,
        _ => return None,
    };
    let has_mask = matches!(colors, 4 | 6) || (colors == 3 && clear.is_some());
    if !has_mask {
        // PDF reads the data of a PNG as it is.
        let space = match colors {
            0 => "/DeviceGray".to_string(),
            2 => "/DeviceRGB".to_string(),
            _ if palette.is_empty() => return None,
            _ => {
                let colors: String = palette.iter().map(|byte| format!("{byte:02x}")).collect();
                format!("[/Indexed /DeviceRGB {} <{colors}>]", palette.len() / 3 - 1)
            }
        };
        let about = format!(
            "/ColorSpace {space} /BitsPerComponent {depth} /Filter /FlateDecode /DecodeParms \
             << /Predictor 15 /Colors {channels} /BitsPerComponent {depth} /Columns {width} >>"
        );
        return Some(Picture { width, height, about, data, mask: None });
    }

    let row = (width * channels * depth).div_ceil(8);
    let points = plain(deflate::unpack(&data, (row + 1) * height)?, row, (channels * depth).div_ceil(8), height)?;
    let (mut seen, mut mask) = (Vec::new(), Vec::new());
    let sample = |line: &[u8], index: usize| match depth {
        // The lower half of 16 bits is more than anybody sees.
        8 | 16 => line[index * depth / 8],
        _ => line[index * depth / 8] >> (8 - depth - index * depth % 8) & ((1 << depth) - 1),
    };
    for line in points.chunks(row) {
        for point in 0..width {
            let first = point * channels;
            if colors == 3 {
                let index = usize::from(sample(line, first));
                seen.extend(palette.get(index * 3..index * 3 + 3)?);
                mask.push(clear.and_then(|clear| clear.get(index)).copied().unwrap_or(255));
            } else {
                seen.extend((first..first + channels - 1).map(|index| sample(line, index)));
                mask.push(sample(line, first + channels - 1));
            }
        }
    }
    let space = if colors == 4 { "/DeviceGray" } else { "/DeviceRGB" };
    let about = format!("/ColorSpace {space} /BitsPerComponent 8 /Filter /FlateDecode");
    Some(Picture { width, height, about, data: deflate::pack(&seen), mask: Some(deflate::pack(&mask)) })
}

/// Takes back what a PNG does to each line to make it smaller.
fn plain(packed: Vec<u8>, row: usize, step: usize, height: usize) -> Option<Vec<u8>> {
    let mut out = vec![0_u8; row * height];
    for (line, data) in packed.chunks(row + 1).enumerate() {
        let (filter, data) = data.split_first()?;
        if data.len() < row {
            return None;
        }
        for (index, byte) in data[..row].iter().enumerate() {
            let at = line * row + index;
            let left = if index >= step { out[at - step] } else { 0 };
            let above = if line > 0 { out[at - row] } else { 0 };
            let corner = if line > 0 && index >= step { out[at - row - step] } else { 0 };
            let guess = match filter {
                0 => 0,
                1 => left,
                2 => above,
                3 => ((u16::from(left) + u16::from(above)) / 2) as u8,
                4 => {
                    let base = i16::from(left) + i16::from(above) - i16::from(corner);
                    let far = |value: u8| (base - i16::from(value)).abs();
                    if far(left) <= far(above) && far(left) <= far(corner) {
                        left
                    } else if far(above) <= far(corner) {
                        above
                    } else {
                        corner
                    }
                }
                _ => return None,
            };
            out[at] = byte.wrapping_add(guess);
        }
    }
    (packed.len() == (row + 1) * height).then_some(out)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A PNG with this kind of colors and these lines, each with its filter first.
    pub fn made(width: u32, height: u32, colors: u8, more: &[(&[u8; 4], &[u8])], lines: &[u8]) -> Vec<u8> {
        let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut head = [width.to_be_bytes(), height.to_be_bytes()].concat();
        head.extend([8, colors, 0, 0, 0]);
        let data = deflate::pack(lines);
        for (name, part) in [(b"IHDR", &head[..])].iter().chain(more).chain(&[(b"IDAT", &data[..]), (b"IEND", &[][..])])
        {
            file.extend((part.len() as u32).to_be_bytes());
            file.extend(*name);
            file.extend(*part);
            file.extend([0; 4]);
        }
        file
    }

    #[test]
    fn transparency_becomes_a_mask() {
        // The second line is the difference to the first one.
        let file = made(2, 2, 6, &[], &[0, 9, 8, 7, 255, 1, 2, 3, 0, 2, 1, 1, 1, 0, 1, 1, 1, 128]);
        let picture = Picture::read(&file).unwrap();
        assert_eq!(deflate::unpack(&picture.data, 100).unwrap(), [9, 8, 7, 1, 2, 3, 10, 9, 8, 2, 3, 4]);
        assert_eq!(deflate::unpack(&picture.mask.unwrap(), 100).unwrap(), [255, 0, 255, 128]);
    }

    #[test]
    fn a_picture_without_transparency_is_taken_as_it_is() {
        let picture = Picture::read(&made(1, 1, 2, &[], &[0, 1, 2, 3])).unwrap();
        assert!(picture.about.contains("/Predictor 15 /Colors 3") && picture.mask.is_none());
        let picture = Picture::read(&made(1, 1, 3, &[(b"PLTE", &[255, 0, 0])], &[0, 0])).unwrap();
        assert!(picture.about.contains("[/Indexed /DeviceRGB 0 <ff0000>]"));
    }

    #[test]
    fn other_files_are_refused_with_the_reason() {
        let said = |file: &[u8]| Picture::read(file).err().unwrap().to_string();
        assert!(said(b"GIF89a").contains("only JPEG and PNG"));
        assert!(said(&made(1, 1, 2, &[], &[0, 1, 2, 3])[..40]).contains("damaged"));
        assert!(said(&made(1, 1, 6, &[], &[0, 1])).contains("damaged"));
        assert!(said(b"\xFF\xD8\xFF").contains("damaged"));
        assert!(said(b"").contains("no `data`"));
    }
}
