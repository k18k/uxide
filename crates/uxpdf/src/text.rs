//! Letters: which glyphs a text needs, and where its lines end.

use std::rc::Rc;

use crate::font::composed;
use crate::layout::{Layout, NEARLY};
use crate::view::{Align, Letters, Words};
use crate::{Color, Font};

/// How the texts in an element look, with everything from the elements around.
#[derive(Clone)]
pub(crate) struct Look {
    pub size: f64,
    pub line: f64,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub spacing: f64,
    pub color: Color,
    pub font: Font,
    pub align: Align,
    /// In points, above the line.
    pub raised: f64,
}

impl Look {
    pub fn with(&self, letters: &Letters) -> Look {
        let mut look = self.clone();
        look.size = letters.size.unwrap_or(look.size).max(0.1);
        look.line = letters.line.unwrap_or(look.line).max(0.0);
        look.bold = letters.bold.unwrap_or(look.bold);
        look.italic = letters.italic.unwrap_or(look.italic);
        look.underline = letters.underline.unwrap_or(look.underline);
        look.strike = letters.strike.unwrap_or(look.strike);
        look.spacing = letters.spacing.unwrap_or(look.spacing);
        look.color = letters.color.unwrap_or(look.color);
        look.align = letters.align.unwrap_or(look.align);
        if let Some(font) = &letters.font {
            look.font = font.clone();
        }
        if let Some(raised) = letters.raised {
            look.raised = raised * look.size;
            look.size *= 0.65;
        }
        look
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Glyph {
    pub id: u16,
    pub letter: char,
    pub face: usize,
    /// Which part of the text it belongs to.
    pub part: usize,
    /// To the next glyph, in points.
    pub width: f64,
    /// What the font says about that, as a share of the size.
    pub own: f64,
}

const SOFT_HYPHEN: char = '\u{ad}';
const NO_WIDTH: char = '\u{200b}';

impl Glyph {
    fn is_hidden(&self) -> bool {
        matches!(self.letter, SOFT_HYPHEN | NO_WIDTH)
    }
}

#[derive(Clone)]
pub(crate) struct TextLine {
    pub glyphs: Vec<Glyph>,
    pub width: f64,
    /// The last one of a paragraph, which is never stretched.
    pub is_last: bool,
    pub height: f64,
    /// From the top of the line.
    pub base: f64,
}

/// The look of a part of a text, and its link.
type Voice = (Rc<Look>, Option<String>);

pub(crate) struct Shaped {
    pub parts: Vec<Voice>,
    pub lines: Vec<TextLine>,
}

/// Chinese and Japanese, where a line can end after every letter.
fn is_wide(letter: char) -> bool {
    matches!(u32::from(letter), 0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF | 0x20000..=0x3FFFF)
}

/// Whether a line can end between two letters.
fn can_end(before: Option<char>, last: char, next: char) -> bool {
    if next == ' ' || matches!(next, '、' | '。' | '，' | '．' | '」' | '』' | '）' | '！' | '？' | '：' | '；' | 'ー')
    {
        return false;
    }
    match last {
        ' ' | NO_WIDTH | SOFT_HYPHEN | '—' => true,
        // Not in `-5` and not in `2026-12`.
        '-' | '–' => before.is_some_and(char::is_alphabetic) && next.is_alphabetic(),
        '「' | '『' | '（' => false,
        _ => is_wide(last) || is_wide(next),
    }
}

impl Layout<'_> {
    fn shape(&mut self, words: &Words, look: &Rc<Look>) -> (Vec<Voice>, Vec<Vec<Glyph>>) {
        let (mut parts, mut paragraphs) = (Vec::new(), vec![Vec::<Glyph>::new()]);
        for (part, words) in words.parts.iter().enumerate() {
            let look = Rc::new(look.with(&words.letters));
            let faces = look.font.choices(look.bold, look.italic);
            let places: Vec<usize> = faces.iter().map(|face| self.face(face)).collect();
            for letter in composed(&words.text).chars() {
                let (letter, times) = match letter {
                    '\n' => {
                        paragraphs.push(Vec::new());
                        continue;
                    }
                    '\t' => (' ', 4),
                    SOFT_HYPHEN | NO_WIDTH => (letter, 1),
                    '\r' | '\u{200c}'..='\u{200f}' | '\u{2060}' | '\u{feff}' | '\u{fe00}'..='\u{fe0f}' => continue,
                    _ if letter.is_control() => continue,
                    _ => (letter, 1),
                };
                let sought = if letter == SOFT_HYPHEN { '-' } else { letter };
                let mut choice = faces.iter().position(|face| face.glyph(sought) != 0);
                // Few fonts have all kinds of spaces and hyphens.
                let sought = match (choice, sought) {
                    (None, '\u{a0}' | '\u{2000}'..='\u{200a}' | '\u{202f}' | '\u{3000}') => ' ',
                    (None, '\u{2010}' | '\u{2011}' | '\u{2212}') => '-',
                    _ => sought,
                };
                choice = choice.or_else(|| faces.iter().position(|face| face.glyph(sought) != 0));
                if choice.is_none() && letter != NO_WIDTH {
                    self.warnings.insert(format!("the font has no `{letter}` (U+{:04X})", u32::from(letter)));
                }
                let choice = choice.unwrap_or(0);
                let id = faces[choice].glyph(sought);
                let own = faces[choice].advance(id);
                let mut glyph =
                    Glyph { id, letter, face: places[choice], part, width: own * look.size + look.spacing, own };
                if glyph.is_hidden() {
                    glyph.width = 0.0;
                }
                let line = paragraphs.last_mut().expect("there is always one");
                if let Some(last) = line.last_mut() {
                    // Digits keep their width, so that numbers stand below each other.
                    let are_digits = last.letter.is_ascii_digit() && letter.is_ascii_digit();
                    if last.part == part && last.face == glyph.face && !are_digits && !last.is_hidden() {
                        last.width += faces[choice].pair(last.id, id) * look.size;
                    }
                }
                line.extend(std::iter::repeat_n(glyph, times));
            }
            parts.push((look, words.link.clone()));
        }
        if parts.is_empty() {
            parts.push((look.clone(), None));
        }
        (parts, paragraphs)
    }

    /// Breaks a text into lines: between words, and inside of one that is too long.
    pub fn broken(&mut self, words: &Words, look: &Rc<Look>, width: f64) -> Shaped {
        let (parts, paragraphs) = self.shape(words, look);
        let mut lines = Vec::new();
        for glyphs in &paragraphs {
            let (mut start, mut at, mut used) = (0, 0, 0.0);
            let mut chosen = None;
            while at < glyphs.len() {
                let glyph = &glyphs[at];
                if at > start {
                    let last = &glyphs[at - 1];
                    let before = at.checked_sub(2).map(|before| glyphs[before].letter);
                    let hyphen = if last.letter == SOFT_HYPHEN { last.own * parts[last.part].0.size } else { 0.0 };
                    if can_end(before, last.letter, glyph.letter) && used + hyphen <= width + NEARLY {
                        chosen = Some(at);
                    }
                    if used + glyph.width > width + NEARLY && glyph.letter != ' ' {
                        let end = chosen.unwrap_or(at);
                        lines.push(self.line(&glyphs[start..end], &parts, false));
                        (start, at, used, chosen) = (end, end, 0.0, None);
                        continue;
                    }
                }
                used += glyph.width;
                at += 1;
            }
            lines.push(self.line(&glyphs[start..], &parts, true));
        }
        if let Some(most) = words.max_lines
            && lines.len() > most
        {
            lines.truncate(most);
            self.shorten(&mut lines[most - 1], &parts, width);
        }
        Shaped { parts, lines }
    }

    fn line(&mut self, glyphs: &[Glyph], parts: &[Voice], is_last: bool) -> TextLine {
        let end = glyphs.iter().rposition(|glyph| glyph.letter != ' ').map_or(0, |last| last + 1);
        let hyphen = glyphs[..end].last().filter(|last| last.letter == SOFT_HYPHEN && !is_last).copied();
        let mut glyphs: Vec<Glyph> = glyphs[..end].iter().filter(|glyph| !glyph.is_hidden()).copied().collect();
        if let Some(hyphen) = hyphen {
            glyphs.push(Glyph { letter: '-', width: hyphen.own * parts[hyphen.part].0.size, ..hyphen });
        }
        let mut line = TextLine { width: 0.0, glyphs, is_last, height: 0.0, base: 0.0 };
        self.measure(&mut line, parts);
        line
    }

    fn measure(&mut self, line: &mut TextLine, parts: &[Voice]) {
        line.width = line.glyphs.iter().map(|glyph| glyph.width).sum();
        let (mut height, mut above, mut below) = (0.0_f64, 0.0_f64, 0.0_f64);
        let mut last = usize::MAX;
        for part in line.glyphs.iter().map(|glyph| glyph.part).chain(line.glyphs.is_empty().then_some(0)) {
            if part == last {
                continue;
            }
            last = part;
            let look = &parts[part].0;
            // Small raised letters do not move the lines apart.
            if look.raised != 0.0 && line.glyphs.iter().any(|glyph| parts[glyph.part].0.raised == 0.0) {
                continue;
            }
            let face = look.font.face(look.bold, look.italic);
            height = height.max(look.size * look.line);
            above = above.max(face.ascent * look.size);
            below = below.max(face.descent * look.size);
        }
        line.height = height;
        line.base = (height - above - below) / 2.0 + above;
    }

    fn shorten(&mut self, line: &mut TextLine, parts: &[Voice], width: f64) {
        let part = line.glyphs.last().map_or(0, |glyph| glyph.part);
        let look = &parts[part].0;
        let face = look.font.face(look.bold, look.italic);
        let id = face.glyph('…');
        let own = face.advance(id);
        let more = Glyph { id, letter: '…', face: self.face(&face), part, width: own * look.size, own };
        let mut used: f64 = line.glyphs.iter().map(|glyph| glyph.width).sum();
        while let Some(last) = line.glyphs.last()
            && (used + more.width > width + NEARLY || last.letter == ' ')
        {
            used -= last.width;
            line.glyphs.pop();
        }
        line.glyphs.push(more);
        line.is_last = true;
        self.measure(line, parts);
    }
}
