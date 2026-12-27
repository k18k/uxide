//! Runs the code of a document without compiling it.
//!
//! It reads Rust with the parser of the macros and goes through it step by step. It
//! knows the part of Rust that documents need, and says so where that ends. Its
//! tests compare the files with those that the compiled code makes.

#[path = "../../../uxpdf-macros/src/elements.rs"]
#[allow(dead_code)]
mod elements;
mod format;
pub mod neat;
mod run;
mod value;
mod views;

use proc_macro2::Span;

/// Why there is no document, and where.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub message: String,
    /// The first is 1.
    pub line: usize,
    pub column: usize,
    pub end_line: usize,
    pub end_column: usize,
}

impl Problem {
    fn new(span: Span, message: impl Into<String>) -> Problem {
        let (start, end) = (span.start(), span.end());
        Problem {
            message: message.into(),
            line: start.line,
            column: start.column + 1,
            end_line: end.line,
            end_column: end.column + 1,
        }
    }
}

impl From<syn::Error> for Problem {
    fn from(error: syn::Error) -> Problem {
        Problem::new(error.span(), error.to_string())
    }
}

/// A document that is ready.
pub struct Made {
    pub name: String,
    pub bytes: Vec<u8>,
    /// Each page as an SVG.
    pub pages: Vec<String>,
    pub warnings: Vec<String>,
}

/// Makes the first function with `#[pdf]` in the code, with this data.
pub fn make(code: &str, data: &str) -> Result<Made, Problem> {
    let program = run::Program::read(code)?;
    let pdf = program.make(data)?;
    let wrong = |error: uxpdf::Error| Problem::new(Span::call_site(), error.to_string());
    let rendered = pdf.render();
    if let Some(problem) = program.late.borrow_mut().take() {
        return Err(problem);
    }
    let rendered = rendered.map_err(wrong)?;
    Ok(Made {
        name: pdf.name().into(),
        bytes: rendered.bytes().to_vec(),
        pages: pdf.svg().map_err(wrong)?,
        warnings: rendered.warnings().to_vec(),
    })
}

/// A piece of the documentation: the inside of `uxpdf!` on a page of its own.
pub fn piece(code: &str) -> Result<Made, Problem> {
    if code.contains("#[pdf") {
        return make(code, "");
    }
    // On the first line, so that the places in messages are off by one line only.
    let inside = if code.contains("uxpdf! {") { code.to_string() } else { format!("uxpdf! {{ {code} }}") };
    make(&format!("#[pdf] fn Piece() {{\n{inside}\n}}"), "")
}
