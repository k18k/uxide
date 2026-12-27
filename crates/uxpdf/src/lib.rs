#![doc = include_str!("../README.md")]
#![cfg_attr(docsrs, feature(doc_cfg))]

// The code in the documentation is compiled too.
#[cfg(doctest)]
mod pages {
    macro_rules! pages {
        ($($name:ident)*) => { $(
            #[doc = include_str!(concat!("../docs/src/", stringify!($name), ".md"))]
            mod $name {}
        )* };
    }
    pages! { index start elements texts tables pages themes pictures data command wasm rust files templates compared }
}

mod archive;
mod codes;
mod deflate;
mod drawing;
mod file;
mod font;
mod image;
mod input;
mod layout;
mod numbers;
mod preview;
mod run;
mod secret;
mod table;
mod text;
mod theme;
mod view;
#[doc(hidden)]
pub mod wasm;

use std::path::{Path, PathBuf};

pub use font::Font;
#[cfg(feature = "json")]
pub use input::Json;
#[cfg(feature = "yaml")]
pub use input::Yaml;
pub use input::{FromInput, Generator, Make};
pub use numbers::Numbers;
pub use run::run;
#[doc(hidden)]
pub use secret::seed;
pub use theme::{Color, TableLook, Theme};
pub use uxpdf_macros::{component, generators, pdf, uxpdf};
pub use view::{
    Align, BarChart, BarCode, CheckBox, Children, Column, Columns, Contents, EachPage, Fit, Group, Heading, Image,
    IntoPdfView, IntoSpan, Justify, LineChart, List, PageBreak, PdfView, Place, QrCode, Row, Rule, Span, Svg, Table,
    TableHead, TableRow, Text, TextField, View,
};

use layout::{Layout, Mark};
use secret::Forbidden;
use view::{Edges, Element};

/// What a document needs: `use uxpdf::prelude::*;`
pub mod prelude {
    #[cfg(feature = "json")]
    pub use crate::Json;
    #[cfg(feature = "yaml")]
    pub use crate::Yaml;
    pub use crate::{
        Align, Children, Color, Column, Fit, Font, IntoPdfView, Justify, Numbers, PageSize, Pdf, PdfView, Place,
        TableLook, Theme, component, pdf, uxpdf,
    };
}

/// Why there is no PDF.
#[derive(Debug)]
pub enum Error {
    /// A file is not a font that can be used.
    Font(String),
    /// A picture cannot be shown.
    Image(String),
    /// The page is too small for what is on it.
    Layout(String),
    /// The data does not fit the document.
    Input(String),
    /// A file could not be read or written.
    File(std::io::Error),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Error::Font(why) => write!(f, "cannot use the font: {why}"),
            Error::Image(why) => write!(f, "cannot show the picture: {why}"),
            Error::Layout(why) => write!(f, "cannot lay out the document: {why}"),
            Error::Input(why) => write!(f, "cannot read the input: {why}"),
            Error::File(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Error::File(error)
    }
}

/// The size of a page, upright.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageSize {
    width: f64,
    height: f64,
}

impl PageSize {
    pub const A3: PageSize = PageSize::millimeters(297.0, 420.0);
    pub const A4: PageSize = PageSize::millimeters(210.0, 297.0);
    pub const A5: PageSize = PageSize::millimeters(148.0, 210.0);
    pub const LETTER: PageSize = PageSize::points(612.0, 792.0);
    pub const LEGAL: PageSize = PageSize::points(612.0, 1008.0);

    pub const fn millimeters(width: f64, height: f64) -> PageSize {
        PageSize::points(width * 72.0 / 25.4, height * 72.0 / 25.4)
    }

    pub const fn points(width: f64, height: f64) -> PageSize {
        PageSize { width, height }
    }
}

pub(crate) struct Setup {
    size: (f64, f64),
    margin: Edges,
    theme: Theme,
    title: Option<String>,
    author: Option<String>,
    subject: Option<String>,
    keywords: Option<String>,
    language: Option<String>,
    tagged: bool,
    archive: bool,
    accessible: bool,
    password: Option<String>,
    owner_password: Option<String>,
    forbidden: Forbidden,
    attachments: Vec<(String, Vec<u8>)>,
}

/// A document. A function with `#[pdf]` returns it, and its options, such as
/// `#[pdf(margin = 40)]`, are the methods here.
pub struct Pdf {
    name: String,
    view: Element,
    setup: Setup,
}

macro_rules! texts {
    ($($(#[$about:meta])* $name:ident)*) => { $(
        $(#[$about])*
        pub fn $name(mut self, text: impl Into<String>) -> Self {
            self.setup.$name = Some(text.into());
            self
        }
    )* };
}

macro_rules! margins {
    ($($(#[$about:meta])* $name:ident($edges:ident, $value:ident) $change:expr;)*) => { $(
        $(#[$about])*
        pub fn $name(mut self, margin: impl Into<f64>) -> Self {
            let ($edges, $value) = (&mut self.setup.margin, margin.into());
            $change;
            self
        }
    )* };
}

impl Pdf {
    /// A document without `#[pdf]`. The name is that of the file.
    pub fn new(name: impl Into<String>, view: impl IntoPdfView) -> Pdf {
        let PageSize { width, height } = PageSize::A4;
        let setup = Setup {
            size: (width, height),
            margin: Edges { top: 48.0, right: 48.0, bottom: 48.0, left: 48.0 },
            theme: Theme::default(),
            title: None,
            author: None,
            subject: None,
            keywords: None,
            language: None,
            tagged: true,
            archive: false,
            accessible: false,
            password: None,
            owner_password: None,
            forbidden: Forbidden::default(),
            attachments: Vec::new(),
        };
        Pdf { name: name.into(), view: view.into_view().inside(), setup }
    }

    /// A4 without it.
    pub fn size(mut self, size: PageSize) -> Self {
        self.setup.size = (size.width, size.height);
        self
    }

    /// Lays the page on its side. After `size`.
    pub fn landscape(mut self, landscape: bool) -> Self {
        let (width, height) = self.setup.size;
        if landscape {
            self.setup.size = (width.max(height), width.min(height));
        }
        self
    }

    margins! {
        /// The space around the content, in points; 48 without it.
        margin(edges, value) *edges = Edges { top: value, right: value, bottom: value, left: value };
        /// To the left and to the right.
        margin_x(edges, value) (edges.left, edges.right) = (value, value);
        /// Above and below, where the content of `EachPage` stands.
        margin_y(edges, value) (edges.top, edges.bottom) = (value, value);
        margin_top(edges, value) edges.top = value;
        margin_bottom(edges, value) edges.bottom = value;
        margin_left(edges, value) edges.left = value;
        margin_right(edges, value) edges.right = value;
    }

    /// The colors, the fonts and the sizes of the document.
    pub fn theme(mut self, theme: Theme) -> Self {
        self.setup.theme = theme;
        self
    }

    /// The font of the theme.
    pub fn font(mut self, font: Font) -> Self {
        self.setup.theme.font = font;
        self
    }

    /// The size of texts that name none, in points; 10.5 without it.
    pub fn font_size(mut self, size: impl Into<f64>) -> Self {
        self.setup.theme.font_size = size.into();
        self
    }

    /// The color of texts that name none.
    pub fn color(mut self, color: Color) -> Self {
        self.setup.theme.text = color;
        self
    }

    texts! {
        /// Shown by readers in place of the name of the file.
        title
        author
        /// What the document is about, for programs that sort files.
        subject
        /// Separated by commas.
        keywords
        /// The language of the texts, such as `pl`, for programs that read them aloud.
        language
        /// The file opens only with this password. It is encrypted with AES-256.
        password
        /// With this one a reader may do everything, also what is forbidden.
        owner_password
    }

    /// Readers do not print it without the password of the owner. This, and the two
    /// below, are requests to the reader and no lock.
    pub fn forbid_printing(mut self, forbid: bool) -> Self {
        self.setup.forbidden.printing = forbid;
        self
    }

    pub fn forbid_copying(mut self, forbid: bool) -> Self {
        self.setup.forbidden.copying = forbid;
        self
    }

    pub fn forbid_changing(mut self, forbid: bool) -> Self {
        self.setup.forbidden.changing = forbid;
        self
    }

    /// The parts of the document, such as headings, tables and lists, for programs that
    /// read it aloud and for search. It is on; without it the file is smaller.
    pub fn tagged(mut self, tagged: bool) -> Self {
        self.setup.tagged = tagged;
        self
    }

    /// Makes a file for archives, PDF/A-3b, which looks the same in many years.
    pub fn archive(mut self, archive: bool) -> Self {
        self.setup.archive = archive;
        self
    }

    /// Says that the file is accessible, PDF/UA-1. It needs a `title` and a `language`,
    /// and an `alt` for each picture that says something.
    pub fn accessible(mut self, accessible: bool) -> Self {
        self.setup.accessible = accessible;
        self
    }

    /// Puts another file into this one. A `factur-x.xml` in a document with `archive` makes
    /// it an electronic invoice (Factur-X, ZUGFeRD).
    pub fn attach(mut self, name: impl Into<String>, data: impl Into<Vec<u8>>) -> Self {
        self.setup.attachments.push((name.into(), data.into()));
        self
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    fn check(&self) -> Result<(), Error> {
        let setup = &self.setup;
        let wrong = |what: &str| Err(Error::Layout(what.into()));
        let (width, height) = setup.size;
        // The limits of the format, without which readers do not open the file.
        if !(3.0..=14_400.0).contains(&width) || !(3.0..=14_400.0).contains(&height) {
            return wrong("a page has from 3 to 14,400 points on each side");
        }
        if setup.archive && (setup.password.is_some() || setup.owner_password.is_some()) {
            return wrong("a file for archives cannot have a password");
        }
        if setup.accessible && (setup.title.is_none() || setup.language.is_none() || !setup.tagged) {
            return wrong("an accessible document needs a `title` and a `language`, and cannot be without `tagged`");
        }
        Ok(())
    }

    /// Lays the document out. Tests look at the result; for the file alone there
    /// are `bytes` and `save`.
    pub fn render(&self) -> Result<Rendered, Error> {
        self.check()?;
        let layout = Layout::new(&self.setup, &self.view)?;
        let bytes = file::write(&self.setup, &layout)?;
        let mut texts: Vec<Vec<String>> = Vec::new();
        for page in &layout.pages {
            let mut lines: Vec<String> = Vec::new();
            for drawn in page {
                if let Mark::Line(line) = &drawn.mark {
                    let text: String = line.glyphs.iter().map(|(_, letter, _)| *letter).collect();
                    match lines.last_mut() {
                        Some(last) if line.joins => *last += &text,
                        _ => lines.push(text),
                    }
                }
            }
            texts.push(lines);
        }
        let mut warnings: Vec<String> = layout.warnings.iter().cloned().collect();
        let marks = || layout.pages.iter().flatten().map(|drawn| &drawn.mark);
        if (self.setup.archive || self.setup.accessible)
            && warnings.iter().any(|warning| warning.starts_with("the font has no"))
        {
            warnings.push(
                "with letters that no font has, this is not a valid file for archives or an accessible one".into(),
            );
        }
        if self.setup.archive {
            if marks().any(|mark| matches!(mark, Mark::Field { .. })) {
                warnings.push("fields to fill in are not allowed in a file for archives".into());
            }
            if layout.pictures.iter().any(|(_, _, picture)| matches!(picture.kind, image::Kind::JpegForPrint)) {
                warnings.push(
                    "a JPEG has the colors of printers (CMYK), which this file for archives does not allow".into(),
                );
            }
        }
        Ok(Rendered { bytes, texts, warnings })
    }

    /// Each page as an SVG, to show it in a web page or to compare it in a test.
    pub fn svg(&self) -> Result<Vec<String>, Error> {
        self.check()?;
        let layout = Layout::new(&self.setup, &self.view)?;
        Ok((0..layout.pages.len()).filter_map(|page| preview::svg(&layout, page)).collect())
    }

    /// The contents of the file.
    pub fn bytes(&self) -> Result<Vec<u8>, Error> {
        Ok(self.render()?.bytes)
    }

    /// Writes the file. For a folder, the file in it has the name of the document.
    pub fn save(&self, path: impl AsRef<Path>) -> Result<PathBuf, Error> {
        let mut path = path.as_ref().to_path_buf();
        if path.is_dir() {
            path.push(format!("{}.pdf", self.name));
        }
        std::fs::write(&path, self.bytes()?)?;
        Ok(path)
    }
}

/// A document on its pages.
pub struct Rendered {
    bytes: Vec<u8>,
    texts: Vec<Vec<String>>,
    warnings: Vec<String>,
}

impl Rendered {
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// How many pages there are.
    pub fn pages(&self) -> usize {
        self.texts.len()
    }

    /// The lines of a page, in the order they are drawn. The first page is 1, as
    /// in `EachPage`.
    pub fn lines(&self, page: usize) -> &[String] {
        page.checked_sub(1).and_then(|index| self.texts.get(index)).map_or(&[], Vec::as_slice)
    }

    /// What will not look as it should, such as a letter that the font does not have.
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }
}

// The macros write `::uxpdf`, also in the tests here.
#[cfg(test)]
pub extern crate self as uxpdf;
#[cfg(test)]
mod tests;
