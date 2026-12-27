//! The elements of a page and their properties.

use std::borrow::Cow;

use crate::{Color, Font, TableLook};

/// Where children stand across the direction of a [`View`] or a [`Row`], and
/// the lines of a [`Text`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Align {
    Start,
    Center,
    End,
    /// As wide or as high as the space. For a text: lines that end below each other.
    Stretch,
}

/// Where children stand along the direction of a [`View`] or a [`Row`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Justify {
    Start,
    Center,
    End,
    SpaceBetween,
}

/// How a picture fills a `width` and a `height` of another shape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fit {
    /// All of it is seen, with free space beside it.
    Contain,
    /// It fills the space, and what is too much is cut off.
    Cover,
    /// It loses its shape.
    Fill,
}

/// A place in the element around, for the property `place`. The element takes no
/// room there: others stand as if it was not there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    TopLeft,
    Top,
    TopRight,
    Left,
    Center,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
}

impl Place {
    /// How far to the right and down, from 0 to 1.
    pub(crate) fn shares(self) -> (f64, f64) {
        let index = self as u8;
        (f64::from(index % 3) / 2.0, f64::from(index / 3) / 2.0)
    }
}

/// A column of a [`Table`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Column {
    pub(crate) size: ColumnSize,
    pub(crate) align: Align,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ColumnSize {
    Share(f64),
    Points(f64),
    Fit,
}

impl Column {
    const fn of(size: ColumnSize) -> Column {
        Column { size, align: Align::Start }
    }

    /// A part of the width that the others leave: one with 2 is twice as wide as one with 1.
    pub fn share(share: impl Into<f64>) -> Column {
        Column::of(ColumnSize::Share(sane(share.into()).max(0.01)))
    }

    /// A fixed width.
    pub fn points(width: impl Into<f64>) -> Column {
        Column::of(ColumnSize::Points(sane(width.into()).max(0.0)))
    }

    /// As wide as the widest of its cells.
    pub const fn fit() -> Column {
        Column::of(ColumnSize::Fit)
    }

    /// Its cells end at the right, as numbers do.
    pub const fn end(self) -> Column {
        Column { align: Align::End, ..self }
    }

    pub const fn center(self) -> Column {
        Column { align: Align::Center, ..self }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Edges {
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub left: f64,
}

/// What an element says about the texts in it.
#[derive(Clone, Default)]
pub(crate) struct Letters {
    pub size: Option<f64>,
    pub line: Option<f64>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub strike: Option<bool>,
    pub spacing: Option<f64>,
    pub color: Option<Color>,
    pub font: Option<Font>,
    pub align: Option<Align>,
    /// Above or below the line, as a share of the size.
    pub raised: Option<f64>,
}

#[derive(Clone)]
pub(crate) struct Style {
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub min_height: f64,
    pub max_width: Option<f64>,
    pub grow: f64,
    pub padding: Option<Edges>,
    pub background: Option<Color>,
    pub border: f64,
    pub border_color: Option<Color>,
    pub corner_radius: f64,
    pub place: Option<Place>,
    pub offset: (f64, f64),
    pub keep_together: bool,
    pub keep_with_next: bool,
    pub link: Option<String>,
    pub anchor: Option<String>,
    pub bookmark: Option<String>,
    pub opacity: f64,
    pub rotate: f64,
    pub clip: bool,
    pub alt: Option<String>,
    pub span: usize,
    pub row_span: usize,
    pub gap: f64,
    pub wrap: bool,
    pub align: Option<Align>,
    pub justify: Option<Justify>,
    pub letters: Letters,
}

impl Default for Style {
    fn default() -> Style {
        Style {
            width: None,
            height: None,
            min_height: 0.0,
            max_width: None,
            grow: 0.0,
            padding: None,
            background: None,
            border: 0.0,
            border_color: None,
            corner_radius: 0.0,
            place: None,
            offset: (0.0, 0.0),
            keep_together: false,
            keep_with_next: false,
            link: None,
            anchor: None,
            bookmark: None,
            opacity: 1.0,
            rotate: 0.0,
            clip: false,
            alt: None,
            span: 1,
            row_span: 1,
            gap: 0.0,
            wrap: false,
            align: None,
            justify: None,
            letters: Letters::default(),
        }
    }
}

/// A part of a text with a look of its own.
#[derive(Clone, Default)]
pub(crate) struct Part {
    pub text: String,
    pub letters: Letters,
    pub link: Option<String>,
}

#[derive(Clone, Default)]
pub(crate) struct Words {
    pub parts: Vec<Part>,
    /// The level of a heading.
    pub level: Option<u8>,
    pub max_lines: Option<usize>,
}

type Repeated = Box<dyn Fn(usize, usize) -> PdfView>;

pub(crate) enum Figure {
    Svg(Cow<'static, str>),
    Qr(Vec<u8>),
    Bars(String),
    /// Values as shares of the height, for a line from left to right.
    Line(Vec<f64>),
}

pub(crate) enum Kind {
    Column(Vec<Element>),
    Row(Vec<Element>),
    Columns(usize, Vec<Element>),
    /// Several children for the element around.
    Group(Vec<Element>),
    Text(Words),
    Image(Cow<'static, [u8]>, Fit),
    Figure(Figure),
    List {
        children: Vec<Element>,
        numbered: bool,
        start: usize,
        marker: Option<String>,
    },
    Table {
        children: Vec<Element>,
        columns: Vec<Column>,
        look: Option<TableLook>,
        cell: (Option<f64>, Option<f64>),
    },
    /// The cells, and whether the row is a heading.
    TableRow(Vec<Element>, bool),
    PageBreak,
    /// The headings down to this level.
    Contents(u8),
    EachPage {
        make: Repeated,
        inset: f64,
        front: bool,
    },
    Field {
        name: String,
        value: String,
        kind: FieldKind,
    },
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum FieldKind {
    Line,
    Lines,
    Check,
}

pub(crate) struct Element {
    pub kind: Kind,
    pub style: Style,
}

impl Element {
    pub fn new(kind: Kind) -> Element {
        Element { kind, style: Style::default() }
    }

    pub fn children(&self) -> &[Element] {
        match &self.kind {
            Kind::Column(children) | Kind::Row(children) | Kind::Columns(_, children) | Kind::Group(children) => {
                children
            }
            Kind::List { children, .. } | Kind::Table { children, .. } | Kind::TableRow(children, _) => children,
            _ => &[],
        }
    }
}

/// What `uxpdf!` gives: elements that can stand in others or become a [`Pdf`](crate::Pdf).
pub struct PdfView(pub(crate) Element);

impl PdfView {
    /// As the child of something that fills the space, where `width` and `place`
    /// have a meaning.
    pub(crate) fn inside(self) -> Element {
        match self.0 {
            element @ Element { kind: Kind::Group(_), .. } => element,
            element => Element::new(Kind::Group(vec![element])),
        }
    }
}

/// Everything that can stand in `uxpdf!`. A component returns `impl IntoPdfView`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot stand in `uxpdf!`",
    note = "write a number or another value as a text: `\"{{value}}\"`"
)]
pub trait IntoPdfView {
    fn into_view(self) -> PdfView;
}

impl IntoPdfView for PdfView {
    fn into_view(self) -> PdfView {
        self
    }
}

impl IntoPdfView for String {
    fn into_view(self) -> PdfView {
        Text::new().child(self).into_view()
    }
}

impl IntoPdfView for &str {
    fn into_view(self) -> PdfView {
        self.to_string().into_view()
    }
}

impl IntoPdfView for &String {
    fn into_view(self) -> PdfView {
        self.clone().into_view()
    }
}

/// `None` shows nothing.
impl<V: IntoPdfView> IntoPdfView for Option<V> {
    fn into_view(self) -> PdfView {
        self.into_iter().collect::<Vec<_>>().into_view()
    }
}

impl<V: IntoPdfView> IntoPdfView for Vec<V> {
    fn into_view(self) -> PdfView {
        self.into_iter().fold(Group::new(), Group::child).into_view()
    }
}

impl IntoPdfView for () {
    fn into_view(self) -> PdfView {
        Group::new().into_view()
    }
}

/// What is nested in a component: `fn Card(children: Children) -> impl IntoPdfView`.
pub type Children = PdfView;

/// A number that can be calculated with: a division by zero in the data should not
/// break the page.
pub(crate) fn sane(value: f64) -> f64 {
    if value.is_nan() { 0.0 } else { value.clamp(-1e6, 1e6) }
}

fn push(children: &mut Vec<Element>, child: impl IntoPdfView) {
    match child.into_view().0 {
        Element { kind: Kind::Group(more), .. } => children.extend(more),
        element => children.push(element),
    }
}

macro_rules! element {
    ($(#[$about:meta])* $name:ident, $kind:expr) => {
        element! { $(#[$about])* $name, $kind, Style::default() }
    };
    ($(#[$about:meta])* $name:ident, $kind:expr, $style:expr) => {
        $(#[$about])*
        pub struct $name(Element);

        impl $name {
            #[allow(clippy::new_without_default)]
            pub fn new() -> Self {
                $name(Element { kind: $kind, style: $style })
            }
        }

        impl IntoPdfView for $name {
            fn into_view(self) -> PdfView {
                PdfView(self.0)
            }
        }
    };
}

/// Properties: `/// about name(style, value) change;`
macro_rules! numbers {
    ($($(#[$about:meta])* $name:ident($style:ident, $value:ident) $change:expr;)*) => {
        $($(#[$about])*
        pub fn $name(mut self, value: impl Into<f64>) -> Self {
            let ($style, $value) = (&mut self.0.style, sane(value.into()));
            $change;
            self
        })*
    };
}

/// How letters look, for an element and what is in it.
macro_rules! letters {
    ($($name:ident)*) => { $(
        impl $name {
            /// In points; that of the theme without it.
            pub fn font_size(mut self, size: impl Into<f64>) -> Self {
                self.letters_mut().size = Some(sane(size.into()));
                self
            }

            /// From one line to the next, as a multiple of the size.
            pub fn line_height(mut self, height: impl Into<f64>) -> Self {
                self.letters_mut().line = Some(sane(height.into()));
                self
            }

            /// More space between the letters, in points.
            pub fn letter_spacing(mut self, spacing: impl Into<f64>) -> Self {
                self.letters_mut().spacing = Some(sane(spacing.into()));
                self
            }

            pub fn bold(mut self, bold: bool) -> Self {
                self.letters_mut().bold = Some(bold);
                self
            }

            pub fn italic(mut self, italic: bool) -> Self {
                self.letters_mut().italic = Some(italic);
                self
            }

            pub fn underline(mut self, underline: bool) -> Self {
                self.letters_mut().underline = Some(underline);
                self
            }

            pub fn strikethrough(mut self, strike: bool) -> Self {
                self.letters_mut().strike = Some(strike);
                self
            }

            pub fn color(mut self, color: Color) -> Self {
                self.letters_mut().color = Some(color);
                self
            }

            pub fn font(mut self, font: Font) -> Self {
                self.letters_mut().font = Some(font);
                self
            }
        }
    )* };
}

macro_rules! boxed {
    ($($name:ident)*) => { $(
        impl $name {
            #[allow(dead_code)]
            fn letters_mut(&mut self) -> &mut Letters {
                &mut self.0.style.letters
            }

            numbers! {
                /// In points. 72 points are an inch, and 28.35 are a centimeter.
                width(style, value) style.width = Some(value);
                /// In points. What does not fit in it stands out at the bottom.
                height(style, value) style.height = Some(value);
                /// It is at least this high.
                min_height(style, value) style.min_height = value;
                /// It is at most this wide.
                max_width(style, value) style.max_width = Some(value);
                /// The share of the free space: with 1 and 2, the second gets twice as much.
                grow(style, value) style.grow = value;
                /// Space inside, on all sides.
                padding(style, value) style.padding = Some(Edges { top: value, right: value, bottom: value, left: value });
                /// Space inside, to the left and to the right.
                padding_x(style, value) {
                    let edges = style.padding.get_or_insert_default();
                    (edges.left, edges.right) = (value, value);
                };
                /// Space inside, above and below.
                padding_y(style, value) {
                    let edges = style.padding.get_or_insert_default();
                    (edges.top, edges.bottom) = (value, value);
                };
                padding_top(style, value) style.padding.get_or_insert_default().top = value;
                padding_bottom(style, value) style.padding.get_or_insert_default().bottom = value;
                padding_left(style, value) style.padding.get_or_insert_default().left = value;
                padding_right(style, value) style.padding.get_or_insert_default().right = value;
                /// How thick the line around it is.
                border(style, value) style.border = value;
                corner_radius(style, value) style.corner_radius = value;
                /// Moves it to the right without moving others.
                offset_x(style, value) style.offset.0 = value;
                /// Moves it down without moving others.
                offset_y(style, value) style.offset.1 = value;
                /// From 0, which cannot be seen, to 1.
                opacity(style, value) style.opacity = value.clamp(0.0, 1.0);
                /// Turns it around its middle, in degrees to the right. Others stand as if it was not turned.
                rotate(style, value) style.rotate = value;
            }

            pub fn background(mut self, color: Color) -> Self {
                self.0.style.background = Some(color);
                self
            }

            pub fn border_color(mut self, color: Color) -> Self {
                self.0.style.border_color = Some(color);
                self
            }

            /// Takes it out of the row of the others, to a place in the element around.
            pub fn place(mut self, place: Place) -> Self {
                self.0.style.place = Some(place);
                self
            }

            /// Moves it to the next page as a whole if it does not fit on this one.
            pub fn keep_together(mut self, keep: bool) -> Self {
                self.0.style.keep_together = keep;
                self
            }

            /// It never stands at the end of a page without the beginning of what follows.
            pub fn keep_with_next(mut self, keep: bool) -> Self {
                self.0.style.keep_with_next = keep;
                self
            }

            /// Cuts off what stands out of it.
            pub fn clip(mut self, clip: bool) -> Self {
                self.0.style.clip = clip;
                self
            }

            /// Opens an address on a click, or goes to an `anchor`: `link: "#terms"`.
            pub fn link(mut self, address: impl Into<String>) -> Self {
                self.0.style.link = Some(address.into());
                self
            }

            /// A name to which a `link` can go.
            pub fn anchor(mut self, name: impl Into<String>) -> Self {
                self.0.style.anchor = Some(name.into());
                self
            }

            /// An entry in the list of contents that readers show beside the pages.
            pub fn bookmark(mut self, title: impl Into<String>) -> Self {
                self.0.style.bookmark = Some(title.into());
                self
            }

            /// What a picture shows, for people who cannot see it.
            pub fn alt(mut self, text: impl Into<String>) -> Self {
                self.0.style.alt = Some(text.into());
                self
            }

            /// How many columns of a table the cell fills.
            pub fn span(mut self, columns: usize) -> Self {
                self.0.style.span = columns.max(1);
                self
            }

            /// How many rows of a table the cell fills.
            pub fn row_span(mut self, rows: usize) -> Self {
                self.0.style.row_span = rows.max(1);
                self
            }
        }
    )* };
}

macro_rules! holds {
    ($($name:ident)*) => { $(
        impl $name {
            pub fn child(mut self, child: impl IntoPdfView) -> Self {
                match &mut self.0.kind {
                    Kind::Column(children) | Kind::Row(children) | Kind::Group(children) | Kind::Columns(_, children) => {
                        push(children, child);
                    }
                    Kind::List { children, .. } | Kind::Table { children, .. } | Kind::TableRow(children, _) => {
                        push(children, child);
                    }
                    _ => {}
                }
                self
            }
        }
    )* };
}

element! {
    /// Elements below each other.
    View, Kind::Column(Vec::new())
}
element! {
    /// Elements beside each other. A child has its own width, a fixed `width`, or
    /// a share of what is left with `grow`.
    Row, Kind::Row(Vec::new())
}
element! {
    /// Columns as in a newspaper: the content goes on at the top of the next one.
    Columns, Kind::Columns(2, Vec::new()), Style { gap: 20.0, ..Style::default() }
}
element! {
    /// Letters, in as many lines as they need. A line break in the text begins a new
    /// one, and [`Span`] gives a part of it another look.
    Text, Kind::Text(Words::default())
}
element! {
    /// A heading, by default of the first of three levels. It stays with what follows,
    /// and readers show it in their list of contents.
    Heading, Kind::Text(Words { level: Some(1), ..Words::default() }), Style { keep_with_next: true, ..Style::default() }
}
element! {
    /// Points with a sign or a number before them.
    List, Kind::List { children: Vec::new(), numbered: false, start: 1, marker: None }, Style { gap: 3.0, ..Style::default() }
}
element! {
    /// Rows with cells below each other. Its `TableHead` is there again on each page
    /// that the table goes on to, and no row is torn apart.
    Table, Kind::Table { children: Vec::new(), columns: Vec::new(), look: None, cell: (None, None) }
}
element! {
    /// The heading of a table: a cell for each of the elements in it.
    TableHead, Kind::TableRow(Vec::new(), true)
}
element! {
    /// A row of a table: a cell for each of the elements in it.
    TableRow, Kind::TableRow(Vec::new(), false)
}
element! {
    /// A picture, from the contents of a JPEG or PNG file. With only a `width` or
    /// a `height` it keeps its shape.
    Image, Kind::Image(Cow::Borrowed(&[]), Fit::Contain)
}
element! {
    /// A drawing, from the text of an SVG file. It stays sharp at any size.
    Svg, Kind::Figure(Figure::Svg(Cow::Borrowed("")))
}
element! {
    /// A QR code. Leave free space around it: four of its squares is what readers want.
    QrCode, Kind::Figure(Figure::Qr(Vec::new()))
}
element! {
    /// A bar code of the kind Code 128, which takes letters, digits and signs of ASCII.
    BarCode, Kind::Figure(Figure::Bars(String::new()))
}
element! {
    /// A line across, 1 point thick. `height` and `background` change it.
    Rule, Kind::Column(Vec::new()), Style {
        height: Some(1.0),
        background: Some(Color::LINE),
        ..Style::default()
    }
}
element! {
    /// What follows begins on a new page.
    PageBreak, Kind::PageBreak
}
element! {
    /// The headings of the document with their pages, wherever they stand.
    Contents, Kind::Contents(2)
}
element! {
    /// A field that readers let people fill in.
    TextField, Kind::Field { name: String::new(), value: String::new(), kind: FieldKind::Line }
}
element! {
    /// A box that readers let people tick.
    CheckBox, Kind::Field { name: String::new(), value: String::new(), kind: FieldKind::Check }
}
element! {
    /// Children of a component, or several elements that belong nowhere yet.
    Group, Kind::Group(Vec::new())
}

boxed! { View Row Columns Text Heading List Table TableHead TableRow Image Svg QrCode BarCode Rule Contents TextField CheckBox }
holds! { View Row Columns List Table TableHead TableRow Group }
letters! { View Row Columns Text Heading List Table TableHead TableRow Svg QrCode BarCode Contents TextField CheckBox Span }

impl Span {
    fn letters_mut(&mut self) -> &mut Letters {
        &mut self.0.letters
    }
}

macro_rules! directions {
    ($($name:ident)*) => { $(
        impl $name {
            numbers! {
                /// Space between the children.
                gap(style, value) style.gap = value;
            }

            /// Where children stand across: `Stretch` in a `View` and `Start` in a `Row` without it.
            /// In a table, where cells stand in the height of their row.
            pub fn align(mut self, align: Align) -> Self {
                self.0.style.align = Some(align);
                self
            }

            /// Where children stand along the direction, if there is room left.
            pub fn justify(mut self, justify: Justify) -> Self {
                self.0.style.justify = Some(justify);
                self
            }
        }
    )* };
}
directions! { View Row Columns List Table TableHead TableRow }

impl Row {
    /// Children that do not fit go on in another row below, as words do.
    pub fn wrap(mut self, wrap: bool) -> Self {
        self.0.style.wrap = wrap;
        self
    }
}

impl Columns {
    /// How many; 2 without it.
    pub fn count(mut self, count: usize) -> Self {
        if let Kind::Columns(old, _) = &mut self.0.kind {
            *old = count.clamp(1, 12);
        }
        self
    }
}

/// A part of a [`Text`] with another look: `Text { "It is " Span { bold: true, "important" } }`.
#[derive(Default)]
pub struct Span(Part);

impl Span {
    pub fn new() -> Span {
        Span::default()
    }

    pub fn child(mut self, text: impl IntoSpan) -> Span {
        self.0.text += &text.into_span().0.text;
        self
    }

    /// Opens an address on a click, or goes to an `anchor`.
    pub fn link(mut self, address: impl Into<String>) -> Span {
        self.0.link = Some(address.into());
        self
    }

    /// Small and above the line, as in m².
    pub fn superscript(mut self, raised: bool) -> Span {
        self.0.letters.raised = raised.then_some(0.33);
        self
    }

    /// Small and below the line, as in H₂O.
    pub fn subscript(mut self, lowered: bool) -> Span {
        self.0.letters.raised = lowered.then_some(-0.16);
        self
    }
}

/// What can stand in a [`Text`]: a string or a [`Span`].
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot stand in a `Text`",
    note = "write a number or another value as a text: `\"{{value}}\"`"
)]
pub trait IntoSpan {
    fn into_span(self) -> Span;
}

impl IntoSpan for Span {
    fn into_span(self) -> Span {
        self
    }
}

impl IntoSpan for String {
    fn into_span(self) -> Span {
        Span(Part { text: self, ..Part::default() })
    }
}

impl IntoSpan for &str {
    fn into_span(self) -> Span {
        self.to_string().into_span()
    }
}

impl IntoSpan for &String {
    fn into_span(self) -> Span {
        self.clone().into_span()
    }
}

impl<S: IntoSpan> IntoSpan for Option<S> {
    fn into_span(self) -> Span {
        self.map_or_else(Span::new, IntoSpan::into_span)
    }
}

macro_rules! words {
    ($($name:ident)*) => { $(
        impl $name {
            fn words(mut self, change: impl FnOnce(&mut Words)) -> Self {
                if let Kind::Text(words) = &mut self.0.kind {
                    change(words);
                }
                self
            }

            pub fn child(self, part: impl IntoSpan) -> Self {
                self.words(|words| words.parts.push(part.into_span().0))
            }

            /// Where the lines stand in the width of the element.
            pub fn align(mut self, align: Align) -> Self {
                self.0.style.letters.align = Some(align);
                self
            }

            /// Ends with `…` if there is more.
            pub fn max_lines(self, lines: usize) -> Self {
                self.words(|words| words.max_lines = Some(lines.max(1)))
            }
        }
    )* };
}
words! { Text Heading }

impl Heading {
    /// 1 is the largest. The third and all below it have the same size.
    pub fn level(self, level: u8) -> Self {
        self.words(|words| words.level = Some(level.clamp(1, 6)))
    }
}

impl List {
    fn change(mut self, change: impl FnOnce(&mut bool, &mut usize, &mut Option<String>)) -> Self {
        if let Kind::List { numbered, start, marker, .. } = &mut self.0.kind {
            change(numbered, start, marker);
        }
        self
    }

    /// 1., 2., 3. before the points.
    pub fn numbered(self, is_numbered: bool) -> Self {
        self.change(|numbered, _, _| *numbered = is_numbered)
    }

    /// The first number; 1 without it.
    pub fn start(self, first: usize) -> Self {
        self.change(|_, start, _| *start = first)
    }

    /// Another sign before the points: `marker: "–"`.
    pub fn marker(self, sign: impl Into<String>) -> Self {
        self.change(|_, _, marker| *marker = Some(sign.into()))
    }
}

impl Table {
    fn change(
        mut self,
        change: impl FnOnce(&mut Vec<Column>, &mut Option<TableLook>, &mut (Option<f64>, Option<f64>)),
    ) -> Self {
        if let Kind::Table { columns, look, cell, .. } = &mut self.0.kind {
            change(columns, look, cell);
        }
        self
    }

    /// The widths: `columns: [Column::share(1), Column::fit().end()]`. Without it all are the same.
    pub fn columns(self, new: impl IntoIterator<Item = Column>) -> Self {
        self.change(|columns, _, _| *columns = new.into_iter().collect())
    }

    /// Lines, stripes, a grid or nothing; that of the theme without it.
    pub fn look(self, new: TableLook) -> Self {
        self.change(|_, look, _| *look = Some(new))
    }

    /// Space in the cells, to the left and to the right.
    pub fn cell_padding_x(self, padding: impl Into<f64>) -> Self {
        self.change(|_, _, cell| cell.0 = Some(sane(padding.into())))
    }

    /// Space in the cells, above and below.
    pub fn cell_padding_y(self, padding: impl Into<f64>) -> Self {
        self.change(|_, _, cell| cell.1 = Some(sane(padding.into())))
    }
}

impl Image {
    /// The contents of the file: `include_bytes!("logo.png")`, or what `std::fs::read` gave.
    pub fn data(mut self, file: impl Into<Cow<'static, [u8]>>) -> Self {
        if let Kind::Image(data, _) = &mut self.0.kind {
            *data = file.into();
        }
        self
    }

    /// What happens if both `width` and `height` are there and the picture has another shape.
    pub fn fit(mut self, new: Fit) -> Self {
        if let Kind::Image(_, fit) = &mut self.0.kind {
            *fit = new;
        }
        self
    }
}

impl Svg {
    /// The text of the file: `include_str!("logo.svg")`, or one that the program made.
    pub fn data(mut self, source: impl Into<Cow<'static, str>>) -> Self {
        self.0.kind = Kind::Figure(Figure::Svg(source.into()));
        self
    }
}

impl QrCode {
    /// An address or another text, up to 2331 bytes.
    pub fn data(mut self, text: impl AsRef<[u8]>) -> Self {
        self.0.kind = Kind::Figure(Figure::Qr(text.as_ref().to_vec()));
        self
    }
}

impl BarCode {
    pub fn data(mut self, text: impl Into<String>) -> Self {
        self.0.kind = Kind::Figure(Figure::Bars(text.into()));
        self
    }
}

impl Contents {
    /// Headings down to this level; 2 without it.
    pub fn level(mut self, level: u8) -> Self {
        self.0.kind = Kind::Contents(level.clamp(1, 6));
        self
    }
}

macro_rules! fields {
    ($($name:ident)*) => { $(
        impl $name {
            /// What programs that read the form call it. Each field needs another one.
            pub fn name(mut self, new: impl Into<String>) -> Self {
                if let Kind::Field { name, .. } = &mut self.0.kind {
                    *name = new.into();
                }
                self
            }
        }
    )* };
}
fields! { TextField CheckBox }

impl TextField {
    /// What it already says.
    pub fn value(mut self, text: impl Into<String>) -> Self {
        if let Kind::Field { value, .. } = &mut self.0.kind {
            *value = text.into();
        }
        self
    }

    /// Lets people write several lines. Give it a `height`.
    pub fn multiline(mut self, multiline: bool) -> Self {
        if let Kind::Field { kind, .. } = &mut self.0.kind {
            *kind = if multiline { FieldKind::Lines } else { FieldKind::Line };
        }
        self
    }
}

impl CheckBox {
    pub fn checked(mut self, checked: bool) -> Self {
        if let Kind::Field { value, .. } = &mut self.0.kind {
            *value = if checked { "yes".into() } else { String::new() };
        }
        self
    }
}

/// Something that stands on every page, such as its number:
/// `EachPage(page, total) { Text { place: Place::BottomRight, "{page} / {total}" } }`.
///
/// It covers the whole page up to 24 points from the edge, behind the content, and
/// moves nothing: the margin of the document keeps room for it. It can stand
/// anywhere in the document.
pub struct EachPage(Element);

impl EachPage {
    pub fn new(content: impl Fn(usize, usize) -> PdfView + 'static) -> Self {
        EachPage(Element::new(Kind::EachPage { make: Box::new(content), inset: 24.0, front: false }))
    }

    /// The distance to the edge of the page, in points.
    pub fn inset(mut self, new: impl Into<f64>) -> Self {
        if let Kind::EachPage { inset, .. } = &mut self.0.kind {
            *inset = sane(new.into());
        }
        self
    }

    /// Draws it over the content.
    pub fn front(mut self, is_front: bool) -> Self {
        if let Kind::EachPage { front, .. } = &mut self.0.kind {
            *front = is_front;
        }
        self
    }
}

impl IntoPdfView for EachPage {
    fn into_view(self) -> PdfView {
        PdfView(self.0)
    }
}

// --- Charts, made of the elements above ---

/// Bars for a few values, each with its name below:
/// `BarChart { data: [("May", 12.0), ("June", 19.5)], height: 120 }`.
pub struct BarChart(Chart);

/// A line through values, with the names of the first, the middle and the last below.
pub struct LineChart(Chart);

struct Chart {
    data: Vec<(String, f64)>,
    height: f64,
    color: Color,
    show: Box<dyn Fn(f64) -> String>,
    alt: Option<String>,
}

macro_rules! charts {
    ($($name:ident)*) => { $(
        impl $name {
            #[allow(clippy::new_without_default)]
            pub fn new() -> Self {
                let show = Box::new(|value: f64| {
                    let digits = if value.fract() == 0.0 { 0 } else { 1 };
                    crate::Numbers::ENGLISH.show(value, digits)
                });
                $name(Chart { data: Vec::new(), height: 140.0, color: Color::ACCENT, show, alt: None })
            }

            /// Names with their values.
            pub fn data<N: Into<String>, V: Into<f64>>(mut self, data: impl IntoIterator<Item = (N, V)>) -> Self {
                self.0.data = data.into_iter().map(|(name, value)| (name.into(), sane(value.into()))).collect();
                self
            }

            /// Of the chart without its names; 140 without it.
            pub fn height(mut self, height: impl Into<f64>) -> Self {
                self.0.height = sane(height.into()).max(0.0);
                self
            }

            pub fn color(mut self, color: Color) -> Self {
                self.0.color = color;
                self
            }

            /// How values are written: `show: |value| format!("{value} zł")`.
            pub fn show(mut self, show: impl Fn(f64) -> String + 'static) -> Self {
                self.0.show = Box::new(show);
                self
            }

            /// What the chart says, for people who cannot see it.
            pub fn alt(mut self, text: impl Into<String>) -> Self {
                self.0.alt = Some(text.into());
                self
            }
        }
    )* };
}
charts! { BarChart LineChart }

fn small(text: String) -> Text {
    Text::new().child(text).font_size(8).align(Align::Center).max_lines(1)
}

impl IntoPdfView for BarChart {
    fn into_view(self) -> PdfView {
        let Chart { data, height, color, show, .. } = self.0;
        let most = data.iter().map(|(_, value)| *value).fold(0.0, f64::max);
        let least = data.iter().map(|(_, value)| *value).fold(0.0, f64::min);
        let all = if most - least > 0.0 { most - least } else { 1.0 };
        // The values above the bars need a line, and with many bars there is no room for them.
        let line = if data.len() > 12 { 0.0 } else { 12.0 };
        let room = (height - line).max(1.0);
        let gap = if data.len() > 16 { 3.0 } else { 8.0 };
        let mut bars = Row::new().gap(gap);
        let mut names = Row::new().gap(gap).padding_top(3).color(Color::MUTED);
        for (name, value) in data {
            let bar = View::new().height((value.abs() / all * room).max(0.5)).background(color).corner_radius(1.5);
            let above = room * (most - value.max(0.0)) / all;
            let shown = (line > 0.0).then(|| small(show(value)).height(line));
            let column = View::new().grow(1).padding_top(above).child(shown).child(bar);
            bars = bars.child(column);
            names = names.child(small(name).grow(1));
        }
        View::new().keep_together(true).child(bars.height(height)).child(Rule::new()).child(names).into_view()
    }
}

impl IntoPdfView for LineChart {
    fn into_view(self) -> PdfView {
        let Chart { data, height, color, show, alt } = self.0;
        let most = data.iter().map(|(_, value)| *value).fold(f64::MIN, f64::max);
        let least = data.iter().map(|(_, value)| *value).fold(0.0, f64::min);
        let all = if most - least > 0.0 { most - least } else { 1.0 };
        let shares = data.iter().map(|(_, value)| (value - least) / all).collect();
        let mut line = Element::new(Kind::Figure(Figure::Line(shares)));
        line.style.letters.color = Some(color);
        line.style.height = Some(height);
        line.style.alt = alt;
        let mut names = Row::new().justify(Justify::SpaceBetween).padding_top(3).color(Color::MUTED);
        let picked = match data.len() {
            0 => vec![],
            1 => vec![0],
            2 | 3 => (0..data.len()).collect(),
            count => vec![0, count / 2, count - 1],
        };
        for index in picked {
            names = names.child(small(data[index].0.clone()));
        }
        let scale = View::new()
            .height(height)
            .justify(Justify::SpaceBetween)
            .color(Color::MUTED)
            .child(small(if data.is_empty() { String::new() } else { show(most) }).align(Align::End))
            .child(small(show(least)).align(Align::End));
        let chart = View::new().grow(1).child(PdfView(line)).child(Rule::new()).child(names);
        Row::new().gap(8).keep_together(true).child(scale).child(chart).into_view()
    }
}
