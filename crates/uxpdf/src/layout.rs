//! Puts elements onto pages.
//!
//! Everything flows from a position to a later one, on the same page or on one
//! after it. Pages are lists of things to draw, made when something reaches them.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;
use std::sync::Arc;

use crate::drawing::{Drawing, Paint, Seg, Shape, Stroke, changed};
use crate::font::Face;
use crate::image::Picture;
use crate::table::Plan;
use crate::text::{Look, Shaped};
use crate::view::{Align, Edges, Element, FieldKind, Figure, Fit, Justify, Kind, Letters, Part, Style, Words};
use crate::{Color, Error, Setup};

/// Less than anybody sees: sums of fractions are not exact.
pub(crate) const NEARLY: f64 = 0.01;

pub(crate) type Rgb = [f64; 3];

pub(crate) enum Mark {
    Box {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        radius: f64,
        fill: Option<Rgb>,
        line: Option<(f64, Rgb)>,
    },
    Line(Line),
    /// Its colors are known, and its places are those on the page.
    Shape(Shape),
    Picture {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        index: usize,
    },
    Link {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        address: String,
    },
    Field {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        name: String,
        value: String,
        kind: FieldKind,
        size: f64,
        inside: Vec<Mark>,
    },
    /// Everything up to the end is less visible, turned (degrees and the middle) or cut off.
    Begin {
        opacity: f64,
        turn: Option<(f64, f64, f64)>,
        clip: Option<Vec<Seg>>,
    },
    End,
}

pub(crate) struct Line {
    pub x: f64,
    pub y: f64,
    pub size: f64,
    pub color: Rgb,
    pub face: usize,
    /// Each with its letter, and how much further the next one stands than the font says, as a share of the size.
    pub glyphs: Vec<(u16, char, f64)>,
    /// It goes on in the line of the one before.
    pub joins: bool,
}

/// Something on a page, and the part of the document that it belongs to.
pub(crate) struct Drawn {
    pub node: usize,
    pub mark: Mark,
}

/// What stands there for the eye only, such as lines and page numbers.
pub(crate) const DECORATION: usize = usize::MAX;

/// A part of the document for programs that read it aloud.
pub(crate) struct Node {
    pub role: &'static str,
    pub parent: usize,
    pub alt: Option<String>,
    pub about: String,
}

/// An entry in the list of contents.
#[derive(Clone, PartialEq)]
pub(crate) struct Entry {
    pub level: u8,
    pub title: String,
    pub page: usize,
    pub y: f64,
    pub is_heading: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Spot {
    pub page: usize,
    pub y: f64,
}

#[derive(Clone, Copy)]
pub(crate) struct Area {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

type Key = (*const Element, u64);

pub(crate) struct Layout<'a> {
    pub setup: &'a Setup,
    pub pages: Vec<Vec<Drawn>>,
    pub faces: Vec<Arc<Face>>,
    pub pictures: Vec<(*const u8, usize, Picture)>,
    pub warnings: BTreeSet<String>,
    pub nodes: Vec<Node>,
    pub node: usize,
    pub outline: Vec<Entry>,
    pub anchors: BTreeMap<String, (usize, f64)>,
    /// The outline of the attempt before, for a list of contents.
    known: Vec<Entry>,
    has_contents: bool,
    in_columns: bool,
    /// Where the content of a page begins and ends. The bottom is infinite where
    /// nothing may move to another page.
    usual: (f64, f64),
    /// The same for the first pages, if they differ.
    areas: Vec<(f64, f64)>,
    // An element is measured more often than it is drawn.
    naturals: HashMap<*const Element, f64>,
    heights: HashMap<Key, f64>,
    texts: HashMap<Key, Rc<Shaped>>,
    pub plans: HashMap<Key, Rc<Plan>>,
    drawings: HashMap<*const Element, Rc<Drawing>>,
    made: HashMap<*const Element, Rc<Element>>,
}

impl<'a> Layout<'a> {
    pub fn new(setup: &'a Setup, view: &Element) -> Result<Self, Error> {
        let mut known = Vec::new();
        // A list of contents needs the pages, and can move them.
        for _ in 0..6 {
            let layout = Layout::attempt(setup, view, known.clone())?;
            if !layout.has_contents || layout.outline == known {
                return Ok(layout);
            }
            known = layout.outline;
        }
        Layout::attempt(setup, view, known)
    }

    fn attempt(setup: &'a Setup, view: &Element, known: Vec<Entry>) -> Result<Self, Error> {
        let margin = setup.margin;
        let mut layout = Layout {
            setup,
            pages: vec![Vec::new()],
            faces: Vec::new(),
            pictures: Vec::new(),
            warnings: BTreeSet::new(),
            nodes: vec![Node { role: "Document", parent: 0, alt: None, about: String::new() }],
            node: 0,
            outline: Vec::new(),
            anchors: BTreeMap::new(),
            known,
            has_contents: false,
            in_columns: false,
            usual: (margin.top, setup.size.1 - margin.bottom),
            areas: Vec::new(),
            naturals: HashMap::new(),
            heights: HashMap::new(),
            texts: HashMap::new(),
            plans: HashMap::new(),
            drawings: HashMap::new(),
            made: HashMap::new(),
        };
        let width = setup.size.0 - margin.left - margin.right;
        if width.is_nan() || width <= 0.0 || layout.usual.1.is_nan() || layout.usual.1 <= layout.usual.0 {
            return Err(Error::Layout("the margin leaves no room on the page".into()));
        }
        let theme = &setup.theme;
        let look = Rc::new(Look {
            size: theme.font_size,
            line: theme.line_height,
            bold: false,
            italic: false,
            underline: false,
            strike: false,
            spacing: 0.0,
            color: Color::TEXT,
            font: theme.font.clone(),
            align: Align::Start,
            raised: 0.0,
        });
        layout.flow(view, &look, margin.left, width, Spot { page: 0, y: margin.top }, 0.0)?;
        layout.each_page(view, &look)?;
        for page in &layout.pages {
            for drawn in page {
                if let Mark::Link { address, .. } = &drawn.mark
                    && let Some(name) = address.strip_prefix('#')
                    && !layout.anchors.contains_key(name)
                {
                    layout
                        .warnings
                        .insert(format!("a link goes to `#{name}`, but no element has `anchor: \"{name}\"`"));
                }
            }
        }
        Ok(layout)
    }

    pub fn seen(&self, color: Color) -> Rgb {
        color.seen(&self.setup.theme)
    }

    pub fn top(&self, page: usize) -> f64 {
        self.areas.get(page).unwrap_or(&self.usual).0
    }

    pub fn bottom(&self, page: usize) -> f64 {
        self.areas.get(page).unwrap_or(&self.usual).1
    }

    fn key(element: &Element, width: f64) -> Key {
        (std::ptr::from_ref(element), width.to_bits())
    }

    // --- How large something is ---

    pub fn face(&mut self, face: &Arc<Face>) -> usize {
        self.faces.iter().position(|known| Arc::ptr_eq(known, face)).unwrap_or_else(|| {
            self.faces.push(face.clone());
            self.faces.len() - 1
        })
    }

    /// The look of an element inside of another one.
    pub fn look(&self, element: &Element, around: &Rc<Look>) -> Rc<Look> {
        let theme = &self.setup.theme;
        let level = match &element.kind {
            Kind::Text(Words { level: Some(level), .. }) => *level,
            _ => return Rc::new(around.with(&element.style.letters)),
        };
        let heading = Letters {
            size: Some(theme.font_size * theme.heading_sizes[usize::from(level.clamp(1, 3)) - 1]),
            line: Some(1.2),
            bold: Some(true),
            color: Some(theme.heading_color),
            font: theme.heading_font.clone(),
            ..Letters::default()
        };
        Rc::new(around.with(&heading).with(&element.style.letters))
    }

    pub fn edges(&self, element: &Element, look: &Look) -> Edges {
        element.style.padding.unwrap_or(match &element.kind {
            Kind::Text(Words { level: Some(level), .. }) => {
                let top = if *level == 1 { 0.0 } else { look.size * 0.9 };
                Edges { top, bottom: look.size * 0.4, ..Edges::default() }
            }
            _ => Edges::default(),
        })
    }

    pub fn text(&mut self, element: &Element, words: &Words, look: &Rc<Look>, width: f64) -> Rc<Shaped> {
        let key = Self::key(element, width);
        if let Some(known) = self.texts.get(&key) {
            return known.clone();
        }
        let shaped = Rc::new(self.broken(words, look, width));
        self.texts.insert(key, shaped.clone());
        shaped
    }

    /// The width that something has when nothing limits it.
    pub fn natural_width(&mut self, element: &Element, around: &Rc<Look>) -> Result<f64, Error> {
        let style = &element.style;
        if let Some(width) = style.width {
            return Ok(width.max(0.0));
        }
        let key = std::ptr::from_ref(element);
        if let Some(known) = self.naturals.get(&key) {
            return Ok(*known);
        }
        let look = self.look(element, around);
        let inside = match &element.kind {
            Kind::Text(words) => {
                self.text(element, words, &look, f64::INFINITY).lines.iter().map(|line| line.width).fold(0.0, f64::max)
            }
            Kind::Image(file, _) => {
                let (width, height) = self.picture(file)?.1;
                style.height.map_or(width * 0.75, |shown| shown * width / height)
            }
            Kind::Figure(figure) => {
                let (width, height) = self.figure_size(element, figure)?;
                style
                    .height
                    .filter(|_| !matches!(figure, Figure::Bars(_) | Figure::Line(_)))
                    .map_or(width, |shown| shown * width / height)
            }
            Kind::Field { kind, .. } => {
                if *kind == FieldKind::Check {
                    12.0
                } else {
                    160.0
                }
            }
            Kind::Row(children) | Kind::TableRow(children, _) => {
                let mut sum = 0.0;
                for child in shown(children) {
                    sum += self.natural_width(child, &look)?;
                }
                sum + gaps(style, shown(children).count())
            }
            Kind::Column(children)
            | Kind::Group(children)
            | Kind::List { children, .. }
            | Kind::Columns(_, children) => {
                let mut widest: f64 = 0.0;
                for child in shown(children) {
                    widest = widest.max(self.natural_width(child, &look)?);
                }
                match &element.kind {
                    Kind::Columns(count, _) => widest * *count as f64 + gaps(style, *count),
                    Kind::List { .. } => widest + self.markers(element, &look).1,
                    _ => widest,
                }
            }
            Kind::Table { .. } => self.column_widths(element, &look)?.iter().sum(),
            Kind::Contents(_) => 300.0,
            Kind::PageBreak | Kind::EachPage { .. } => 0.0,
        };
        let edges = self.edges(element, &look);
        let mut width = inside + edges.left + edges.right;
        if let Some(most) = style.max_width {
            width = width.min(most);
        }
        self.naturals.insert(key, width);
        Ok(width)
    }

    /// The height at a width, if there was one endless page.
    pub fn height(&mut self, element: &Element, around: &Rc<Look>, width: f64) -> Result<f64, Error> {
        let style = &element.style;
        if let Some(height) = style.height {
            return Ok(height.max(0.0));
        }
        let key = Self::key(element, width);
        if let Some(known) = self.heights.get(&key) {
            return Ok(*known);
        }
        let look = self.look(element, around);
        let edges = self.edges(element, &look);
        let inner = (width - edges.left - edges.right).max(0.0);
        let inside = match &element.kind {
            Kind::Text(words) => self.text(element, words, &look, inner).lines.iter().map(|line| line.height).sum(),
            Kind::Image(file, _) => {
                let (width, height) = self.picture(file)?.1;
                inner * height / width
            }
            Kind::Figure(figure) => {
                let (width, height) = self.figure_size(element, figure)?;
                if matches!(figure, Figure::Bars(_) | Figure::Line(_)) { height } else { inner * height / width }
            }
            Kind::Field { kind, .. } => match kind {
                FieldKind::Line => look.size * 1.9,
                FieldKind::Lines => 64.0,
                FieldKind::Check => 12.0,
            },
            Kind::Row(children) => {
                let rows = self.rows(children, style, &look, inner)?;
                let mut sum = gaps(style, rows.len());
                for row in rows {
                    let mut highest: f64 = 0.0;
                    for (child, width) in row.iter().zip(self.widths(&row, style, &look, inner)?) {
                        highest = highest.max(self.height(child, &look, width)?);
                    }
                    sum += highest;
                }
                sum
            }
            Kind::Column(children) | Kind::Group(children) => self.column_height(children, style, &look, inner)?,
            Kind::Columns(count, children) => {
                let count = *count as f64;
                let one = ((inner - style.gap * (count - 1.0)) / count).max(1.0);
                self.column_height(children, &Style::default(), &look, one)? / count
            }
            Kind::List { children, .. } => {
                let indent = self.markers(element, &look).1;
                self.column_height(children, style, &look, (inner - indent).max(1.0))?
            }
            Kind::Table { .. } => self.plan(element, &look, inner)?.rows.iter().map(|row| row.height).sum(),
            Kind::Contents(level) => {
                let made = self.contents(element, *level);
                self.height(&made, &look, inner)?
            }
            Kind::TableRow(..) | Kind::PageBreak | Kind::EachPage { .. } => 0.0,
        };
        let height = (inside + edges.top + edges.bottom).max(style.min_height);
        self.heights.insert(key, height);
        Ok(height)
    }

    fn column_height(
        &mut self,
        children: &[Element],
        style: &Style,
        look: &Rc<Look>,
        inner: f64,
    ) -> Result<f64, Error> {
        let mut sum = gaps(style, shown(children).count());
        for child in shown(children) {
            let width = self.across(child, style.align, look, inner)?;
            sum += self.height(child, look, width)?;
        }
        Ok(sum)
    }

    /// The least that has to fit on a page before something may begin there.
    pub fn beginning(&mut self, element: &Element, around: &Rc<Look>, width: f64) -> Result<f64, Error> {
        let style = &element.style;
        let is_whole = style.keep_together
            || style.height.is_some()
            || style.rotate != 0.0
            || matches!(element.kind, Kind::Image(..) | Kind::Figure(_) | Kind::Field { .. })
            || matches!(element.kind, Kind::Row(_) if !style.wrap);
        if is_whole {
            return self.height(element, around, width);
        }
        let look = self.look(element, around);
        let edges = self.edges(element, &look);
        let inner = (width - edges.left - edges.right).max(0.0);
        let inside = match &element.kind {
            Kind::Text(words) => {
                let text = self.text(element, words, &look, inner);
                // One line of several never stands alone.
                let least = if text.lines.len() <= 3 { 3 } else { 2 };
                text.lines.iter().take(least).map(|line| line.height).sum()
            }
            Kind::Column(children) | Kind::Group(children) | Kind::List { children, .. } => {
                let indent =
                    if matches!(element.kind, Kind::List { .. }) { self.markers(element, &look).1 } else { 0.0 };
                match shown(children).next() {
                    Some(first) => {
                        let width = self.across(first, style.align, &look, (inner - indent).max(1.0))?;
                        self.beginning(first, &look, width)?
                    }
                    None => 0.0,
                }
            }
            Kind::Row(children) => {
                let mut highest: f64 = 0.0;
                for child in self.rows(children, style, &look, inner)?.first().into_iter().flatten() {
                    let width = self.natural_width(child, &look)?.min(inner);
                    highest = highest.max(self.height(child, &look, width)?);
                }
                highest
            }
            Kind::Table { .. } => {
                let plan = self.plan(element, &look, inner)?;
                plan.rows[..plan.first_block()].iter().map(|row| row.height).sum()
            }
            Kind::Columns(..) => look.size * look.line * 2.0,
            _ => 0.0,
        };
        Ok(inside + edges.top)
    }

    /// The width of a child in a column.
    pub fn across(&mut self, child: &Element, align: Option<Align>, look: &Rc<Look>, inner: f64) -> Result<f64, Error> {
        let has_own = matches!(child.kind, Kind::Image(..) | Kind::Field { .. })
            || matches!(&child.kind, Kind::Figure(figure) if !matches!(figure, Figure::Line(_)));
        let is_free = has_own || align.is_some_and(|align| align != Align::Stretch);
        if child.style.width.is_none() && !is_free {
            return Ok(child.style.max_width.map_or(inner, |most| most.min(inner)));
        }
        Ok(self.natural_width(child, look)?.min(inner))
    }

    /// The children of a row, in as many rows as they need if it wraps.
    fn rows<'e>(
        &mut self,
        children: &'e [Element],
        style: &Style,
        look: &Rc<Look>,
        inner: f64,
    ) -> Result<Vec<Vec<&'e Element>>, Error> {
        let mut rows: Vec<Vec<&Element>> = vec![Vec::new()];
        let mut used = 0.0;
        for child in shown(children) {
            let width = if style.wrap { self.natural_width(child, look)? } else { 0.0 };
            let row = rows.last_mut().expect("there is always one");
            if style.wrap && !row.is_empty() && used + style.gap + width > inner + NEARLY {
                rows.push(vec![child]);
                used = width;
                continue;
            }
            used += width + if row.is_empty() { 0.0 } else { style.gap };
            row.push(child);
        }
        Ok(rows)
    }

    /// The widths of the children of a row.
    fn widths(&mut self, children: &[&Element], style: &Style, look: &Rc<Look>, inner: f64) -> Result<Vec<f64>, Error> {
        let room = (inner - gaps(style, children.len())).max(0.0);
        let mut widths = Vec::new();
        let (mut fixed, mut own, mut shares) = (0.0, 0.0, 0.0);
        for child in children {
            let is_growing = child.style.grow > 0.0 && child.style.width.is_none();
            let width = if is_growing { 0.0 } else { self.natural_width(child, look)? };
            widths.push(width);
            shares += if is_growing { child.style.grow } else { 0.0 };
            *(if child.style.width.is_some() { &mut fixed } else { &mut own }) += width;
        }
        // Too much: what has no width of its own gets narrower.
        let shrink = if fixed + own > room + NEARLY && own > 0.0 { ((room - fixed) / own).max(0.0) } else { 1.0 };
        let free = (room - fixed - own * shrink).max(0.0);
        for (child, width) in children.iter().zip(&mut widths) {
            if child.style.width.is_none() {
                *width = *width * shrink + if shares > 0.0 { free * child.style.grow / shares } else { 0.0 };
            }
        }
        Ok(widths)
    }

    /// The signs before the points of a list, and the room for them.
    fn markers(&mut self, element: &Element, look: &Rc<Look>) -> (Vec<Rc<Shaped>>, f64) {
        let Kind::List { children, numbered, start, marker } = &element.kind else { return (Vec::new(), 0.0) };
        let mut widest: f64 = 0.0;
        let signs: Vec<Rc<Shaped>> = (0..shown(children).count())
            .map(|index| {
                let text = match marker {
                    _ if *numbered => format!("{}.", start + index),
                    Some(marker) => marker.clone(),
                    None => "•".into(),
                };
                let words = Words { parts: vec![Part { text, ..Part::default() }], ..Words::default() };
                let sign = self.broken(&words, look, f64::INFINITY);
                widest = widest.max(sign.lines[0].width);
                Rc::new(sign)
            })
            .collect();
        (signs, widest + look.size * 0.6)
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
        Ok((index, self.pictures[index].2.size()))
    }

    fn figure_size(&mut self, element: &Element, figure: &Figure) -> Result<(f64, f64), Error> {
        if matches!(figure, Figure::Line(_)) {
            return Ok((240.0, 140.0));
        }
        let drawing = self.drawing(element, figure)?;
        Ok((drawing.width, drawing.height))
    }

    fn drawing(&mut self, element: &Element, figure: &Figure) -> Result<Rc<Drawing>, Error> {
        let key = std::ptr::from_ref(element);
        if let Some(known) = self.drawings.get(&key) {
            return Ok(known.clone());
        }
        let area = |shapes: Vec<(f64, f64, f64, f64)>, width: f64, height: f64| {
            let path =
                shapes.into_iter().flat_map(|(x, y, w, h)| crate::drawing::rectangle(x, y, w, h, 0.0, 0.0)).collect();
            let shape = Shape { path, fill: Some(Paint::Current), even_odd: false, stroke: None, opacity: 1.0 };
            Drawing { width, height, shapes: vec![shape], ..Drawing::default() }
        };
        let drawing = match figure {
            Figure::Svg(source) => Drawing::svg(source)?,
            Figure::Qr(data) => {
                let rows =
                    crate::codes::qr(data).ok_or_else(|| Error::Image("a QR code takes at most 2331 bytes".into()))?;
                let size = rows.len() as f64;
                let mut squares = Vec::new();
                for (y, row) in rows.iter().enumerate() {
                    let mut x = 0;
                    for run in row.chunk_by(|a, b| a == b) {
                        if run[0] {
                            squares.push((x as f64, y as f64, run.len() as f64, 1.0));
                        }
                        x += run.len();
                    }
                }
                // Three points for each square, so that phones read it from paper.
                let mut drawing = area(squares, size, size);
                let scale = 80.0 / size;
                drawing.shapes[0].path = changed(&drawing.shapes[0].path, [scale, 0.0, 0.0, scale, 0.0, 0.0]);
                (drawing.width, drawing.height) = (80.0, 80.0);
                drawing
            }
            Figure::Bars(text) => {
                let widths = crate::codes::code_128(text).ok_or_else(|| {
                    Error::Image(format!("a bar code takes letters and signs of ASCII, not `{text}`"))
                })?;
                let mut x = 0;
                let mut bars = Vec::new();
                for (index, width) in widths.iter().enumerate() {
                    if index % 2 == 0 {
                        bars.push((x as f64, 0.0, *width as f64, 40.0));
                    }
                    x += width;
                }
                area(bars, x as f64, 40.0)
            }
            Figure::Line(_) => Drawing::default(),
        };
        self.warnings.extend(drawing.warnings.iter().cloned());
        let drawing = Rc::new(drawing);
        self.drawings.insert(key, drawing.clone());
        Ok(drawing)
    }

    /// The list of contents, from what the attempt before found.
    fn contents(&mut self, element: &Element, level: u8) -> Rc<Element> {
        self.has_contents = true;
        let key = std::ptr::from_ref(element);
        if let Some(known) = self.made.get(&key) {
            return known.clone();
        }
        let word = |text: String| {
            Element::new(Kind::Text(Words { parts: vec![Part { text, ..Part::default() }], ..Words::default() }))
        };
        let mut rows = Vec::new();
        for (index, entry) in self.known.iter().filter(|entry| entry.is_heading).enumerate() {
            if entry.level > level {
                continue;
            }
            let mut title = word(entry.title.clone());
            title.style.grow = 1.0;
            title.style.padding = Some(Edges { left: f64::from(entry.level - 1) * 14.0, ..Edges::default() });
            title.style.letters.bold = (entry.level == 1).then_some(true);
            let page = word((entry.page + 1).to_string());
            let mut row = Element::new(Kind::Row(vec![title, page]));
            row.style.gap = 12.0;
            row.style.link = Some(heading_link(index));
            rows.push(row);
        }
        let mut list = Element::new(Kind::Column(rows));
        list.style.gap = 4.0;
        let list = Rc::new(list);
        self.made.insert(key, list.clone());
        list
    }

    // --- Where it goes ---

    pub fn draw(&mut self, page: usize, node: usize, mark: Mark) {
        while self.pages.len() <= page {
            self.pages.push(Vec::new());
        }
        self.pages[page].push(Drawn { node, mark });
    }

    pub fn next_page(&self, at: Spot) -> Spot {
        Spot { page: at.page + 1, y: self.top(at.page + 1) }
    }

    pub fn is_fresh(&self, at: Spot) -> bool {
        at.y <= self.top(at.page) + NEARLY
    }

    /// Begins a part of the document. The one around comes back, for later.
    pub fn part(&mut self, role: &'static str) -> usize {
        let around = self.node;
        if around != DECORATION {
            self.nodes.push(Node { role, parent: around, alt: None, about: String::new() });
            self.node = self.nodes.len() - 1;
        }
        around
    }

    /// Runs something on one page that has no end.
    pub fn endless<R>(&mut self, run: impl FnOnce(&mut Self) -> R) -> R {
        let top = self.usual.0;
        let usual = std::mem::replace(&mut self.usual, (top, f64::INFINITY));
        let areas = std::mem::take(&mut self.areas);
        let result = run(self);
        (self.usual, self.areas) = (usual, areas);
        result
    }

    /// Puts an element at a place and gives the place after it. `least` is the
    /// height that it fills when it has less in it.
    pub fn flow(
        &mut self,
        element: &Element,
        around: &Rc<Look>,
        x: f64,
        width: f64,
        at: Spot,
        least: f64,
    ) -> Result<Spot, Error> {
        let style = &element.style;
        match &element.kind {
            Kind::PageBreak if !self.is_fresh(at) => return Ok(self.next_page(at)),
            Kind::PageBreak | Kind::EachPage { .. } => return Ok(at),
            _ => {}
        }
        if self.pages.len() > 50_000 {
            return Err(Error::Layout("it has more than 50,000 pages".into()));
        }
        let mut at = at;
        let least = least.max(style.min_height);
        let needs = self.beginning(element, around, width)?.max(if style.keep_together { least } else { 0.0 });
        let room = self.bottom(at.page + 1) - self.top(at.page + 1);
        let fits_nowhere = needs > room + NEARLY;
        if at.y + needs > self.bottom(at.page) + NEARLY && !self.is_fresh(at) && !fits_nowhere {
            at = self.next_page(at);
        }
        if fits_nowhere && matches!(element.kind, Kind::Image(..) | Kind::Figure(_)) {
            self.warnings.insert("a picture is higher than a page".into());
        }
        if self.node != DECORATION {
            if let Some(name) = &style.anchor {
                self.anchors.insert(name.clone(), (at.page, at.y));
            }
            if let Some(title) = &style.bookmark {
                self.outline.push(Entry { level: 1, title: title.clone(), page: at.page, y: at.y, is_heading: false });
            }
        }
        // What is behind the children has to be drawn before them.
        let before: Vec<usize> = self.pages.iter().map(Vec::len).collect();
        let end = if style.rotate != 0.0 {
            self.endless(|layout| layout.inside(element, around, x, width, at, least, false))?
        } else {
            self.inside(element, around, x, width, at, least, fits_nowhere)?
        };
        self.backdrop(style, x, width, at, end, &before);
        for child in element.children().iter().filter(|child| child.style.place.is_some()) {
            let look = self.look(element, around);
            self.placed(child, &look, Area { x, y: at.y, width, height: 0.0 }, at, end)?;
        }
        if style.opacity < 1.0 || style.rotate != 0.0 || style.clip {
            for page in at.page..=end.page {
                let y = if page == at.page { at.y } else { self.top(page) };
                let bottom = if page == end.page { end.y } else { self.bottom(page) };
                let turn = (style.rotate != 0.0).then_some((style.rotate, x + width / 2.0, (at.y + end.y) / 2.0));
                let radius = style.corner_radius;
                let clip = style.clip.then(|| crate::drawing::rectangle(x, y, width, bottom - y, radius, radius));
                self.draw(page, DECORATION, Mark::End);
                let begin = Mark::Begin { opacity: style.opacity, turn, clip };
                self.pages[page]
                    .insert(before.get(page).copied().unwrap_or(0), Drawn { node: DECORATION, mark: begin });
            }
        }
        Ok(end)
    }

    #[allow(clippy::too_many_arguments)]
    fn inside(
        &mut self,
        element: &Element,
        around: &Rc<Look>,
        x: f64,
        width: f64,
        at: Spot,
        least: f64,
        splits: bool,
    ) -> Result<Spot, Error> {
        let style = &element.style;
        let look = self.look(element, around);
        let edges = self.edges(element, &look);
        let area = Area {
            x: x + edges.left,
            y: at.y + edges.top,
            width: (width - edges.left - edges.right).max(0.0),
            height: (style.height.unwrap_or(least).max(least) - edges.top - edges.bottom).max(0.0),
        };
        let from = Spot { page: at.page, y: area.y };
        let mut end = match &element.kind {
            Kind::Text(words) => self.draw_text(element, words, &look, area, from)?,
            Kind::Image(file, fit) => {
                let (index, size) = self.picture(file)?;
                let height = self.height(element, around, width)? - edges.top - edges.bottom;
                self.draw_picture(style, *fit, index, size, Area { height, ..area }, at.page);
                Spot { page: at.page, y: area.y + height }
            }
            Kind::Figure(figure) => {
                let height = (self.height(element, around, width)? - edges.top - edges.bottom).max(0.0);
                self.draw_figure(element, figure, &look, Area { height, ..area }, at.page)?;
                Spot { page: at.page, y: area.y + height }
            }
            Kind::Field { name, value, kind } => {
                let height = self.height(element, around, width)? - edges.top - edges.bottom;
                self.draw_field(style, (name, value, *kind), &look, Area { height, ..area }, at.page);
                Spot { page: at.page, y: area.y + height }
            }
            Kind::Row(children) => self.row(children, style, &look, area, from, splits)?,
            Kind::Column(children) | Kind::Group(children) => self.column(children, style, &look, area, from)?,
            Kind::Columns(count, children) => self.columns(*count, children, style, &look, area, from)?,
            Kind::List { children, .. } => self.list(element, children, style, &look, area, from)?,
            Kind::Table { .. } => self.table(element, &look, area, from)?,
            Kind::Contents(level) => {
                let made = self.contents(element, *level);
                self.flow(&made, &look, area.x, area.width, from, 0.0)?
            }
            Kind::TableRow(..) => {
                self.warnings.insert("a `TableRow` stands outside of a `Table`".into());
                from
            }
            Kind::PageBreak | Kind::EachPage { .. } => from,
        };
        end.y = if end.y > self.bottom(end.page) { end.y } else { (end.y + edges.bottom).min(self.bottom(end.page)) };
        if let Some(height) = style.height {
            end = Spot { page: at.page, y: at.y + height };
        } else if end.page == at.page {
            end.y = end.y.max(at.y + least);
        }
        Ok(end)
    }

    /// The background, the line around and the link, on each page the element is on.
    fn backdrop(&mut self, style: &Style, x: f64, width: f64, at: Spot, end: Spot, before: &[usize]) {
        let line = (style.border > 0.0).then(|| (style.border, self.seen(style.border_color.unwrap_or(Color::LINE))));
        let fill = style.background.map(|color| self.seen(color));
        for page in at.page..=end.page {
            let y = if page == at.page { at.y } else { self.top(page) };
            let height = if page == end.page { end.y } else { self.bottom(page) } - y;
            if height <= 0.0 {
                continue;
            }
            if fill.is_some() || line.is_some() {
                while self.pages.len() <= page {
                    self.pages.push(Vec::new());
                }
                let mark = Mark::Box { x, y, width, height, radius: style.corner_radius, fill, line };
                self.pages[page].insert(before.get(page).copied().unwrap_or(0), Drawn { node: DECORATION, mark });
            }
            if let Some(address) = &style.link {
                self.draw(page, self.node, Mark::Link { x, y, width, height, address: address.clone() });
            }
        }
    }

    fn draw_text(
        &mut self,
        element: &Element,
        words: &Words,
        look: &Rc<Look>,
        area: Area,
        mut at: Spot,
    ) -> Result<Spot, Error> {
        let text = self.text(element, words, look, area.width);
        let role = match words.level {
            None => "P",
            Some(1) => "H1",
            Some(2) => "H2",
            Some(3) => "H3",
            Some(4) => "H4",
            Some(5) => "H5",
            Some(_) => "H6",
        };
        if let Some(level) = words.level
            && self.node != DECORATION
        {
            let title: String = words.parts.iter().map(|part| part.text.as_str()).collect();
            let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
            let index = self.outline.iter().filter(|entry| entry.is_heading).count();
            self.anchors.insert(heading_link(index)[1..].into(), (at.page, at.y));
            self.outline.push(Entry { level, title, page: at.page, y: at.y, is_heading: true });
        }
        let around = self.part(role);
        let lines = &text.lines;
        let mut index = 0;
        while index < lines.len() {
            let room = self.bottom(at.page) - at.y;
            let (mut fit, mut used) = (0, 0.0);
            while index + fit < lines.len() && used + lines[index + fit].height <= room + NEARLY {
                used += lines[index + fit].height;
                fit += 1;
            }
            let left = lines.len() - index;
            let is_fresh = self.is_fresh(at);
            if fit < left {
                // Neither the first nor the last line of a paragraph stands alone on a page.
                if left - fit == 1 && fit >= 2 {
                    fit -= if fit > 2 {
                        1
                    } else if is_fresh {
                        0
                    } else {
                        2
                    };
                }
                if index == 0 && fit == 1 && !is_fresh {
                    fit = 0;
                }
                if fit == 0 && !is_fresh {
                    at = self.next_page(at);
                    continue;
                }
                fit = fit.max(1);
            }
            for line in &lines[index..index + fit] {
                self.draw_line(&text, line, area, at);
                at.y += line.height;
            }
            index += fit;
            if index < lines.len() {
                at = self.next_page(at);
            }
        }
        self.node = around;
        Ok(at)
    }

    pub fn draw_line(&mut self, text: &Shaped, line: &crate::text::TextLine, area: Area, at: Spot) {
        let free = area.width - line.width;
        let look = line.glyphs.first().map_or(&text.parts[0].0, |glyph| &text.parts[glyph.part].0);
        let spaces = line.glyphs.iter().filter(|glyph| glyph.letter == ' ').count();
        let more = if look.align == Align::Stretch && !line.is_last && spaces > 0 { free / spaces as f64 } else { 0.0 };
        let mut x = area.x
            + match look.align {
                Align::Center => free / 2.0,
                Align::End => free,
                _ => 0.0,
            };
        let mut joins = false;
        for run in line.glyphs.chunk_by(|a, b| (a.part, a.face) == (b.part, b.face)) {
            let (look, link) = &text.parts[run[0].part];
            let mut width = 0.0;
            let glyphs = run
                .iter()
                .map(|glyph| {
                    let step = glyph.width + if glyph.letter == ' ' { more } else { 0.0 };
                    width += step;
                    (glyph.id, glyph.letter, step / look.size - glyph.own)
                })
                .collect();
            let color = self.seen(look.color);
            let base = at.y + line.base;
            let around = if link.is_some() { self.part("Link") } else { self.node };
            let mark = Line { x, y: base - look.raised, size: look.size, color, face: run[0].face, glyphs, joins };
            self.draw(at.page, self.node, Mark::Line(mark));
            if let Some(address) = link {
                let mark = Mark::Link { x, y: at.y, width, height: line.height, address: address.clone() };
                self.draw(at.page, self.node, mark);
            }
            self.node = around;
            for (is_there, place) in [(look.underline, 0.13), (look.strike, -0.27)] {
                if is_there {
                    let (y, height) = (base + place * look.size, look.size * 0.06);
                    let mark = Mark::Box { x, y, width, height, radius: 0.0, fill: Some(color), line: None };
                    self.draw(at.page, DECORATION, mark);
                }
            }
            x += width;
            joins = true;
        }
    }

    /// A part for something to look at. Without words for it, it is decoration.
    fn seen_part(&mut self, style: &Style) -> usize {
        let around = self.node;
        match &style.alt {
            Some(alt) => {
                self.part("Figure");
                if self.node != DECORATION {
                    self.nodes[self.node].alt = Some(alt.clone());
                }
            }
            None => self.node = DECORATION,
        }
        around
    }

    fn draw_picture(&mut self, style: &Style, fit: Fit, index: usize, size: (f64, f64), area: Area, page: usize) {
        let Area { x, y, width, height } = area;
        let (one, two) = (width / size.0, height / size.1);
        let scale = match fit {
            Fit::Fill => (one, two),
            Fit::Contain => (one.min(two), one.min(two)),
            Fit::Cover => (one.max(two), one.max(two)),
        };
        let (shown_width, shown_height) = (size.0 * scale.0, size.1 * scale.1);
        let left = x + (width - shown_width) / 2.0;
        let top = y + (height - shown_height) / 2.0;
        let is_cut = style.corner_radius > 0.0 || shown_width > width + NEARLY || shown_height > height + NEARLY;
        if is_cut {
            let radius = style.corner_radius;
            let clip = if fit == Fit::Contain {
                crate::drawing::rectangle(left, top, shown_width, shown_height, radius, radius)
            } else {
                crate::drawing::rectangle(x, y, width, height, radius, radius)
            };
            self.draw(page, DECORATION, Mark::Begin { opacity: 1.0, turn: None, clip: Some(clip) });
        }
        let around = self.seen_part(style);
        let mark = Mark::Picture { x: left, y: top, width: shown_width, height: shown_height, index };
        self.draw(page, self.node, mark);
        self.node = around;
        if is_cut {
            self.draw(page, DECORATION, Mark::End);
        }
    }

    fn draw_figure(
        &mut self,
        element: &Element,
        figure: &Figure,
        look: &Rc<Look>,
        area: Area,
        page: usize,
    ) -> Result<(), Error> {
        let current = self.seen(look.color);
        let around = self.seen_part(&element.style);
        if let Figure::Line(values) = figure {
            let place = |index: usize, value: f64| {
                let across = if values.len() > 1 { index as f64 / (values.len() - 1) as f64 } else { 0.5 };
                (area.x + across * area.width, area.y + 2.0 + (1.0 - value) * (area.height - 4.0))
            };
            let mut path: Vec<Seg> = Vec::new();
            for (index, value) in values.iter().enumerate() {
                let (x, y) = place(index, *value);
                path.push(if index == 0 { Seg::Move(x, y) } else { Seg::Line(x, y) });
            }
            if values.len() > 1 {
                let bottom = area.y + area.height;
                let mut below = path.clone();
                below.extend([Seg::Line(area.x + area.width, bottom), Seg::Line(area.x, bottom), Seg::Close]);
                let fill = Some(Paint::Fixed(current));
                self.draw(
                    page,
                    self.node,
                    Mark::Shape(Shape { path: below, fill, even_odd: false, stroke: None, opacity: 0.1 }),
                );
            }
            let stroke = Stroke { paint: Paint::Fixed(current), width: 1.8, cap: 1, join: 1, dash: Vec::new() };
            self.draw(
                page,
                self.node,
                Mark::Shape(Shape { path, fill: None, even_odd: false, stroke: Some(stroke), opacity: 1.0 }),
            );
            self.node = around;
            return Ok(());
        }
        let drawing = self.drawing(element, figure)?;
        let (one, two) = (area.width / drawing.width, area.height / drawing.height);
        // Bars can have any height, everything else keeps its shape.
        let scale = if matches!(figure, Figure::Bars(_)) { (one, two) } else { (one.min(two), one.min(two)) };
        let left = area.x + (area.width - drawing.width * scale.0) / 2.0;
        let top = area.y + (area.height - drawing.height * scale.1) / 2.0;
        let matrix = [scale.0, 0.0, 0.0, scale.1, left, top];
        let fixed = |paint: Paint| Paint::Fixed(if let Paint::Fixed(color) = paint { color } else { current });
        for shape in &drawing.shapes {
            let stroke = shape.stroke.as_ref().map(|stroke| Stroke {
                paint: fixed(stroke.paint),
                width: stroke.width * scale.0,
                dash: stroke.dash.iter().map(|dash| dash * scale.0).collect(),
                ..stroke.clone()
            });
            let shape =
                Shape { path: changed(&shape.path, matrix), fill: shape.fill.map(fixed), stroke, ..shape.clone() };
            self.draw(page, self.node, Mark::Shape(shape));
        }
        for label in &drawing.labels {
            let letters = Letters {
                size: Some(label.size * scale.0),
                bold: Some(label.bold),
                line: Some(1.0),
                align: Some(Align::Start),
                ..Letters::default()
            };
            let color = match label.paint {
                Paint::Fixed([red, green, blue]) => {
                    Color::rgb((red * 255.0) as u8, (green * 255.0) as u8, (blue * 255.0) as u8)
                }
                Paint::Current => look.color,
            };
            let look = Rc::new(look.with(&Letters { color: Some(color), ..letters }));
            let words = Words { parts: vec![Part { text: label.text.clone(), ..Part::default() }], ..Words::default() };
            let text = self.broken(&words, &look, f64::INFINITY);
            let line = &text.lines[0];
            let (x, y) = (left + label.x * scale.0, top + label.y * scale.1);
            let turn = (label.turn != 0.0).then_some((label.turn, x, y));
            if turn.is_some() {
                self.draw(page, DECORATION, Mark::Begin { opacity: 1.0, turn, clip: None });
            }
            let place = Area { x: x - line.width * label.anchor, y: 0.0, width: line.width, height: 0.0 };
            self.draw_line(&text, line, place, Spot { page, y: y - line.base });
            if turn.is_some() {
                self.draw(page, DECORATION, Mark::End);
            }
        }
        self.node = around;
        Ok(())
    }

    fn draw_field(
        &mut self,
        style: &Style,
        field: (&String, &String, FieldKind),
        look: &Rc<Look>,
        area: Area,
        page: usize,
    ) {
        let (name, value, kind) = field;
        let Area { x, y, width, height } = area;
        if style.border == 0.0 && style.background.is_none() {
            let line = Some((0.75, self.seen(Color::MUTED.tint(0.6))));
            self.draw(page, DECORATION, Mark::Box { x, y, width, height, radius: 2.0, fill: None, line });
        }
        let mut inside = Vec::new();
        if kind == FieldKind::Check {
            let tick = [Seg::Move(0.22, 0.52), Seg::Line(0.43, 0.74), Seg::Line(0.8, 0.27)];
            let paint = Paint::Fixed(self.seen(look.color));
            let stroke = Stroke { paint, width: height * 0.13, cap: 1, join: 1, dash: Vec::new() };
            let path = changed(&tick, [width, 0.0, 0.0, height, 0.0, 0.0]);
            inside.push(Mark::Shape(Shape { path, fill: None, even_odd: false, stroke: Some(stroke), opacity: 1.0 }));
        } else if !value.is_empty() {
            let words = Words { parts: vec![Part { text: value.clone(), ..Part::default() }], ..Words::default() };
            let text = self.broken(&words, look, (width - 8.0).max(1.0));
            let lines = if kind == FieldKind::Lines { &text.lines[..] } else { &text.lines[..1] };
            let mut at = if kind == FieldKind::Lines { 4.0 } else { (height - lines[0].height) / 2.0 };
            // They are drawn in the field, not on the page.
            let pages = std::mem::replace(&mut self.pages, vec![Vec::new()]);
            for line in lines {
                let place = Area { x: 4.0, y: 0.0, width: width - 8.0, height: 0.0 };
                self.draw_line(&text, line, place, Spot { page: 0, y: at });
                at += line.height;
            }
            let drawn = std::mem::replace(&mut self.pages, pages);
            inside.extend(drawn.into_iter().flatten().map(|drawn| drawn.mark));
        }
        let around = self.part("Form");
        if self.node != DECORATION {
            self.nodes[self.node].alt = Some(style.alt.clone().unwrap_or_else(|| name.clone()));
        }
        let mark = Mark::Field {
            x,
            y,
            width,
            height,
            name: name.clone(),
            value: value.clone(),
            kind,
            size: look.size,
            inside,
        };
        self.draw(page, self.node, mark);
        self.node = around;
    }

    fn row(
        &mut self,
        children: &[Element],
        style: &Style,
        look: &Rc<Look>,
        area: Area,
        mut at: Spot,
        splits: bool,
    ) -> Result<Spot, Error> {
        let rows = self.rows(children, style, look, area.width)?;
        let count = rows.len();
        for (index, row) in rows.iter().enumerate() {
            let widths = self.widths(row, style, look, area.width)?;
            let mut heights = Vec::new();
            for (child, width) in row.iter().zip(&widths) {
                heights.push(self.height(child, look, *width)?);
            }
            let least = if count == 1 { area.height } else { 0.0 };
            let highest = heights.iter().copied().fold(least, f64::max);
            if index > 0 {
                at.y += style.gap;
                if at.y + highest > self.bottom(at.page) + NEARLY && !self.is_fresh(at) {
                    at = self.next_page(at);
                }
            }
            let free = area.width - widths.iter().sum::<f64>() - gaps(style, row.len());
            let (mut x, between) = justified(style, free, row.len());
            x += area.x;
            let mut end = Spot { page: at.page, y: at.y + if splits { 0.0 } else { highest } };
            for ((child, width), height) in row.iter().zip(widths).zip(heights) {
                // A row that is higher than a page goes on in each of its columns.
                let (down, least) = match style.align {
                    _ if splits => (0.0, 0.0),
                    Some(Align::Center) => ((highest - height) / 2.0, 0.0),
                    Some(Align::End) => (highest - height, 0.0),
                    Some(Align::Stretch) => (0.0, highest),
                    _ => (0.0, 0.0),
                };
                let place = moved(child, x, Spot { page: at.page, y: at.y + down });
                let done = self.flow(child, look, place.0, width, place.1, least)?;
                if splits && (done.page, done.y) > (end.page, end.y) {
                    end = done;
                }
                x += width + style.gap + between;
            }
            at = end;
        }
        Ok(at)
    }

    fn column(
        &mut self,
        children: &[Element],
        style: &Style,
        look: &Rc<Look>,
        area: Area,
        mut at: Spot,
    ) -> Result<Spot, Error> {
        // Only a height leaves room to share.
        let mut free = 0.0;
        let shares: f64 = shown(children).map(|child| child.style.grow).sum();
        if area.height > 0.0 {
            free = area.height - self.column_height(children, style, look, area.width)?;
        }
        let free = free.max(0.0);
        let rest = if shares > 0.0 { 0.0 } else { free };
        let children: Vec<&Element> = shown(children).collect();
        let (down, between) = justified(style, rest, children.len());
        at.y += down;
        let mut is_first = true;
        for (index, child) in children.iter().enumerate() {
            if !is_first && !self.is_fresh(at) {
                at.y += style.gap + between;
            }
            is_first = matches!(child.kind, Kind::PageBreak) && is_first;
            let width = self.across(child, style.align, look, area.width)?;
            if child.style.keep_with_next
                && !self.is_fresh(at)
                && self.needs(&children[index..], style, look, area.width, at)?
            {
                at = self.next_page(at);
            }
            let right = match style.align {
                Some(Align::Center) => (area.width - width) / 2.0,
                Some(Align::End) => area.width - width,
                _ => 0.0,
            };
            let least = if shares > 0.0 && child.style.grow > 0.0 {
                self.height(child, look, width)? + free * child.style.grow / shares
            } else {
                0.0
            };
            let (x, place) = moved(child, area.x + right, at);
            let end = self.flow(child, look, x, width, place, least)?;
            let back = if end.page == at.page { child.style.offset.1 } else { 0.0 };
            at = Spot { page: end.page, y: end.y - back };
        }
        Ok(at)
    }

    /// Whether these have to move to the next page, since the first stays with the
    /// one after it.
    fn needs(
        &mut self,
        children: &[&Element],
        style: &Style,
        look: &Rc<Look>,
        inner: f64,
        at: Spot,
    ) -> Result<bool, Error> {
        let mut needs = 0.0;
        for (index, child) in children.iter().enumerate() {
            let width = self.across(child, style.align, look, inner)?;
            if !child.style.keep_with_next || index + 1 == children.len() {
                needs += self.beginning(child, look, width)?;
                break;
            }
            needs += self.height(child, look, width)? + style.gap;
        }
        let room = self.bottom(at.page + 1) - self.top(at.page + 1);
        Ok(at.y + needs > self.bottom(at.page) + NEARLY && needs <= room)
    }

    fn list(
        &mut self,
        element: &Element,
        children: &[Element],
        style: &Style,
        look: &Rc<Look>,
        area: Area,
        mut at: Spot,
    ) -> Result<Spot, Error> {
        let (signs, indent) = self.markers(element, look);
        let width = (area.width - indent).max(1.0);
        let around = self.part("L");
        for (index, (child, sign)) in shown(children).zip(signs).enumerate() {
            if index > 0 && !self.is_fresh(at) {
                at.y += style.gap;
            }
            let own = self.across(child, None, look, width)?;
            // The sign goes to the next page together with its point.
            if at.y + self.beginning(child, look, own)? > self.bottom(at.page) + NEARLY && !self.is_fresh(at) {
                at = self.next_page(at);
            }
            let list = self.part("LI");
            let point = self.part("Lbl");
            let line = &sign.lines[0];
            let room =
                Area { x: area.x + indent - look.size * 0.6 - line.width, y: 0.0, width: line.width, height: 0.0 };
            self.draw_line(&sign, line, room, at);
            self.node = point;
            let point = self.part("LBody");
            at = self.flow(child, look, area.x + indent, own, at, 0.0)?;
            self.node = point;
            self.node = list;
        }
        self.node = around;
        Ok(at)
    }

    /// Each column is a page of its own first, and then moves to its place.
    fn columns(
        &mut self,
        count: usize,
        children: &[Element],
        style: &Style,
        look: &Rc<Look>,
        area: Area,
        at: Spot,
    ) -> Result<Spot, Error> {
        let gap = style.gap;
        let width = ((area.width - gap * (count as f64 - 1.0)) / count as f64).max(1.0);
        let room = self.bottom(at.page) - at.y;
        let inner = Style { gap: 0.0, ..Style::default() };
        let all = self.column_height(children, &inner, look, width)?;
        let usual: Vec<(f64, f64)> =
            (0..64).map(|page| (self.top(at.page + page), self.bottom(at.page + page))).collect();

        let run = |layout: &mut Self, height: f64| -> Result<(Spot, Vec<Vec<Drawn>>), Error> {
            let pages = std::mem::replace(&mut layout.pages, vec![Vec::new()]);
            let old = std::mem::take(&mut layout.areas);
            layout.areas = vec![(at.y, at.y + height); count];
            for page in usual.iter().skip(1) {
                layout.areas.extend(std::iter::repeat_n(*page, count));
            }
            let place = Area { x: area.x, y: at.y, width, height: 0.0 };
            let end = layout.column(children, &inner, look, place, Spot { page: 0, y: at.y });
            layout.areas = old;
            let made = std::mem::replace(&mut layout.pages, pages);
            Ok((end?, made))
        };
        let state = (self.nodes.len(), self.outline.len(), self.anchors.clone());
        let forget = |layout: &mut Self| {
            layout.nodes.truncate(state.0);
            layout.outline.truncate(state.1);
            layout.anchors = state.2.clone();
        };
        let mut height = room;
        // Columns in columns are only filled one after the other: trying heights for
        // each of them would take forever.
        let is_nested = std::mem::replace(&mut self.in_columns, true);
        if all / count as f64 <= room && !is_nested {
            // The lowest height at which all columns together hold everything.
            let (mut low, mut high) = (all / count as f64, room.min(all + 1.0));
            let holds = |layout: &mut Self, height: f64| -> Result<bool, Error> {
                let end = run(layout, height)?.0;
                forget(layout);
                Ok(end.page < count)
            };
            if holds(self, high)? {
                for _ in 0..10 {
                    let middle = (low + high) / 2.0;
                    if holds(self, middle)? {
                        high = middle;
                    } else {
                        low = middle;
                    }
                }
                height = high;
            }
        }
        let (end, made) = run(self, height)?;
        self.in_columns = is_nested;
        let place = |column: usize| (at.page + column / count, (column % count) as f64 * (width + gap));
        for (column, marks) in made.into_iter().enumerate() {
            let (page, right) = place(column);
            for mut drawn in marks {
                shift(&mut drawn.mark, right);
                self.draw(page, drawn.node, drawn.mark);
            }
        }
        self.outline[state.1..].iter_mut().for_each(|entry| entry.page = place(entry.page).0);
        for (name, (page, _)) in &mut self.anchors {
            if !state.2.contains_key(name) {
                *page = place(*page).0;
            }
        }
        let page = place(end.page).0;
        let y = if end.page < count {
            at.y + height
        } else if end.page % count > 0 {
            self.bottom(page)
        } else {
            end.y
        };
        Ok(Spot { page, y })
    }

    /// An element with a `place`, over the area of the one around.
    fn placed(&mut self, child: &Element, look: &Rc<Look>, area: Area, at: Spot, end: Spot) -> Result<(), Error> {
        let (right, down) = child.style.place.map_or((0.0, 0.0), |place| place.shares());
        let width = self.natural_width(child, look)?.min(area.width);
        let height = self.height(child, look, width)?;
        // At the top it belongs to the first page of the area, at the bottom to the last.
        let page = if down < 1.0 { at.page } else { end.page };
        let top = if page == at.page { at.y } else { self.top(page) };
        let bottom = if page == end.page { end.y } else { self.bottom(page) };
        let spot = Spot { page, y: top + (bottom - top - height) * down };
        let (x, spot) = moved(child, area.x + (area.width - width) * right, spot);
        self.endless(|layout| layout.flow(child, look, x, width, spot, 0.0)).map(|_| ())
    }

    /// What stands on every page, behind its content or over it.
    fn each_page(&mut self, view: &Element, look: &Rc<Look>) -> Result<(), Error> {
        let mut found = Vec::new();
        collect(view, &mut found);
        if found.is_empty() {
            return Ok(());
        }
        let pages = std::mem::take(&mut self.pages);
        let total = pages.len();
        let mut done = Vec::new();
        self.node = DECORATION;
        for (index, content) in pages.into_iter().enumerate() {
            let mut layers = [Vec::new(), Vec::new()];
            for element in &found {
                let Kind::EachPage { make, inset, front } = &element.kind else { continue };
                self.pages = vec![Vec::new()];
                let mut inside = make(index + 1, total).inside();
                let (width, height) = self.setup.size;
                inside.style.height = Some(height - 2.0 * inset);
                let spot = Spot { page: 0, y: *inset };
                self.endless(|layout| layout.flow(&inside, look, *inset, width - 2.0 * inset, spot, 0.0))?;
                layers[usize::from(*front)].append(&mut self.pages[0]);
                // Another element can get the place of this one in memory.
                self.naturals.clear();
                self.heights.clear();
                self.texts.clear();
                self.plans.clear();
                self.drawings.clear();
                self.made.clear();
            }
            let [mut page, front] = layers;
            page.extend(content);
            page.extend(front);
            done.push(page);
        }
        self.node = 0;
        self.pages = done;
        Ok(())
    }
}

/// The name of the place of a heading, which no `anchor` can have.
fn heading_link(index: usize) -> String {
    format!("#\0{index}")
}

/// Where `offset_x` and `offset_y` put something.
fn moved(child: &Element, x: f64, at: Spot) -> (f64, Spot) {
    (x + child.style.offset.0, Spot { y: at.y + child.style.offset.1, ..at })
}

fn shift(mark: &mut Mark, right: f64) {
    match mark {
        Mark::Box { x, .. } | Mark::Picture { x, .. } | Mark::Link { x, .. } | Mark::Field { x, .. } => *x += right,
        Mark::Line(line) => line.x += right,
        Mark::Shape(shape) => shape.path = changed(&shape.path, [1.0, 0.0, 0.0, 1.0, right, 0.0]),
        Mark::Begin { turn, clip, .. } => {
            if let Some((_, x, _)) = turn {
                *x += right;
            }
            if let Some(path) = clip {
                *path = changed(path, [1.0, 0.0, 0.0, 1.0, right, 0.0]);
            }
        }
        Mark::End => {}
    }
}

fn collect<'e>(element: &'e Element, found: &mut Vec<&'e Element>) {
    if matches!(element.kind, Kind::EachPage { .. }) {
        found.push(element);
    }
    element.children().iter().for_each(|child| collect(child, found));
}

/// The children that take room.
pub(crate) fn shown(children: &[Element]) -> impl Iterator<Item = &Element> {
    children.iter().filter(|child| child.style.place.is_none() && !matches!(child.kind, Kind::EachPage { .. }))
}

fn gaps(style: &Style, count: usize) -> f64 {
    style.gap * count.saturating_sub(1) as f64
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
