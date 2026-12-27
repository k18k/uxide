//! TrueType fonts: how wide a text is, and a smaller file with only the letters
//! that a document uses.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock};

use crate::Error;

/// A font family. [`Font::default`] is Roboto, which has Latin, Greek and
/// Cyrillic letters.
///
/// ```no_run
/// # fn main() -> Result<(), uxpdf::Error> {
/// let inter = uxpdf::Font::new(std::fs::read("Inter-Regular.ttf")?)?.bold(std::fs::read("Inter-Bold.ttf")?)?;
/// # Ok(()) }
/// ```
#[derive(Clone)]
pub struct Font {
    faces: [Option<Arc<Face>>; 4],
}

impl Font {
    /// The regular style, from the contents of a `.ttf` file.
    pub fn new(file: impl Into<Cow<'static, [u8]>>) -> Result<Font, Error> {
        Ok(Font { faces: [Some(Arc::new(Face::new(file.into())?)), None, None, None] })
    }

    /// Adds the bold style.
    pub fn bold(self, file: impl Into<Cow<'static, [u8]>>) -> Result<Font, Error> {
        self.with(1, file.into())
    }

    /// Adds the italic style.
    pub fn italic(self, file: impl Into<Cow<'static, [u8]>>) -> Result<Font, Error> {
        self.with(2, file.into())
    }

    /// Adds the style that is bold and italic.
    pub fn bold_italic(self, file: impl Into<Cow<'static, [u8]>>) -> Result<Font, Error> {
        self.with(3, file.into())
    }

    fn with(mut self, style: usize, file: Cow<'static, [u8]>) -> Result<Font, Error> {
        self.faces[style] = Some(Arc::new(Face::new(file)?));
        Ok(self)
    }

    /// The style, or the closest one that the family has.
    pub(crate) fn face(&self, bold: bool, italic: bool) -> Arc<Face> {
        let wanted = usize::from(bold) + 2 * usize::from(italic);
        let order = [wanted, wanted & 1, wanted & 2, 0];
        order.into_iter().find_map(|style| self.faces[style].clone()).expect("every family has a regular style")
    }
}

impl Default for Font {
    fn default() -> Self {
        static ROBOTO: LazyLock<Font> = LazyLock::new(|| {
            Font::new(&include_bytes!("../fonts/Roboto-Regular.ttf")[..])
                .and_then(|font| font.bold(&include_bytes!("../fonts/Roboto-Bold.ttf")[..]))
                .and_then(|font| font.italic(&include_bytes!("../fonts/Roboto-Italic.ttf")[..]))
                .and_then(|font| font.bold_italic(&include_bytes!("../fonts/Roboto-BoldItalic.ttf")[..]))
                .expect("the fonts of uxpdf can be read")
        });
        ROBOTO.clone()
    }
}

pub(crate) struct Face {
    file: Cow<'static, [u8]>,
    tables: BTreeMap<[u8; 4], (usize, usize)>,
    units: f64,
    /// Above and below the line, as shares of the size.
    pub ascent: f64,
    pub descent: f64,
    letters: BTreeMap<u32, u16>,
    glyphs: u16,
    metrics: u16,
    has_long_places: bool,
}

fn u16_at(file: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(file.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(file: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_be_bytes(file.get(at..at + 4)?.try_into().ok()?) as usize)
}

impl Face {
    fn new(file: Cow<'static, [u8]>) -> Result<Face, Error> {
        if file.starts_with(b"OTTO") {
            return Err(Error::Font("it has PostScript outlines (.otf); take the .ttf of the same font".into()));
        }
        if file.starts_with(b"wOF") {
            return Err(Error::Font("it is a web font (.woff); take the .ttf of the same font".into()));
        }
        Face::read(file).ok_or_else(|| Error::Font("it is not a TrueType font, or it is damaged".into()))
    }

    fn read(file: Cow<'static, [u8]>) -> Option<Face> {
        let mut tables = BTreeMap::new();
        for index in 0..usize::from(u16_at(&file, 4)?) {
            let entry = 12 + index * 16;
            let name: [u8; 4] = file.get(entry..entry + 4)?.try_into().ok()?;
            let (from, length) = (u32_at(&file, entry + 8)?, u32_at(&file, entry + 12)?);
            file.get(from..from.checked_add(length)?)?;
            tables.insert(name, (from, length));
        }
        let at = |name: &[u8; 4]| tables.get(name).map(|(from, _)| *from);
        at(b"glyf")?;
        at(b"loca")?;
        let (head, hhea) = (at(b"head")?, at(b"hhea")?);
        let units = f64::from(u16_at(&file, head + 18)?);
        let share = |at: usize| Some(f64::from(u16_at(&file, at)? as i16) / units);
        let letters = letters(&file, at(b"cmap")?)?;
        let face = Face {
            units,
            ascent: share(hhea + 4)?,
            descent: -share(hhea + 6)?,
            letters,
            glyphs: u16_at(&file, at(b"maxp")? + 4)?,
            metrics: u16_at(&file, hhea + 34)?,
            has_long_places: u16_at(&file, head + 50)? == 1,
            tables,
            file,
        };
        (units > 0.0 && face.metrics > 0).then_some(face)
    }

    fn table(&self, name: &[u8; 4]) -> &[u8] {
        self.tables.get(name).map_or(&[], |(from, length)| &self.file[*from..from + length])
    }

    /// The picture of a letter. 0 is the empty box for one that is missing.
    pub fn glyph(&self, letter: char) -> u16 {
        self.letters.get(&u32::from(letter)).copied().unwrap_or(0)
    }

    /// How far a glyph moves the next one, as a share of the size.
    pub fn advance(&self, glyph: u16) -> f64 {
        let place = usize::from(glyph.min(self.metrics - 1)) * 4;
        u16_at(self.table(b"hmtx"), place).map_or(0.0, |width| f64::from(width) / self.units)
    }

    pub fn width(&self, text: &str, size: f64) -> f64 {
        text.chars().map(|letter| self.advance(self.glyph(letter))).sum::<f64>() * size
    }

    fn outline(&self, glyph: u16) -> &[u8] {
        let (places, index) = (self.table(b"loca"), usize::from(glyph));
        let place = |index: usize| {
            if self.has_long_places {
                u32_at(places, index * 4)
            } else {
                Some(usize::from(u16_at(places, index * 2)?) * 2)
            }
        };
        let range = place(index).zip(place(index + 1));
        range.and_then(|(from, to)| self.table(b"glyf").get(from..to)).unwrap_or(&[])
    }

    /// Where the numbers of the parts stand, in a glyph made of others: `ż` is
    /// often a `z` and a dot.
    fn parts(outline: &[u8]) -> Vec<usize> {
        let mut found = Vec::new();
        if u16_at(outline, 0).is_none_or(|contours| (contours as i16) >= 0) {
            return found;
        }
        let mut at = 10;
        while let Some(flags) = u16_at(outline, at) {
            found.push(at + 2);
            let places = if flags & 1 != 0 { 4 } else { 2 };
            let scale = if flags & 8 != 0 {
                2
            } else if flags & 0x40 != 0 {
                4
            } else if flags & 0x80 != 0 {
                8
            } else {
                0
            };
            at += 4 + places + scale;
            if flags & 0x20 == 0 {
                break;
            }
        }
        found
    }

    /// A font file with these glyphs only, numbered in this order. The first
    /// should be 0, the empty box.
    pub fn subset(&self, glyphs: &[u16]) -> Vec<u8> {
        let mut all = glyphs.to_vec();
        let mut next = 0;
        while next < all.len() {
            let outline = self.outline(all[next]);
            for part in Self::parts(outline).into_iter().filter_map(|at| u16_at(outline, at)) {
                if !all.contains(&part) && part < self.glyphs {
                    all.push(part);
                }
            }
            next += 1;
        }
        let (mut glyf, mut loca, mut hmtx) = (Vec::new(), vec![0; 4], Vec::new());
        for glyph in &all {
            let mut outline = self.outline(*glyph).to_vec();
            for at in Self::parts(&outline) {
                let part = u16_at(&outline, at).and_then(|part| all.iter().position(|one| *one == part)).unwrap_or(0);
                outline[at..at + 2].copy_from_slice(&(part as u16).to_be_bytes());
            }
            glyf.extend(outline);
            glyf.resize(glyf.len().next_multiple_of(4), 0);
            loca.extend((glyf.len() as u32).to_be_bytes());
            hmtx.extend(((self.advance(*glyph) * self.units).round() as u16).to_be_bytes());
            hmtx.extend(self.bearing(*glyph).to_be_bytes());
        }
        let count = (all.len() as u16).to_be_bytes();
        let (mut head, mut hhea, mut maxp) =
            (self.table(b"head").to_vec(), self.table(b"hhea").to_vec(), self.table(b"maxp").to_vec());
        head[8..12].fill(0);
        head[50..52].copy_from_slice(&[0, 1]);
        hhea[34..36].copy_from_slice(&count);
        maxp[4..6].copy_from_slice(&count);
        let mut tables = vec![
            (*b"glyf", glyf),
            (*b"head", head),
            (*b"hhea", hhea),
            (*b"hmtx", hmtx),
            (*b"loca", loca),
            (*b"maxp", maxp),
        ];
        // What instructions for small screens need, if the font has any.
        for name in [b"cvt ", b"fpgm", b"prep"] {
            if self.tables.contains_key(name) {
                tables.push((*name, self.table(name).to_vec()));
            }
        }
        tables.sort_by_key(|(name, _)| *name);
        assemble(&tables)
    }

    fn bearing(&self, glyph: u16) -> i16 {
        let (glyph, metrics) = (usize::from(glyph), usize::from(self.metrics));
        let at = if glyph < metrics { glyph * 4 + 2 } else { metrics * 4 + (glyph - metrics) * 2 };
        u16_at(self.table(b"hmtx"), at).unwrap_or(0) as i16
    }

    /// The box around all glyphs, in thousandths of the size.
    pub fn bounds(&self) -> [i32; 4] {
        let head = self.table(b"head");
        [36, 38, 40, 42].map(|at| (f64::from(u16_at(head, at).unwrap_or(0) as i16) * 1000.0 / self.units) as i32)
    }
}

/// Which letter has which glyph.
fn letters(file: &[u8], cmap: usize) -> Option<BTreeMap<u32, u16>> {
    let mut found = BTreeMap::new();
    let mut best = None;
    for index in 0..usize::from(u16_at(file, cmap + 2)?) {
        let entry = cmap + 4 + index * 8;
        let kind = (u16_at(file, entry)?, u16_at(file, entry + 2)?);
        let table = cmap + u32_at(file, entry + 4)?;
        let rank = match (kind, u16_at(file, table)?) {
            ((3, 10) | (0, _), 12) => 2,
            ((3, 1) | (0, _), 4) => 1,
            _ => continue,
        };
        if best.is_none_or(|(old, _)| rank > old) {
            best = Some((rank, table));
        }
    }
    let (rank, table) = best?;
    if rank == 2 {
        for group in 0..u32_at(file, table + 12)?.min(100_000) {
            let at = table + 16 + group * 12;
            let (first, last, glyph) = (u32_at(file, at)?, u32_at(file, at + 4)?, u32_at(file, at + 8)?);
            for step in 0..=last.checked_sub(first)?.min(0xFFFF) {
                found.insert((first + step) as u32, (glyph + step) as u16);
            }
        }
        return Some(found);
    }
    let double = usize::from(u16_at(file, table + 6)?);
    let (ends, starts) = (table + 14, table + 16 + double);
    for segment in (0..double).step_by(2) {
        let (first, last) = (u16_at(file, starts + segment)?, u16_at(file, ends + segment)?);
        let delta = u16_at(file, starts + double + segment)?;
        let range_at = starts + 2 * double + segment;
        let range = usize::from(u16_at(file, range_at)?);
        for letter in first..=last {
            let glyph = if range == 0 {
                letter.wrapping_add(delta)
            } else {
                match u16_at(file, range_at + range + usize::from(letter - first) * 2) {
                    None | Some(0) => 0,
                    Some(glyph) => glyph.wrapping_add(delta),
                }
            };
            if glyph != 0 && letter != 0xFFFF {
                found.insert(letter.into(), glyph);
            }
        }
    }
    Some(found)
}

fn sum(data: &[u8]) -> u32 {
    data.chunks(4).fold(0, |sum, chunk| {
        let mut word = [0; 4];
        word[..chunk.len()].copy_from_slice(chunk);
        sum.wrapping_add(u32::from_be_bytes(word))
    })
}

fn assemble(tables: &[([u8; 4], Vec<u8>)]) -> Vec<u8> {
    let count = tables.len() as u16;
    let power = count.ilog2() as u16;
    let mut file = vec![0, 1, 0, 0];
    for number in [count, 16 << power, power, count * 16 - (16 << power)] {
        file.extend(number.to_be_bytes());
    }
    let mut from = 12 + tables.len() * 16;
    for (name, data) in tables {
        file.extend(name);
        for number in [sum(data), from as u32, data.len() as u32] {
            file.extend(number.to_be_bytes());
        }
        from += data.len().next_multiple_of(4);
    }
    let mut head = 0;
    for (name, data) in tables {
        if name == b"head" {
            head = file.len();
        }
        file.extend(data);
        file.resize(file.len().next_multiple_of(4), 0);
    }
    let adjust = 0xB1B0_AFBA_u32.wrapping_sub(sum(&file));
    file[head + 8..head + 12].copy_from_slice(&adjust.to_be_bytes());
    file
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_font_has_the_letters_of_many_languages() {
        let face = Font::default().face(false, false);
        for letter in "zażółć gęślą jaźń ĄĆĘŁŃÓŚŹŻ ěščřžýáíé őű ßäöü çñ€ Привіт Ελλάδα".chars()
        {
            assert_ne!(face.glyph(letter), 0, "{letter}");
        }
        assert_eq!(face.glyph('漢'), 0);
        assert!((face.width("0000", 10.0) - face.width("1111", 10.0)).abs() < 0.001, "digits stand below each other");
    }

    #[test]
    fn a_subset_is_a_small_font_with_the_same_letters() {
        let face = Font::default().face(true, false);
        let glyphs: Vec<u16> =
            std::iter::once(0).chain("Zażółć 123".chars().map(|letter| face.glyph(letter))).collect();
        let file = face.subset(&glyphs);
        assert!(file.len() < 6_000, "{}", file.len());
        assert_eq!(sum(&file), 0xB1B0_AFBA);
        assert_eq!(u16_at(&file, 4), Some(6), "tables");
    }

    #[test]
    fn a_file_that_is_no_font_says_so() {
        let said = |file: &'static [u8]| Font::new(file).err().unwrap().to_string();
        assert!(said(b"OTTO....").contains(".otf") && said(b"wOF2").contains(".woff"));
        assert!(said(b"hello").contains("damaged"));
        let cut = &include_bytes!("../fonts/Roboto-Regular.ttf")[..5_000];
        assert!(said(cut).contains("damaged"));
    }
}
