//! Puts elements onto pages.
//!
//! Everything flows from a position to a later one, on the same page or on one
//! after it. Pages are lists of things to draw, made when something reaches them.

use std::collections::BTreeSet;
use std::sync::Arc;

use crate::font::Face;
use crate::image::Picture;
use crate::view::{Align, Color, Element, Justify, Kind, Letters, Style};
use crate::{Error, Setup};

/// Less than anybody sees: sums of fractions are not exact.
const NEARLY: f64 = 0.01;

pub(crate) enum Mark {
    Box { x: f64, y: f64, width: f64, height: f64, radius: f64, fill: Option<Color>, line: Option<(f64, Color)> },
    Line { x: f64, y: f64, size: f64, color: Color, face: usize, glyphs: Vec<u16>, text: String },
    Picture { x: f64, y: f64, width: f64, height: f64, index: usize },
    Link { x: f64, y: f64, width: f64, height: f64, address: String },
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Spot {
    page: usize,
    y: f64,
}

#[derive(Clone, Copy)]
struct Area {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

pub(crate) struct Layout<'a> {
    setup: &'a Setup,
    pub pages: Vec<Vec<Mark>>,
    pub faces: Vec<Arc<Face>>,
    pub pictures: Vec<(*const u8, usize, Picture)>,
    pub warnings: BTreeSet<String>,
    top: f64,
    /// Infinite where nothing may move to another page.
    bottom: f64,
}

impl<'a> Layout<'a> {
    pub fn new(setup: &'a Setup, view: &Element) -> Result<Self, Error> {
        let (margin, (_, height)) = (setup.margin, setup.size);
        let mut layout = Layout {
            setup,
            pages: vec![Vec::new()],
            faces: Vec::new(),
            pictures: Vec::new(),
            warnings: BTreeSet::new(),
            top: margin,
            bottom: height - margin,
        };
        let width = setup.size.0 - 2.0 * margin;
        if width <= 0.0 || layout.bottom <= layout.top {
            return Err(Error::Layout("the margin leaves no room on the page".into()));
        }
        layout.flow(view, margin, width, Spot { page: 0, y: margin }, 0.0)?;
        layout.each_page(view)?;
        Ok(layout)
    }

    // --- How large something is ---

    fn face(&mut self, letters: &Letters) -> Arc<Face> {
        letters.font.as_ref().unwrap_or(&self.setup.font).face(letters.bold, letters.italic)
    }

    fn size(&self, letters: &Letters) -> (f64, f64) {
        let size = letters.size.unwrap_or(self.setup.font_size);
        (size, letters.line.unwrap_or(size * 1.35))
    }

    /// The width that something has when nothing limits it.
    fn natural_width(&mut self, element: &Element) -> Result<f64, Error> {
        let style = &element.style;
        if let Some(width) = style.width {
            return Ok(width);
        }
        let inside = match &element.kind {
            Kind::Text(letters) => {
                let (face, (size, _)) = (self.face(letters), self.size(letters));
                letters.text.lines().map(|line| face.width(line, size)).fold(0.0, f64::max)
            }
            Kind::Image(file) => {
                let (width, height) = self.picture(file)?.1;
                style.height.map_or(width * 0.75, |shown| shown * width / height)
            }
            Kind::Row(children) => {
                let mut sum = 0.0;
                for child in shown(children) {
                    sum += self.natural_width(child)?;
                }
                sum + gaps(style, children)
            }
            Kind::Column(children) | Kind::Group(children) => {
                let mut widest: f64 = 0.0;
                for child in shown(children) {
                    widest = widest.max(self.natural_width(child)?);
                }
                widest
            }
            Kind::PageBreak | Kind::EachPage(_) => 0.0,
        };
        Ok(inside + style.padding.left + style.padding.right)
    }

    /// The height at a width, if there was one endless page.
    fn height(&mut self, element: &Element, width: f64) -> Result<f64, Error> {
        let style = &element.style;
        if let Some(height) = style.height {
            return Ok(height);
        }
        let inner = width - style.padding.left - style.padding.right;
        let inside = match &element.kind {
            Kind::Text(letters) => self.lines(letters, inner).len() as f64 * self.size(letters).1,
            Kind::Image(file) => {
                let (width, height) = self.picture(file)?.1;
                inner * height / width
            }
            Kind::Row(children) => {
                let mut highest: f64 = 0.0;
                for (child, width) in shown(children).zip(self.widths(children, style, inner)?) {
                    highest = highest.max(self.height(child, width)?);
                }
                highest
            }
            Kind::Column(children) | Kind::Group(children) => {
                let mut sum = 0.0;
                for child in shown(children) {
                    let width = self.across(child, style, inner)?;
                    sum += self.height(child, width)?;
                }
                sum + gaps(style, children)
            }
            Kind::PageBreak | Kind::EachPage(_) => 0.0,
        };
        Ok(inside + style.padding.top + style.padding.bottom)
    }

    /// The least that has to fit on a page before something may begin there.
    fn beginning(&mut self, element: &Element, width: f64) -> Result<f64, Error> {
        let style = &element.style;
        if style.keep_together || style.height.is_some() || matches!(element.kind, Kind::Row(_) | Kind::Image(_)) {
            return self.height(element, width);
        }
        let inner = width - style.padding.left - style.padding.right;
        let inside = match &element.kind {
            Kind::Text(letters) => self.size(letters).1,
            Kind::Column(children) | Kind::Group(children) => match shown(children).next() {
                Some(first) => {
                    let width = self.across(first, style, inner)?;
                    self.beginning(first, width)?
                }
                None => 0.0,
            },
            _ => 0.0,
        };
        Ok(inside + style.padding.top)
    }

    /// The width of a child in a column.
    fn across(&mut self, child: &Element, style: &Style, inner: f64) -> Result<f64, Error> {
        let is_free = matches!(child.kind, Kind::Image(_)) || style.align.is_some_and(|align| align != Align::Stretch);
        if child.style.width.is_none() && !is_free {
            return Ok(inner);
        }
        Ok(self.natural_width(child)?.min(inner))
    }

    /// The widths of the children of a row.
    fn widths(&mut self, children: &[Element], style: &Style, inner: f64) -> Result<Vec<f64>, Error> {
        let room = (inner - gaps(style, children)).max(0.0);
        let mut widths = Vec::new();
        let (mut fixed, mut own, mut shares) = (0.0, 0.0, 0.0);
        for child in shown(children) {
            let width =
                if child.style.grow > 0.0 && child.style.width.is_none() { 0.0 } else { self.natural_width(child)? };
            widths.push(width);
            shares += if child.style.width.is_none() { child.style.grow } else { 0.0 };
            *(if child.style.width.is_some() { &mut fixed } else { &mut own }) += width;
        }
        // Too much: what has no width of its own gets narrower.
        let shrink = if fixed + own > room + NEARLY { ((room - fixed) / own).max(0.0) } else { 1.0 };
        let free = (room - fixed - own * shrink).max(0.0);
        for (child, width) in shown(children).zip(&mut widths) {
            if child.style.width.is_none() {
                *width = *width * shrink + if shares > 0.0 { free * child.style.grow / shares } else { 0.0 };
            }
        }
        Ok(widths)
    }

    /// Breaks a text into lines: between words, and inside of one that is too long.
    fn lines(&mut self, letters: &Letters, width: f64) -> Vec<String> {
        let (face, (size, _)) = (self.face(letters), self.size(letters));
        let mut lines = Vec::new();
        for paragraph in letters.text.split('\n') {
            let mut line = String::new();
            let mut used = 0.0;
            for word in paragraph.trim_end_matches(['\r', ' ']).split_inclusive(' ') {
                let (seen, whole) = (face.width(word.trim_end_matches(' '), size), face.width(word, size));
                if used + seen > width + NEARLY && !line.is_empty() {
                    lines.push(std::mem::take(&mut line).trim_end_matches(' ').to_string());
                    used = 0.0;
                }
                if seen <= width + NEARLY {
                    line += word;
                    used += whole;
                    continue;
                }
                for letter in word.chars() {
                    let step = face.advance(face.glyph(letter)) * size;
                    if used + step > width + NEARLY && !line.is_empty() && letter != ' ' {
                        lines.push(std::mem::take(&mut line));
                        used = 0.0;
                    }
                    line.push(letter);
                    used += step;
                }
            }
            lines.push(line.trim_end_matches(' ').to_string());
        }
        lines
    }

    /// The place of a picture in the list, and its size in points of the picture.
    fn picture(&mut self, file: &[u8]) -> Result<(usize, (f64, f64)), Error> {
        let is_it = |(at, length, _): &(*const u8, usize, Picture)| (*at, *length) == (file.as_ptr(), file.len());
        let index = match self.pictures.iter().position(is_it) {
            Some(index) => index,
            None => {
                self.pictures.push((file.as_ptr(), file.len(), Picture::read(file)?));
                self.pictures.len() - 1
            }
        };
        let Picture { width, height, .. } = self.pictures[index].2;
        Ok((index, (width as f64, height as f64)))
    }

    // --- Where it goes ---

    fn draw(&mut self, page: usize, mark: Mark) {
        while self.pages.len() <= page {
            self.pages.push(Vec::new());
        }
        self.pages[page].push(mark);
    }

    fn next_page(&self, at: Spot) -> Spot {
        Spot { page: at.page + 1, y: self.top }
    }

    /// Puts an element at a place and gives the place after it. `least` is the
    /// height that it fills when it has less in it.
    fn flow(&mut self, element: &Element, x: f64, width: f64, at: Spot, least: f64) -> Result<Spot, Error> {
        let style = &element.style;
        match &element.kind {
            Kind::PageBreak if at.y > self.top => return Ok(self.next_page(at)),
            Kind::PageBreak | Kind::EachPage(_) => return Ok(at),
            _ => {}
        }
        let mut at = at;
        let needs = self.beginning(element, width)?.max(if style.keep_together { least } else { 0.0 });
        let fits_nowhere = needs > self.bottom - self.top + NEARLY;
        if at.y + needs > self.bottom + NEARLY && at.y > self.top + NEARLY && !fits_nowhere {
            at = self.next_page(at);
        }
        if fits_nowhere && matches!(element.kind, Kind::Image(_)) {
            self.warnings.insert("a picture is higher than a page".into());
        }
        // What is behind the children has to be drawn before them.
        let before: Vec<usize> = self.pages.iter().map(Vec::len).collect();
        let edges = style.padding;
        let inner = Area {
            x: x + edges.left,
            y: at.y + edges.top,
            width: (width - edges.left - edges.right).max(0.0),
            height: (style.height.unwrap_or(least).max(least) - edges.top - edges.bottom).max(0.0),
        };
        let from = Spot { page: at.page, y: inner.y };
        let mut end = match &element.kind {
            Kind::Text(letters) => self.text(letters, style, inner, from)?,
            Kind::Image(file) => {
                let index = self.picture(file)?.0;
                let height = self.height(element, width)? - edges.top - edges.bottom;
                self.draw(at.page, Mark::Picture { x: inner.x, y: inner.y, width: inner.width, height, index });
                Spot { page: at.page, y: inner.y + height }
            }
            Kind::Row(children) => self.row(children, style, inner, from, fits_nowhere)?,
            Kind::Column(children) | Kind::Group(children) => self.column(children, style, inner, from)?,
            Kind::PageBreak | Kind::EachPage(_) => from,
        };
        end.y = (end.y + edges.bottom).min(self.bottom.max(end.y));
        if let Some(height) = style.height {
            end = Spot { page: at.page, y: at.y + height };
        } else if end.page == at.page {
            end.y = end.y.max(at.y + least);
        }
        self.backdrop(style, x, width, at, end, &before);
        for child in children(element).iter().filter(|child| child.style.place.is_some()) {
            self.placed(child, Area { x, y: at.y, width, height: 0.0 }, at, end)?;
        }
        Ok(end)
    }

    /// The background, the line around and the link, on each page the element is on.
    fn backdrop(&mut self, style: &Style, x: f64, width: f64, at: Spot, end: Spot, before: &[usize]) {
        let line = (style.border > 0.0).then(|| (style.border, style.border_color.unwrap_or(Color::BLACK)));
        for page in at.page..=end.page {
            let y = if page == at.page { at.y } else { self.top };
            let height = if page == end.page { end.y } else { self.bottom } - y;
            if height <= 0.0 {
                continue;
            }
            if style.background.is_some() || line.is_some() {
                while self.pages.len() <= page {
                    self.pages.push(Vec::new());
                }
                let mark = Mark::Box { x, y, width, height, radius: style.corner_radius, fill: style.background, line };
                self.pages[page].insert(before.get(page).copied().unwrap_or(0), mark);
            }
            if let Some(address) = &style.link {
                self.draw(page, Mark::Link { x, y, width, height, address: address.clone() });
            }
        }
    }

    fn text(&mut self, letters: &Letters, style: &Style, area: Area, mut at: Spot) -> Result<Spot, Error> {
        let (face, (size, line)) = (self.face(letters), self.size(letters));
        let index = match self.faces.iter().position(|known| Arc::ptr_eq(known, &face)) {
            Some(index) => index,
            None => {
                self.faces.push(face.clone());
                self.faces.len() - 1
            }
        };
        let color = letters.color.unwrap_or(self.setup.color);
        for text in self.lines(letters, area.width) {
            if at.y + line > self.bottom + NEARLY && at.y > self.top + NEARLY {
                at = self.next_page(at);
            }
            let free = area.width - face.width(&text, size);
            let x = area.x
                + match style.align {
                    Some(Align::Center) => free / 2.0,
                    Some(Align::End) => free,
                    _ => 0.0,
                };
            let y = at.y + (line - (face.ascent + face.descent) * size) / 2.0 + face.ascent * size;
            let glyphs: Vec<u16> = text.chars().map(|letter| face.glyph(letter)).collect();
            for letter in text.chars().filter(|letter| face.glyph(*letter) == 0) {
                self.warnings.insert(format!("the font has no `{letter}` (U+{:04X})", u32::from(letter)));
            }
            if !text.is_empty() {
                self.draw(at.page, Mark::Line { x, y, size, color, face: index, glyphs, text });
            }
            at.y += line;
        }
        Ok(at)
    }

    fn row(&mut self, children: &[Element], style: &Style, area: Area, at: Spot, splits: bool) -> Result<Spot, Error> {
        let widths = self.widths(children, style, area.width)?;
        let mut heights = Vec::new();
        for (child, width) in shown(children).zip(&widths) {
            heights.push(self.height(child, *width)?);
        }
        let highest = heights.iter().copied().fold(area.height, f64::max);
        let free = area.width - widths.iter().sum::<f64>() - gaps(style, children);
        let (mut x, between) = justified(style, free, shown(children).count());
        x += area.x;
        let mut end = Spot { page: at.page, y: at.y + if splits { 0.0 } else { highest } };
        for ((child, width), height) in shown(children).zip(widths).zip(heights) {
            // A row that is higher than a page goes on in each of its columns.
            let (down, least) = match style.align {
                _ if splits => (0.0, 0.0),
                Some(Align::Center) => ((highest - height) / 2.0, 0.0),
                Some(Align::End) => (highest - height, 0.0),
                Some(Align::Stretch) => (0.0, highest),
                _ => (0.0, 0.0),
            };
            let place = self.moved(child, x, Spot { page: at.page, y: at.y + down });
            let done = self.flow(child, place.0, width, place.1, least)?;
            if splits && (done.page, done.y) > (end.page, end.y) {
                end = done;
            }
            x += width + style.gap + between;
        }
        Ok(end)
    }

    fn column(&mut self, children: &[Element], style: &Style, area: Area, mut at: Spot) -> Result<Spot, Error> {
        // Only a height leaves room to share.
        let mut free = 0.0;
        let shares: f64 = shown(children).map(|child| child.style.grow).sum();
        if area.height > 0.0 {
            free = area.height - gaps(style, children);
            for child in shown(children) {
                let width = self.across(child, style, area.width)?;
                free -= self.height(child, width)?;
            }
        }
        let free = free.max(0.0);
        let rest = if shares > 0.0 { 0.0 } else { free };
        let (down, between) = justified(style, rest, shown(children).count());
        at.y += down;
        let mut is_first = true;
        for child in shown(children) {
            if !is_first && at.y > self.top {
                at.y += style.gap + between;
            }
            is_first = matches!(child.kind, Kind::PageBreak | Kind::EachPage(_)) && is_first;
            let width = self.across(child, style, area.width)?;
            let right = match style.align {
                Some(Align::Center) => (area.width - width) / 2.0,
                Some(Align::End) => area.width - width,
                _ => 0.0,
            };
            let least = if shares > 0.0 && child.style.grow > 0.0 {
                self.height(child, width)? + free * child.style.grow / shares
            } else {
                0.0
            };
            let (x, place) = self.moved(child, area.x + right, at);
            let end = self.flow(child, x, width, place, least)?;
            at = Spot { page: end.page, y: end.y - child.style.offset.1 * f64::from(u8::from(end.page == at.page)) };
        }
        Ok(at)
    }

    /// Where `offset_x` and `offset_y` put something.
    fn moved(&self, child: &Element, x: f64, at: Spot) -> (f64, Spot) {
        (x + child.style.offset.0, Spot { y: at.y + child.style.offset.1, ..at })
    }

    /// An element with a `place`, over the area of the one around.
    fn placed(&mut self, child: &Element, area: Area, at: Spot, end: Spot) -> Result<(), Error> {
        let (right, down) = child.style.place.map_or((0.0, 0.0), |place| place.shares());
        let width = self.natural_width(child)?.min(area.width);
        let height = self.height(child, width)?;
        // At the top it belongs to the first page of the area, at the bottom to the last.
        let page = if down < 1.0 { at.page } else { end.page };
        let top = if page == at.page { at.y } else { self.top };
        let bottom = if page == end.page { end.y } else { self.bottom };
        let spot = Spot { page, y: top + (bottom - top - height) * down };
        let (x, spot) = self.moved(child, area.x + (area.width - width) * right, spot);
        let usual = std::mem::replace(&mut self.bottom, f64::INFINITY);
        let done = self.flow(child, x, width, spot, 0.0);
        self.bottom = usual;
        done.map(|_| ())
    }

    /// What stands on every page, behind its content.
    fn each_page(&mut self, view: &Element) -> Result<(), Error> {
        let mut found = Vec::new();
        collect(view, &mut found);
        let pages = std::mem::take(&mut self.pages);
        let total = pages.len();
        let mut done = Vec::new();
        for (index, content) in pages.into_iter().enumerate() {
            self.pages = vec![Vec::new()];
            for element in &found {
                let Kind::EachPage(make) = &element.kind else { continue };
                let mut inside = make(index + 1, total).inside();
                let inset = if element.style.keep_together { element.style.padding.top } else { 24.0 };
                let (width, height) = self.setup.size;
                inside.style = Style { height: Some(height - 2.0 * inset), ..Style::default() };
                let usual = (self.top, std::mem::replace(&mut self.bottom, f64::INFINITY));
                let put = self.flow(&inside, inset, width - 2.0 * inset, Spot { page: 0, y: inset }, 0.0);
                (self.top, self.bottom) = usual;
                put?;
            }
            let mut page = std::mem::take(&mut self.pages[0]);
            page.extend(content);
            done.push(page);
        }
        self.pages = done;
        Ok(())
    }
}

fn collect<'e>(element: &'e Element, found: &mut Vec<&'e Element>) {
    if matches!(element.kind, Kind::EachPage(_)) {
        found.push(element);
    }
    children(element).iter().for_each(|child| collect(child, found));
}

fn children(element: &Element) -> &[Element] {
    match &element.kind {
        Kind::Column(children) | Kind::Row(children) | Kind::Group(children) => children,
        _ => &[],
    }
}

/// The children that take room.
fn shown(children: &[Element]) -> impl Iterator<Item = &Element> {
    children.iter().filter(|child| child.style.place.is_none() && !matches!(child.kind, Kind::EachPage(_)))
}

fn gaps(style: &Style, children: &[Element]) -> f64 {
    style.gap * shown(children).count().saturating_sub(1) as f64
}

/// The space before the first child, and what is added between two of them.
fn justified(style: &Style, free: f64, count: usize) -> (f64, f64) {
    let free = free.max(0.0);
    match style.justify {
        Some(Justify::Center) => (free / 2.0, 0.0),
        Some(Justify::End) => (free, 0.0),
        Some(Justify::SpaceBetween) if count > 1 => (0.0, free / (count - 1) as f64),
        _ => (0.0, 0.0),
    }
}
