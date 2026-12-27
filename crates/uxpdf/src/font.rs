//! TrueType fonts: how wide a text is, and a smaller file with only the letters
//! that a document uses.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock, Mutex};

use crate::Error;
use crate::drawing::Seg;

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
    /// For letters that the family does not have.
    others: Vec<Font>,
}

impl Font {
    /// The regular style, from the contents of a `.ttf` or `.otf` file, or the first
    /// font of a `.ttc` file. A document contains only the letters it uses of a
    /// `.ttf`, and the whole outlines of an `.otf`.
    pub fn new(file: impl Into<Cow<'static, [u8]>>) -> Result<Font, Error> {
        Ok(Font { faces: [Some(Arc::new(Face::new(file.into())?)), None, None, None], others: Vec::new() })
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

    /// Another font for letters that this one does not have, such as Chinese ones.
    pub fn fallback(mut self, other: Font) -> Font {
        self.others.push(other);
        self
    }

    /// The styles in which to look for a letter, the best first.
    pub(crate) fn choices(&self, bold: bool, italic: bool) -> Vec<Arc<Face>> {
        let mut faces = vec![self.face(bold, italic)];
        faces.extend(self.others.iter().flat_map(|other| other.choices(bold, italic)));
        faces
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
    /// Where the tables begin that move pairs of letters, such as `AV`, closer.
    pairs: Vec<usize>,
    known_pairs: Mutex<BTreeMap<(u16, u16), f64>>,
    /// The number of each glyph in a PostScript font that has its own.
    numbers: Option<Vec<u16>>,
    pub name: String,
}

fn u16_at(file: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(file.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(file: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_be_bytes(file.get(at..at + 4)?.try_into().ok()?) as usize)
}

impl Face {
    fn new(file: Cow<'static, [u8]>) -> Result<Face, Error> {
        if file.starts_with(b"wOF") {
            return Err(Error::Font("it is a web font (.woff); take the .ttf or .otf of the same font".into()));
        }
        Face::read(file).ok_or_else(|| Error::Font("it is not a TrueType or OpenType font, or it is damaged".into()))
    }

    fn read(file: Cow<'static, [u8]>) -> Option<Face> {
        let start = if file.starts_with(b"ttcf") { u32_at(&file, 12)? } else { 0 };
        let mut tables = BTreeMap::new();
        for index in 0..usize::from(u16_at(&file, start + 4)?) {
            let entry = start + 12 + index * 16;
            let name: [u8; 4] = file.get(entry..entry + 4)?.try_into().ok()?;
            let (from, length) = (u32_at(&file, entry + 8)?, u32_at(&file, entry + 12)?);
            file.get(from..from.checked_add(length)?)?;
            tables.insert(name, (from, length));
        }
        let at = |name: &[u8; 4]| tables.get(name).map(|(from, _)| *from);
        let numbers = match at(b"CFF ") {
            Some(cff) => own_numbers(&file[cff..]),
            None => {
                at(b"glyf")?;
                at(b"loca")?;
                None
            }
        };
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
            pairs: at(b"GPOS").and_then(|table| pair_tables(&file, table)).unwrap_or_default(),
            known_pairs: Mutex::default(),
            numbers,
            name: at(b"name").and_then(|table| name(&file, table)).unwrap_or_else(|| "Font".into()),
            tables,
            file,
        };
        let tables = [b"head", b"hhea", b"maxp"].map(|name| face.table(name).len());
        (units > 0.0 && face.metrics > 0 && tables[0] >= 54 && tables[1] >= 36 && tables[2] >= 6).then_some(face)
    }

    /// The outlines of a font with PostScript outlines.
    pub fn postscript(&self) -> Option<&[u8]> {
        self.tables.contains_key(b"CFF ").then(|| self.table(b"CFF "))
    }

    /// The number that a PostScript font has for a glyph.
    pub fn number(&self, glyph: u16) -> u16 {
        self.numbers.as_ref().and_then(|numbers| numbers.get(usize::from(glyph)).copied()).unwrap_or(glyph)
    }

    /// How much closer the second glyph stands than its width says, as a share of
    /// the size. Mostly below zero.
    pub fn pair(&self, first: u16, second: u16) -> f64 {
        if self.pairs.is_empty() && !self.tables.contains_key(b"kern") {
            return 0.0;
        }
        let mut known = self.known_pairs.lock().unwrap_or_else(|error| error.into_inner());
        *known.entry((first, second)).or_insert_with(|| {
            let units = match self.pairs.is_empty() {
                true => old_pair(self.table(b"kern"), first, second),
                false => self.pairs.iter().find_map(|table| pair_in(self.file.get(*table..)?, first, second)),
            };
            f64::from(units.unwrap_or(0)) / self.units
        })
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

    #[cfg(test)]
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

    /// The lines and curves of a glyph, as shares of the size, for a preview.
    pub fn drawn(&self, glyph: u16) -> Vec<Seg> {
        let mut out = Vec::new();
        self.draw_into(glyph, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], 0, &mut out);
        out
    }

    fn draw_into(&self, glyph: u16, matrix: [f64; 6], depth: usize, out: &mut Vec<Seg>) -> Option<()> {
        let outline = self.outline(glyph);
        let contours = u16_at(outline, 0)? as i16;
        let short = |at: usize| Some(f64::from(u16_at(outline, at)? as i16));
        if contours < 0 {
            for at in Self::parts(outline) {
                let flags = u16_at(outline, at - 2)?;
                let (dx, dy, next) = match flags & 1 != 0 {
                    true => (short(at + 2)?, short(at + 4)?, at + 6),
                    false => (f64::from(*outline.get(at + 2)? as i8), f64::from(*outline.get(at + 3)? as i8), at + 4),
                };
                let scale = |at: usize| Some(short(at)? / 16384.0);
                let own = if flags & 8 != 0 {
                    [scale(next)?, 0.0, 0.0, scale(next)?]
                } else if flags & 0x40 != 0 {
                    [scale(next)?, 0.0, 0.0, scale(next + 2)?]
                } else if flags & 0x80 != 0 {
                    [scale(next)?, scale(next + 2)?, scale(next + 4)?, scale(next + 6)?]
                } else {
                    [1.0, 0.0, 0.0, 1.0]
                };
                let part = crate::drawing::joined(matrix, [own[0], own[1], own[2], own[3], dx, dy]);
                if depth < 6 {
                    self.draw_into(u16_at(outline, at)?, part, depth + 1, out);
                }
            }
            return Some(());
        }
        let contours = contours as usize;
        let ends: Vec<usize> =
            (0..contours).map(|at| u16_at(outline, 10 + at * 2).map(usize::from)).collect::<Option<_>>()?;
        let count = ends.last()? + 1;
        let mut at = 12 + contours * 2 + usize::from(u16_at(outline, 10 + contours * 2)?);
        let mut flags = Vec::new();
        while flags.len() < count {
            let flag = *outline.get(at)?;
            at += 1;
            flags.push(flag);
            if flag & 8 != 0 {
                flags.extend(std::iter::repeat_n(flag, usize::from(*outline.get(at)?)));
                at += 1;
            }
        }
        let mut axis = |short_bit: u8, same_bit: u8| {
            let mut value = 0.0;
            flags[..count]
                .iter()
                .map(|flag| {
                    if flag & short_bit != 0 {
                        let step = f64::from(*outline.get(at)?);
                        at += 1;
                        value += if flag & same_bit != 0 { step } else { -step };
                    } else if flag & same_bit == 0 {
                        value += f64::from(u16_at(outline, at)? as i16);
                        at += 2;
                    }
                    Some(value)
                })
                .collect::<Option<Vec<f64>>>()
        };
        let (xs, ys) = (axis(2, 16)?, axis(4, 32)?);
        let place = |x: f64, y: f64| {
            let (x, y) = crate::drawing::moved(matrix, x, y);
            (x / self.units, y / self.units)
        };
        let mut from = 0;
        for end in ends {
            let points: Vec<(f64, f64, bool)> =
                (from..=end).map(|at| Some((*xs.get(at)?, *ys.get(at)?, flags[at] & 1 != 0))).collect::<Option<_>>()?;
            from = end + 1;
            let Some(first) = points.first() else { continue };
            let middle = |a: (f64, f64, bool), b: (f64, f64, bool)| ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
            // A contour can begin beside the line.
            let start = match (first.2, points.last()) {
                (true, _) | (_, None) => (first.0, first.1),
                (false, Some(last)) if last.2 => (last.0, last.1),
                (false, Some(last)) => middle(*first, *last),
            };
            let (x, y) = place(start.0, start.1);
            out.push(Seg::Move(x, y));
            let mut now = start;
            let mut waiting: Option<(f64, f64, bool)> = None;
            let mut curve = |now: &mut (f64, f64), over: (f64, f64, bool), to: (f64, f64)| {
                // A curve with one point beside it, as one with two.
                let near = |a: f64, b: f64| a + (b - a) * 2.0 / 3.0;
                let one = place(near(now.0, over.0), near(now.1, over.1));
                let two = place(near(to.0, over.0), near(to.1, over.1));
                let end = place(to.0, to.1);
                out.push(Seg::Curve([one.0, one.1, two.0, two.1, end.0, end.1]));
                *now = to;
            };
            for point in points.iter().skip(usize::from(first.2)) {
                match (waiting, point.2) {
                    (None, true) => {
                        now = (point.0, point.1);
                        curve(&mut now, *point, (point.0, point.1));
                    }
                    (None, false) => waiting = Some(*point),
                    (Some(over), true) => {
                        curve(&mut now, over, (point.0, point.1));
                        waiting = None;
                    }
                    (Some(over), false) => {
                        curve(&mut now, over, middle(over, *point));
                        waiting = Some(*point);
                    }
                }
            }
            if let Some(over) = waiting {
                curve(&mut now, over, start);
            }
            out.push(Seg::Close);
        }
        Some(())
    }

    /// The box around all glyphs, in thousandths of the size.
    pub fn bounds(&self) -> [i32; 4] {
        let head = self.table(b"head");
        [36, 38, 40, 42].map(|at| (f64::from(u16_at(head, at).unwrap_or(0) as i16) * 1000.0 / self.units) as i32)
    }
}

/// The name of a font for programs, without signs that a PDF does not take.
fn name(file: &[u8], table: usize) -> Option<String> {
    let texts = table + usize::from(u16_at(file, table + 4)?);
    for index in 0..usize::from(u16_at(file, table + 2)?) {
        let entry = table + 6 + index * 12;
        if u16_at(file, entry + 6)? != 6 {
            continue;
        }
        let (length, from) = (usize::from(u16_at(file, entry + 8)?), texts + usize::from(u16_at(file, entry + 10)?));
        let name: String = file
            .get(from..from + length)?
            .iter()
            .map(|byte| char::from(*byte))
            .filter(|letter| letter.is_ascii_alphanumeric() || *letter == '-')
            .take(60)
            .collect();
        if !name.is_empty() {
            return Some(name);
        }
    }
    None
}

/// Where the tables for pairs of letters are.
fn pair_tables(file: &[u8], gpos: usize) -> Option<Vec<usize>> {
    let features = gpos + usize::from(u16_at(file, gpos + 6)?);
    let lookups = gpos + usize::from(u16_at(file, gpos + 8)?);
    let mut wanted = std::collections::BTreeSet::new();
    for index in 0..usize::from(u16_at(file, features)?) {
        let entry = features + 2 + index * 6;
        if file.get(entry..entry + 4)? == b"kern" {
            let feature = features + usize::from(u16_at(file, entry + 4)?);
            for index in 0..usize::from(u16_at(file, feature + 2)?) {
                wanted.insert(usize::from(u16_at(file, feature + 4 + index * 2)?));
            }
        }
    }
    let mut found = Vec::new();
    for lookup in wanted {
        let lookup = lookups + usize::from(u16_at(file, lookups + 2 + lookup * 2)?);
        let kind = u16_at(file, lookup)?;
        for index in 0..usize::from(u16_at(file, lookup + 4)?) {
            let table = lookup + usize::from(u16_at(file, lookup + 6 + index * 2)?);
            match kind {
                2 => found.push(table),
                // A table that is too far away for a short number.
                9 if u16_at(file, table + 2)? == 2 => found.push(table + u32_at(file, table + 4)?),
                _ => {}
            }
        }
    }
    Some(found)
}

/// The place of a glyph in a list of glyphs.
fn covered(table: &[u8], glyph: u16) -> Option<usize> {
    let count = usize::from(u16_at(table, 2)?);
    let (size, is_list) = if u16_at(table, 0)? == 1 { (2, true) } else { (6, false) };
    let (mut low, mut high) = (0, count);
    while low < high {
        let middle = (low + high) / 2;
        let at = 4 + middle * size;
        let first = u16_at(table, at)?;
        let last = if is_list { first } else { u16_at(table, at + 2)? };
        if glyph < first {
            high = middle;
        } else if glyph > last {
            low = middle + 1;
        } else {
            return Some(if is_list {
                middle
            } else {
                usize::from(u16_at(table, at + 4)?) + usize::from(glyph - first)
            });
        }
    }
    None
}

fn class(table: &[u8], glyph: u16) -> Option<usize> {
    if u16_at(table, 0)? == 1 {
        let place = glyph.checked_sub(u16_at(table, 2)?).filter(|place| *place < u16_at(table, 4).unwrap_or(0));
        return Some(place.and_then(|place| u16_at(table, 6 + usize::from(place) * 2)).map_or(0, usize::from));
    }
    for range in 0..usize::from(u16_at(table, 2)?) {
        let at = 4 + range * 6;
        if (u16_at(table, at)?..=u16_at(table, at + 2)?).contains(&glyph) {
            return Some(usize::from(u16_at(table, at + 4)?));
        }
    }
    Some(0)
}

fn pair_in(table: &[u8], first: u16, second: u16) -> Option<i16> {
    let place = covered(table.get(usize::from(u16_at(table, 2)?)..)?, first)?;
    let (one, two) = (u16_at(table, 4)?, u16_at(table, 6)?);
    let bytes = (one.count_ones() + two.count_ones()) as usize * 2;
    // The width of the first glyph comes after its place, if that is there.
    let step = (one & 3).count_ones() as usize * 2;
    let has_width = one & 4 != 0;
    let at = if u16_at(table, 0)? == 1 {
        let set = usize::from(u16_at(table, 10 + place * 2)?);
        let count = usize::from(u16_at(table, set)?);
        let found =
            (0..count).map(|index| set + 2 + index * (2 + bytes)).find(|at| u16_at(table, *at) == Some(second))?;
        found + 2
    } else {
        let one = class(table.get(usize::from(u16_at(table, 8)?)..)?, first)?;
        let two = class(table.get(usize::from(u16_at(table, 10)?)..)?, second)?;
        16 + (one * usize::from(u16_at(table, 14)?) + two) * bytes
    };
    if has_width { Some(u16_at(table, at + step)? as i16) } else { Some(0) }
}

/// The same from the table that older fonts have.
fn old_pair(kern: &[u8], first: u16, second: u16) -> Option<i16> {
    // Only the first table, in the format that Windows reads.
    if u16_at(kern, 0)? != 0 || u16_at(kern, 8)? >> 8 != 0 {
        return None;
    }
    let count = usize::from(u16_at(kern, 10)?);
    let wanted = u32::from(first) << 16 | u32::from(second);
    let (mut low, mut high) = (0, count);
    while low < high {
        let middle = (low + high) / 2;
        let at = 18 + middle * 6;
        match (u32_at(kern, at)? as u32).cmp(&wanted) {
            std::cmp::Ordering::Equal => return Some(u16_at(kern, at + 4)? as i16),
            std::cmp::Ordering::Less => low = middle + 1,
            std::cmp::Ordering::Greater => high = middle,
        }
    }
    None
}

/// Large PostScript fonts, mostly Asian ones, number their glyphs themselves.
fn own_numbers(cff: &[u8]) -> Option<Vec<u16>> {
    /// The parts of a list, and where it ends.
    fn list(cff: &[u8], at: usize) -> Option<(Vec<(usize, usize)>, usize)> {
        let count = usize::from(u16_at(cff, at)?);
        if count == 0 {
            return Some((Vec::new(), at + 2));
        }
        let size = usize::from(*cff.get(at + 2)?);
        let place = |index: usize| {
            let from = at + 3 + index * size;
            Some(cff.get(from..from + size)?.iter().fold(0, |sum, byte| sum << 8 | usize::from(*byte)))
        };
        let base = at + 2 + (count + 1) * size;
        let parts = (0..count).map(|index| Some((base + place(index)?, base + place(index + 1)?)));
        Some((parts.collect::<Option<_>>()?, base + place(count)?))
    }
    let (_, tops) = list(cff, usize::from(*cff.get(2)?))?;
    let (tops, _) = list(cff, tops)?;
    let top = cff.get(tops.first()?.0..tops.first()?.1)?;
    let (mut values, mut at) = (Vec::new(), 0);
    let (mut charset, mut glyphs, mut has_numbers) = (0, 0, false);
    while at < top.len() {
        let byte = top[at];
        at += 1;
        match byte {
            0..=21 => {
                let last: i64 = values.last().copied().unwrap_or(0);
                match byte {
                    12 => {
                        has_numbers |= top.get(at) == Some(&30);
                        at += 1;
                    }
                    15 => charset = last as usize,
                    17 => glyphs = last as usize,
                    _ => {}
                }
                values.clear();
            }
            28 => {
                values.push(i64::from(u16_at(top, at)? as i16));
                at += 2;
            }
            29 => {
                values.push(i64::from(u32_at(top, at)? as u32 as i32));
                at += 4;
            }
            30 => {
                while top.get(at)? & 0xF != 0xF && top[at] >> 4 != 0xF {
                    at += 1;
                }
                at += 1;
                values.push(0);
            }
            32..=246 => values.push(i64::from(byte) - 139),
            247..=250 => {
                values.push((i64::from(byte) - 247) * 256 + i64::from(*top.get(at)?) + 108);
                at += 1;
            }
            251..=254 => {
                values.push(-(i64::from(byte) - 251) * 256 - i64::from(*top.get(at)?) - 108);
                at += 1;
            }
            _ => {}
        }
    }
    if !has_numbers || charset < 3 {
        return None;
    }
    let count = usize::from(u16_at(cff, glyphs)?);
    let mut numbers = vec![0_u16];
    let format = *cff.get(charset)?;
    let mut at = charset + 1;
    while numbers.len() < count {
        let first = u16_at(cff, at)?;
        let more = match format {
            0 => 0,
            1 => u16::from(*cff.get(at + 2)?),
            _ => u16_at(cff, at + 2)?,
        };
        at += 2 + usize::from(format.min(2));
        numbers.extend((0..=more).map(|step| first.wrapping_add(step)));
    }
    Some(numbers)
}

/// Letters with a mark that stand as two signs, as the names of files on a Mac
/// have them, as the one that fonts know: `z` and a dot above become `ż`.
pub(crate) fn composed(text: &str) -> Cow<'_, str> {
    static KNOWN: LazyLock<BTreeMap<(char, char), char>> = LazyLock::new(|| {
        let letters: Vec<char> = include_str!("composed.txt").chars().collect();
        letters.as_chunks().0.iter().map(|[letter, mark, whole]| ((*letter, *mark), *whole)).collect()
    });
    if !text.chars().any(|letter| (0x300..0x370).contains(&u32::from(letter))) {
        return text.into();
    }
    let mut out = String::new();
    for letter in text.chars() {
        match out.chars().last().and_then(|last| KNOWN.get(&(last, letter))) {
            Some(whole) => {
                out.pop();
                out.push(*whole);
            }
            None => out.push(letter),
        }
    }
    out.into()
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
        assert!(face.pair(face.glyph('A'), face.glyph('V')) < -0.01);
        assert_eq!(face.pair(face.glyph('1'), face.glyph('1')), 0.0);
        assert_eq!(face.name, "Roboto-Regular");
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
    fn a_letter_and_its_mark_become_one() {
        let parts: String =
            ['z', 'ż', 'e', 'x'].map(|letter| if letter == 'ż' { '\u{307}' } else { letter }).iter().collect();
        assert_eq!(composed(&parts), "żex");
        assert_eq!(composed("a\u{302}\u{301}"), "ấ");
        assert!(matches!(composed("plain"), Cow::Borrowed(_)));
    }

    #[test]
    fn a_file_that_is_no_font_says_so() {
        let said = |file: &'static [u8]| Font::new(file).err().unwrap().to_string();
        assert!(said(b"OTTO....").contains("damaged") && said(b"wOF2").contains(".woff"));
        assert!(said(b"hello").contains("damaged"));
        let cut = &include_bytes!("../fonts/Roboto-Regular.ttf")[..5_000];
        assert!(said(cut).contains("damaged"));
    }
}
