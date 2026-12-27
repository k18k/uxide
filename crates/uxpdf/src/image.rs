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
    pub kind: Kind,
    /// How the camera was held: 1 is upright, up to 8, as Exif has it.
    pub held: u8,
}

pub(crate) enum Kind {
    Jpeg,
    /// JPEG in the colors of printers.
    JpegForPrint,
    /// With the bits of a value, the kind of colors as PNG counts them, and the palette.
    Png {
        depth: usize,
        colors: usize,
        palette: Vec<u8>,
    },
}

/// More than a printed page can show, and a limit for damaged files.
const MOST_POINTS: usize = 100_000_000;

impl Picture {
    pub fn read(file: &[u8]) -> Result<Picture, Error> {
        let wrong = |what: &str| Error::Image(what.into());
        match file {
            [] => Err(wrong("it has no `data`")),
            [0xFF, 0xD8, ..] => jpeg(file).ok_or_else(|| wrong("the JPEG is damaged")),
            [0x89, b'P', b'N', b'G', ..] => png(file).ok_or_else(|| wrong("the PNG is damaged")),
            [b'R', b'I', b'F', b'F', ..] => Err(wrong("WebP cannot be shown, only JPEG and PNG")),
            _ => Err(wrong("only JPEG and PNG can be shown, and SVG with `Svg`")),
        }
    }

    /// The size as people see it, in points of the picture.
    pub fn size(&self) -> (f64, f64) {
        let (width, height) = (self.width as f64, self.height as f64);
        if self.held > 4 { (height, width) } else { (width, height) }
    }
}

fn number(file: &[u8], at: usize, bytes: usize) -> Option<usize> {
    Some(file.get(at..at.checked_add(bytes)?)?.iter().fold(0, |sum, byte| sum << 8 | usize::from(*byte)))
}

fn jpeg(file: &[u8]) -> Option<Picture> {
    let (mut at, mut held, mut is_adobe) = (2, 1, false);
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
                let (colors, kind) = match (file.get(at + 9)?, is_adobe) {
                    (1, _) => ("/DeviceGray", Kind::Jpeg),
                    (3, _) => ("/DeviceRGB", Kind::Jpeg),
                    // Programs of Adobe write these the other way round.
                    (4, true) => ("/DeviceCMYK /Decode [1 0 1 0 1 0 1 0]", Kind::JpegForPrint),
                    (4, false) => ("/DeviceCMYK", Kind::JpegForPrint),
                    _ => return None,
                };
                let about = format!("/ColorSpace {colors} /BitsPerComponent 8 /Filter /DCTDecode");
                return (width > 0 && height > 0).then(|| Picture {
                    width,
                    height,
                    about,
                    data: file.to_vec(),
                    mask: None,
                    kind,
                    held,
                });
            }
            _ => {
                let length = number(file, at + 2, 2)?;
                let part = file.get(at + 4..at + 2 + length).unwrap_or_default();
                if let (0xE1, Some(exif)) = (marker, part.strip_prefix(b"Exif\0\0")) {
                    held = orientation(exif).unwrap_or(1);
                }
                is_adobe |= marker == 0xEE && part.starts_with(b"Adobe");
                at += 2 + length;
            }
        }
    }
}

/// How the camera was held, from the notes that it adds.
fn orientation(exif: &[u8]) -> Option<u8> {
    let is_little = exif.starts_with(b"II");
    let read = |at: usize, bytes: usize| {
        let part = exif.get(at..at.checked_add(bytes)?)?;
        let add = |sum: usize, byte: &u8| sum << 8 | usize::from(*byte);
        Some(if is_little { part.iter().rev().fold(0, add) } else { part.iter().fold(0, add) })
    };
    let list = read(4, 4)?;
    let entry = (0..read(list, 2)?).map(|index| list + 2 + index * 12).find(|at| read(*at, 2) == Some(0x112))?;
    read(entry + 8, 2).filter(|held| (1..=8).contains(held)).map(|held| held as u8)
}

fn png(file: &[u8]) -> Option<Picture> {
    let (width, height) = (number(file, 16, 4)?, number(file, 20, 4)?);
    let (depth, colors) = (number(file, 24, 1)?, number(file, 25, 1)?);
    let is_interlaced = number(file, 28, 1)? == 1;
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
    if colors == 3 && palette.len() < 3 {
        return None;
    }
    let has_mask = matches!(colors, 4 | 6) || (colors == 3 && clear.is_some());
    if !has_mask && !is_interlaced {
        // PDF reads the data of a PNG as it is.
        let space = match colors {
            0 => "/DeviceGray".to_string(),
            2 => "/DeviceRGB".to_string(),
            _ => {
                let colors: String = palette.iter().map(|byte| format!("{byte:02x}")).collect();
                format!("[/Indexed /DeviceRGB {} <{colors}>]", palette.len() / 3 - 1)
            }
        };
        let about = format!(
            "/ColorSpace {space} /BitsPerComponent {depth} /Filter /FlateDecode /DecodeParms \
             << /Predictor 15 /Colors {channels} /BitsPerComponent {depth} /Columns {width} >>"
        );
        let kind = Kind::Png { depth, colors, palette: palette.to_vec() };
        return Some(Picture { width, height, about, data, mask: None, kind, held: 1 });
    }

    // Each pass of an interlaced picture is a small picture: where it begins, and its steps.
    let passes: &[[usize; 4]] = match is_interlaced {
        true => &[[0, 0, 8, 8], [4, 0, 8, 8], [0, 4, 4, 8], [2, 0, 4, 4], [0, 2, 2, 4], [1, 0, 2, 2], [0, 1, 1, 2]],
        false => &[[0, 0, 1, 1]],
    };
    let sizes: Vec<(usize, usize, usize)> = passes
        .iter()
        .map(|[x, y, right, down]| {
            let (width, height) =
                (width.saturating_sub(*x).div_ceil(*right), height.saturating_sub(*y).div_ceil(*down));
            (width, if width == 0 { 0 } else { height }, (width * channels * depth).div_ceil(8))
        })
        .collect();
    let unpacked = deflate::unpack(&data, sizes.iter().map(|(_, height, row)| (row + 1) * height).sum())?;
    let shown = if matches!(colors, 0 | 4) { 1 } else { 3 };
    let mut seen = vec![0; width * height * shown];
    let mut mask = vec![255; width * height];
    let sample = |line: &[u8], index: usize| match depth {
        // The lower half of 16 bits is more than anybody sees.
        8 | 16 => line[index * depth / 8],
        _ => line[index * depth / 8] >> (8 - depth - index * depth % 8) & ((1 << depth) - 1),
    };
    let mut from = 0;
    for ([x, y, right, down], (count, lines, row)) in passes.iter().zip(sizes) {
        let part = unpacked.get(from..from + (row + 1) * lines)?;
        from += part.len();
        let points = plain(part, row, (channels * depth).div_ceil(8), lines)?;
        for (index, line) in points.chunks(row.max(1)).enumerate() {
            for point in 0..count {
                let to = (y + index * down) * width + x + point * right;
                let first = point * channels;
                if colors == 3 {
                    let index = usize::from(sample(line, first));
                    seen[to * 3..to * 3 + 3].copy_from_slice(palette.get(index * 3..index * 3 + 3)?);
                    mask[to] = clear.and_then(|clear| clear.get(index)).copied().unwrap_or(255);
                    continue;
                }
                for part in 0..shown {
                    let value = sample(line, first + part);
                    // A few bits spread over the whole range.
                    seen[to * shown + part] = if depth < 8 { value * (255 / ((1 << depth) - 1)) } else { value };
                }
                if channels > shown {
                    mask[to] = sample(line, first + shown);
                }
            }
        }
    }
    let space = if shown == 1 { "/DeviceGray" } else { "/DeviceRGB" };
    let about = format!("/ColorSpace {space} /BitsPerComponent 8 /Filter /FlateDecode");
    let mask = has_mask.then(|| deflate::pack(&mask));
    let kind = Kind::Png { depth: 0, colors: if shown == 1 { 0 } else { 2 }, palette: Vec::new() };
    Some(Picture { width, height, about, data: deflate::pack(&seen), mask, kind, held: 1 })
}

/// Takes back what a PNG does to each line to make it smaller.
fn plain(packed: &[u8], row: usize, step: usize, height: usize) -> Option<Vec<u8>> {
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

/// A PNG file of a picture that was one, for a preview.
pub(crate) fn png_file(picture: &Picture) -> Option<Vec<u8>> {
    let Kind::Png { depth, colors, palette } = &picture.kind else { return None };
    let (mut depth, mut colors, mut data) = (*depth, *colors, picture.data.clone());
    if depth == 0 {
        let parts = if colors == 0 { 1 } else { 3 };
        let points = picture.width * picture.height;
        let seen = deflate::unpack(&data, points * parts)?;
        let mask = picture.mask.as_ref().and_then(|mask| deflate::unpack(mask, points));
        let mut lines = Vec::new();
        for (index, point) in seen.chunks(parts).enumerate() {
            if index % picture.width == 0 {
                lines.push(0);
            }
            lines.extend(point);
            lines.extend(mask.as_ref().map(|mask| mask[index]));
        }
        colors += if mask.is_some() { 4 } else { 0 };
        (depth, data) = (8, deflate::pack(&lines));
    }
    let mut head = [(picture.width as u32).to_be_bytes(), (picture.height as u32).to_be_bytes()].concat();
    head.extend([depth as u8, colors as u8, 0, 0, 0]);
    let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
    for (name, part) in [(b"IHDR", &head), (b"PLTE", palette), (b"IDAT", &data), (b"IEND", &Vec::new())] {
        if name == b"PLTE" && part.is_empty() {
            continue;
        }
        file.extend((part.len() as u32).to_be_bytes());
        let from = file.len();
        file.extend(name);
        file.extend(part);
        let check = file[from..].iter().fold(!0_u32, |sum, byte| {
            (0..8).fold(sum ^ u32::from(*byte), |sum, _| sum >> 1 ^ if sum & 1 == 1 { 0xEDB8_8320 } else { 0 })
        });
        file.extend((!check).to_be_bytes());
    }
    Some(file)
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
    fn an_interlaced_picture_comes_out_line_by_line() {
        // 3 by 3 gray points in the seven passes, of which 1, 4, 5, 6 and 7 have any.
        let lines = [0, 1, 0, 3, 0, 7, 9, 0, 2, 0, 8, 0, 4, 5, 6];
        let mut file = made(3, 3, 0, &[], &lines);
        file[28] = 1;
        let picture = Picture::read(&file).unwrap();
        assert_eq!(deflate::unpack(&picture.data, 100).unwrap(), [1, 2, 3, 4, 5, 6, 7, 8, 9]);
        let again = png_file(&picture).unwrap();
        assert_eq!(
            deflate::unpack(&Picture::read(&again).unwrap().data, 100).unwrap(),
            [0, 1, 2, 3, 0, 4, 5, 6, 0, 7, 8, 9]
        );
    }

    #[test]
    fn a_photo_stands_upright_however_the_camera_was_held() {
        let exif = b"\xFF\xD8\xFF\xE1\0\x22Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0";
        let picture = [&exif[..], b"\xFF\xC0\0\x0B\x08\0\x02\0\x04\x01\x01\x11\0\xFF\xD9"].concat();
        let picture = Picture::read(&picture).unwrap();
        assert_eq!((picture.held, picture.size()), (6, (2.0, 4.0)));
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
