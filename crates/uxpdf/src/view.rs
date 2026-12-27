//! The elements of a page and their properties.

use std::borrow::Cow;

use crate::Font;

/// A color without transparency.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color(pub(crate) [f64; 3]);

impl Color {
    pub const BLACK: Color = Color([0.0; 3]);
    pub const WHITE: Color = Color([1.0; 3]);
    /// For notes and labels.
    pub const GRAY: Color = Color([0.42; 3]);
    /// For lines and backgrounds.
    pub const LIGHT_GRAY: Color = Color([0.9; 3]);

    /// `Color::hex(0xD9480F)`
    pub const fn hex(code: u32) -> Color {
        Color::rgb((code >> 16) as u8, (code >> 8) as u8, code as u8)
    }

    /// Red, green and blue, each from 0 to 255.
    pub const fn rgb(red: u8, green: u8, blue: u8) -> Color {
        Color([red as f64 / 255.0, green as f64 / 255.0, blue as f64 / 255.0])
    }
}

/// Where children stand across the direction of a [`View`] or a [`Row`], and
/// the lines of a [`Text`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Align {
    Start,
    Center,
    End,
    /// As wide or as high as the space.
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

#[derive(Clone, Copy, Default)]
pub(crate) struct Edges {
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub left: f64,
}

#[derive(Clone, Default)]
pub(crate) struct Style {
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub grow: f64,
    pub padding: Edges,
    pub background: Option<Color>,
    pub border: f64,
    pub border_color: Option<Color>,
    pub corner_radius: f64,
    pub place: Option<Place>,
    pub offset: (f64, f64),
    pub keep_together: bool,
    pub link: Option<String>,
    pub gap: f64,
    pub align: Option<Align>,
    pub justify: Option<Justify>,
}

#[derive(Clone, Default)]
pub(crate) struct Letters {
    pub text: String,
    pub size: Option<f64>,
    pub line: Option<f64>,
    pub bold: bool,
    pub italic: bool,
    pub color: Option<Color>,
    pub font: Option<Font>,
}

type Repeated = Box<dyn Fn(usize, usize) -> PdfView>;

pub(crate) enum Kind {
    Column(Vec<Element>),
    Row(Vec<Element>),
    Text(Letters),
    Image(Cow<'static, [u8]>),
    /// Several children for the element around.
    Group(Vec<Element>),
    PageBreak,
    EachPage(Repeated),
}

pub(crate) struct Element {
    pub kind: Kind,
    pub style: Style,
}

/// What `uxpdf!` gives: elements that can stand in others or become a [`Pdf`](crate::Pdf).
pub struct PdfView(pub(crate) Element);

impl PdfView {
    /// As the child of something that fills the space, where `width` and `place`
    /// have a meaning.
    pub(crate) fn inside(self) -> Element {
        match self.0 {
            element @ Element { kind: Kind::Group(_), .. } => element,
            element => Element { kind: Kind::Group(vec![element]), style: Style::default() },
        }
    }
}

/// Everything that can stand in `uxpdf!`. A component returns `impl IntoPdfView`.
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
        Text::new().text(self).into_view()
    }
}

impl IntoPdfView for &str {
    fn into_view(self) -> PdfView {
        self.to_string().into_view()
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

/// Properties: `/// about name = |style, value| change;`
macro_rules! numbers {
    ($($(#[$about:meta])* $name:ident($style:ident, $value:ident) $change:expr;)*) => {
        $($(#[$about])*
        pub fn $name(mut self, value: impl Into<f64>) -> Self {
            let ($style, $value) = (&mut self.0.style, value.into());
            $change;
            self
        })*
    };
}

macro_rules! boxed {
    ($($name:ident)*) => { $(
        impl $name {
            numbers! {
                /// In points. 72 points are an inch, and 28.35 are a centimeter.
                width(style, value) style.width = Some(value);
                /// In points. What does not fit in it stands out at the bottom.
                height(style, value) style.height = Some(value);
                /// The share of the free space: with 1 and 2, the second gets twice as much.
                grow(style, value) style.grow = value;
                /// Space inside, on all sides.
                padding(style, value) style.padding = Edges { top: value, right: value, bottom: value, left: value };
                /// Space inside, to the left and to the right.
                padding_x(style, value) (style.padding.left, style.padding.right) = (value, value);
                /// Space inside, above and below.
                padding_y(style, value) (style.padding.top, style.padding.bottom) = (value, value);
                padding_top(style, value) style.padding.top = value;
                padding_bottom(style, value) style.padding.bottom = value;
                padding_left(style, value) style.padding.left = value;
                padding_right(style, value) style.padding.right = value;
                /// How thick the line around it is.
                border(style, value) style.border = value;
                corner_radius(style, value) style.corner_radius = value;
                /// Moves it to the right without moving others.
                offset_x(style, value) style.offset.0 = value;
                /// Moves it down without moving others.
                offset_y(style, value) style.offset.1 = value;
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

            /// Opens an address on a click.
            pub fn link(mut self, address: impl Into<String>) -> Self {
                self.0.style.link = Some(address.into());
                self
            }
        }
    )* };
}

macro_rules! holds {
    ($($name:ident)*) => { $(
        impl $name {
            pub fn child(mut self, child: impl IntoPdfView) -> Self {
                if let Kind::Column(children) | Kind::Row(children) | Kind::Group(children) = &mut self.0.kind {
                    push(children, child);
                }
                self
            }

            /// A string in `uxpdf!`: a [`Text`] with nothing else.
            pub fn text(self, text: impl Into<String>) -> Self {
                self.child(text.into())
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
    /// Letters, in as many lines as they need. A line break in the text begins a new one.
    Text, Kind::Text(Letters::default())
}
element! {
    /// A picture, from the contents of a JPEG or PNG file. With only a `width` or
    /// a `height` it keeps its shape.
    Image, Kind::Image(Cow::Borrowed(&[]))
}
element! {
    /// A line across, 1 point thick and light gray. `height` and `background` change it.
    Rule, Kind::Column(Vec::new()), Style {
        height: Some(1.0),
        background: Some(Color::LIGHT_GRAY),
        ..Style::default()
    }
}
element! {
    /// What follows begins on a new page.
    PageBreak, Kind::PageBreak
}
element! {
    /// Children of a component, or several elements that belong nowhere yet.
    Group, Kind::Group(Vec::new())
}

boxed! { View Row Text Image Rule }
holds! { View Row Group }

macro_rules! directions {
    ($($name:ident)*) => { $(
        impl $name {
            numbers! {
                /// Space between the children.
                gap(style, value) style.gap = value;
            }

            /// Where children stand across: `Stretch` in a `View` and `Start` in a `Row` without it.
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
directions! { View Row }

impl Text {
    fn letters(mut self, change: impl FnOnce(&mut Letters)) -> Self {
        if let Kind::Text(letters) = &mut self.0.kind {
            change(letters);
        }
        self
    }

    pub fn text(self, text: impl Into<String>) -> Self {
        self.letters(|letters| letters.text += &text.into())
    }

    /// In points; that of the document without it.
    pub fn font_size(self, size: impl Into<f64>) -> Self {
        self.letters(|letters| letters.size = Some(size.into()))
    }

    /// From one line to the next, in points; 1.35 times the size without it.
    pub fn line_height(self, height: impl Into<f64>) -> Self {
        self.letters(|letters| letters.line = Some(height.into()))
    }

    pub fn bold(self, bold: bool) -> Self {
        self.letters(|letters| letters.bold = bold)
    }

    pub fn italic(self, italic: bool) -> Self {
        self.letters(|letters| letters.italic = italic)
    }

    pub fn color(self, color: Color) -> Self {
        self.letters(|letters| letters.color = Some(color))
    }

    pub fn font(self, font: Font) -> Self {
        self.letters(|letters| letters.font = Some(font))
    }

    /// Where the lines stand in the width of the element.
    pub fn align(mut self, align: Align) -> Self {
        self.0.style.align = Some(align);
        self
    }
}

impl Image {
    /// The contents of the file: `include_bytes!("logo.png")`, or what `std::fs::read` gave.
    pub fn data(mut self, file: impl Into<Cow<'static, [u8]>>) -> Self {
        self.0.kind = Kind::Image(file.into());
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
        EachPage(Element { kind: Kind::EachPage(Box::new(content)), style: Style::default() })
    }

    /// The distance to the edge of the page, in points.
    pub fn inset(mut self, inset: impl Into<f64>) -> Self {
        let inset = inset.into();
        self.0.style.padding = Edges { top: inset, right: inset, bottom: inset, left: inset };
        self.0.style.keep_together = true;
        self
    }
}

impl IntoPdfView for EachPage {
    fn into_view(self) -> PdfView {
        PdfView(self.0)
    }
}
