//! What code can calculate with.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use uxpdf::{Color, Column, Numbers, PageSize, PdfView, Theme};

use crate::run::Scope;

#[derive(Clone)]
pub enum Value {
    Unit,
    Bool(bool),
    Int(i64),
    Float(f64),
    Char(char),
    Text(Rc<str>),
    Bytes(&'static [u8]),
    /// A `Vec`, an array or a slice, and also an iterator.
    List(Rc<Vec<Value>>),
    Tuple(Rc<Vec<Value>>),
    Struct(Rc<BTreeMap<String, Value>>),
    Option(Option<Rc<Value>>),
    /// `Place::Center`, and the names of the `enum`s in the code.
    Name(Rc<str>),
    Color(Color),
    Column(Column),
    Theme(Rc<Theme>),
    Numbers(Numbers),
    PageSize(PageSize),
    /// It can be used once, as in Rust.
    View(Rc<RefCell<Option<PdfView>>>),
    Closure(Rc<syn::ExprClosure>, Scope),
}

impl Value {
    pub fn text(text: impl AsRef<str>) -> Value {
        Value::Text(text.as_ref().into())
    }

    pub fn list(list: impl IntoIterator<Item = Value>) -> Value {
        Value::List(Rc::new(list.into_iter().collect()))
    }

    pub fn option(value: Option<Value>) -> Value {
        Value::Option(value.map(Rc::new))
    }

    pub fn view(view: PdfView) -> Value {
        Value::View(Rc::new(RefCell::new(Some(view))))
    }

    /// What it is, for messages.
    pub fn kind(&self) -> &'static str {
        match self {
            Value::Unit => "nothing",
            Value::Bool(_) => "`true` or `false`",
            Value::Int(_) => "a whole number",
            Value::Float(_) => "a number with decimals",
            Value::Char(_) => "a letter",
            Value::Text(_) => "a text",
            Value::Bytes(_) => "bytes",
            Value::List(_) => "a list",
            Value::Tuple(_) => "a tuple",
            Value::Struct(_) => "a struct",
            Value::Option(_) => "an `Option`",
            Value::Name(_) => "a name of an `enum`",
            Value::Color(_) => "a `Color`",
            Value::Column(_) => "a `Column`",
            Value::Theme(_) => "a `Theme`",
            Value::Numbers(_) => "`Numbers`",
            Value::PageSize(_) => "a `PageSize`",
            Value::View(_) => "a view",
            Value::Closure(..) => "a function",
        }
    }

    pub fn same(&self, other: &Value) -> Option<bool> {
        Some(match (self, other) {
            (Value::Unit, Value::Unit) => true,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Int(a), Value::Int(b)) => a == b,
            (Value::Float(a), Value::Float(b)) => a == b,
            (Value::Char(a), Value::Char(b)) => a == b,
            (Value::Text(a), Value::Text(b)) => a == b,
            (Value::Name(a), Value::Name(b)) => a == b,
            (Value::Color(a), Value::Color(b)) => a == b,
            (Value::Option(a), Value::Option(b)) => match (a, b) {
                (Some(a), Some(b)) => a.same(b)?,
                (None, None) => true,
                _ => false,
            },
            (Value::List(a), Value::List(b)) | (Value::Tuple(a), Value::Tuple(b)) => {
                a.len() == b.len()
                    && a.iter()
                        .zip(b.iter())
                        .map(|(a, b)| a.same(b))
                        .collect::<Option<Vec<_>>>()?
                        .iter()
                        .all(|same| *same)
            }
            _ => return None,
        })
    }

    pub fn order(&self, other: &Value) -> Option<std::cmp::Ordering> {
        match (self, other) {
            (Value::Int(a), Value::Int(b)) => Some(a.cmp(b)),
            (Value::Float(a), Value::Float(b)) => a.partial_cmp(b),
            (Value::Text(a), Value::Text(b)) => Some(a.cmp(b)),
            (Value::Char(a), Value::Char(b)) => Some(a.cmp(b)),
            (Value::Bool(a), Value::Bool(b)) => Some(a.cmp(b)),
            _ => None,
        }
    }
}
