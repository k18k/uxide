#![doc = include_str!("../README.md")]
#![cfg_attr(docsrs, feature(doc_cfg))]

mod deflate;
mod file;
mod font;
mod image;
mod input;
mod layout;
mod run;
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
pub use run::run;
pub use uxpdf_macros::{component, generators, pdf, uxpdf};
pub use view::{
    Align, Children, Color, EachPage, Group, Image, IntoPdfView, Justify, PageBreak, PdfView, Place, Row, Rule, Text,
    View,
};

use layout::{Layout, Mark};
use view::Element;

/// What a document needs: `use uxpdf::prelude::*;`
pub mod prelude {
    #[cfg(feature = "json")]
    pub use crate::Json;
    #[cfg(feature = "yaml")]
    pub use crate::Yaml;
    pub use crate::{
        Align, Children, Color, Font, IntoPdfView, Justify, PageSize, Pdf, PdfView, Place, component, pdf, uxpdf,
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
    margin: f64,
    font: Font,
    font_size: f64,
    color: Color,
    title: Option<String>,
    author: Option<String>,
    language: Option<String>,
}

/// A document. A function with `#[pdf]` returns it, and its options, such as
/// `#[pdf(margin = 40)]`, are the methods here.
pub struct Pdf {
    name: String,
    view: Element,
    setup: Setup,
}

impl Pdf {
    /// A document without `#[pdf]`. The name is that of the file.
    pub fn new(name: impl Into<String>, view: impl IntoPdfView) -> Pdf {
        let PageSize { width, height } = PageSize::A4;
        let setup = Setup {
            size: (width, height),
            margin: 48.0,
            font: Font::default(),
            font_size: 11.0,
            color: Color::BLACK,
            title: None,
            author: None,
            language: None,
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

    /// The space around the content, in points; 48 without it.
    pub fn margin(mut self, margin: impl Into<f64>) -> Self {
        self.setup.margin = margin.into();
        self
    }

    pub fn font(mut self, font: Font) -> Self {
        self.setup.font = font;
        self
    }

    /// The size of texts that name none, in points; 11 without it.
    pub fn font_size(mut self, size: impl Into<f64>) -> Self {
        self.setup.font_size = size.into();
        self
    }

    /// The color of texts that name none.
    pub fn color(mut self, color: Color) -> Self {
        self.setup.color = color;
        self
    }

    /// Shown by readers in place of the name of the file.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.setup.title = Some(title.into());
        self
    }

    pub fn author(mut self, author: impl Into<String>) -> Self {
        self.setup.author = Some(author.into());
        self
    }

    /// The language of the texts, such as `pl`, for programs that read them aloud.
    pub fn language(mut self, language: impl Into<String>) -> Self {
        self.setup.language = Some(language.into());
        self
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// Lays the document out. Tests look at the result; for the file alone there
    /// are `bytes` and `save`.
    pub fn render(&self) -> Result<Rendered, Error> {
        let layout = Layout::new(&self.setup, &self.view)?;
        let bytes = file::write(&self.setup, &layout);
        let text = |mark: &Mark| if let Mark::Line { text, .. } = mark { Some(text.clone()) } else { None };
        let texts = layout.pages.iter().map(|page| page.iter().filter_map(text).collect()).collect();
        Ok(Rendered { bytes, texts, warnings: layout.warnings.into_iter().collect() })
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
