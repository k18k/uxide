//! Goes through the code of a document.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::rc::{Rc, Weak};

use proc_macro2::Span;
use syn::parse::Parser;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::{BinOp, Block, Expr, Fields, FnArg, Item, ItemFn, Lit, Pat, Stmt, Token, Type, UnOp};
use uxpdf::{Color, Column, Numbers, PageSize, PdfView, Theme};
use uxv::Json as Data;

use crate::Problem;
use crate::elements::Items;
use crate::value::Value;

pub type Done<T> = Result<T, Problem>;

/// The names that code can use at a place.
#[derive(Clone, Default)]
pub struct Scope(Vec<(String, Rc<RefCell<Value>>)>);

impl Scope {
    pub fn add(&mut self, name: impl Into<String>, value: Value) {
        self.0.push((name.into(), Rc::new(RefCell::new(value))));
    }

    fn find(&self, name: &str) -> Option<&Rc<RefCell<Value>>> {
        self.0.iter().rev().find(|(known, _)| known == name).map(|(_, value)| value)
    }
}

/// Why a function ends before its last line.
enum Stop {
    Problem(Problem),
    Return(Value),
    Break,
    Continue,
}

impl From<Problem> for Stop {
    fn from(problem: Problem) -> Stop {
        Stop::Problem(problem)
    }
}

type Step<T> = Result<T, Stop>;

struct Structure {
    fields: Vec<(String, Type, bool)>,
    is_loose: bool,
}

pub struct Program {
    /// Itself, for pages that are made after the code has ended.
    pub me: Weak<Program>,
    functions: HashMap<String, Rc<ItemFn>>,
    pub components: Vec<String>,
    structs: HashMap<String, Structure>,
    enums: HashMap<String, Vec<String>>,
    constants: HashMap<String, Rc<Expr>>,
    document: Option<String>,
    /// The contents of each macro, read once.
    pub read: RefCell<HashMap<*const syn::Macro, Rc<Items>>>,
    /// Ends code that would run forever.
    steps: Cell<usize>,
    depth: Cell<usize>,
    /// What went wrong while a page was made, after the code itself had ended.
    pub late: RefCell<Option<Problem>>,
}

const MOST_STEPS: usize = 3_000_000;

fn unknown(span: Span, what: &str) -> Problem {
    Problem::new(span, format!("the playground does not know {what}. In a project, all of Rust works"))
}

impl Program {
    pub fn read(code: &str) -> Done<Rc<Program>> {
        let file = syn::parse_file(code)?;
        let mut program = Program {
            me: Weak::new(),
            functions: HashMap::new(),
            components: Vec::new(),
            structs: HashMap::new(),
            enums: HashMap::new(),
            constants: HashMap::new(),
            document: None,
            read: RefCell::default(),
            steps: Cell::new(0),
            depth: Cell::new(0),
            late: RefCell::default(),
        };
        for item in file.items {
            match item {
                Item::Fn(function) => {
                    let name = function.sig.ident.to_string();
                    let has = |wanted: &str| {
                        function
                            .attrs
                            .iter()
                            .any(|attribute| attribute.path().segments.last().is_some_and(|last| last.ident == wanted))
                    };
                    if has("component") {
                        program.components.push(name.clone());
                    }
                    if has("pdf") && program.document.is_none() {
                        program.document = Some(name.clone());
                    }
                    program.functions.insert(name, Rc::new(function));
                }
                Item::Struct(item) => {
                    let Fields::Named(fields) = &item.fields else {
                        return Err(unknown(item.span(), "a `struct` without names for its fields"));
                    };
                    let mut read = Vec::new();
                    for field in &fields.named {
                        let has_default = attributes(&field.attrs, "default")?;
                        let name = field.ident.as_ref().map(ToString::to_string).unwrap_or_default();
                        read.push((name, field.ty.clone(), has_default));
                    }
                    let is_loose = attributes(&item.attrs, "loose")?;
                    program.structs.insert(item.ident.to_string(), Structure { fields: read, is_loose });
                }
                Item::Enum(item) => {
                    let names = item.variants.iter().map(|variant| variant.ident.to_string()).collect();
                    program.enums.insert(item.ident.to_string(), names);
                }
                Item::Const(item) => {
                    program.constants.insert(item.ident.to_string(), Rc::new(*item.expr));
                }
                Item::Static(item) => {
                    program.constants.insert(item.ident.to_string(), Rc::new(*item.expr));
                }
                Item::Use(_) => {}
                Item::Macro(item) if item.mac.path.segments.last().is_some_and(|last| last.ident == "generators") => {}
                other => return Err(unknown(other.span(), "this")),
            }
        }
        Ok(Rc::new_cyclic(|me| {
            program.me = me.clone();
            program
        }))
    }

    pub fn make(self: &Rc<Self>, data: &str) -> Done<uxpdf::Pdf> {
        let nowhere = Span::call_site();
        let Some(name) = &self.document else {
            return Err(Problem::new(nowhere, "there is no document: write `#[pdf]` before a function"));
        };
        let function = self.functions[name].clone();
        let mut scope = Scope::default();
        if let Some(FnArg::Typed(input)) = function.sig.inputs.first() {
            let value = self.input(&input.ty, data)?;
            self.bind(&input.pat, value, &mut scope)?;
        }
        let mut options = Vec::new();
        let mut title = None;
        for attribute in &function.attrs {
            if !attribute.path().segments.last().is_some_and(|last| last.ident == "pdf") {
                continue;
            }
            let syn::Meta::List(list) = &attribute.meta else { continue };
            let parser = Punctuated::<syn::MetaNameValue, Token![,]>::parse_terminated;
            for option in parser.parse2(list.tokens.clone())? {
                let Some(name) = option.path.get_ident().cloned() else { continue };
                if name == "name" {
                    title = Some(match &option.value {
                        Expr::Lit(literal) => match &literal.lit {
                            Lit::Str(text) => text.value(),
                            _ => return Err(Problem::new(literal.span(), "the name of a document is a word")),
                        },
                        other => quote::quote!(#other).to_string(),
                    });
                    continue;
                }
                let value = self.plain(&option.value, &mut scope)?;
                options.push((name, value));
            }
        }
        // The same order as in the macro.
        options.sort_by_key(|(name, _)| match name.to_string().as_str() {
            "theme" => 0,
            "size" => 1,
            "margin" => 2,
            _ => 3,
        });
        let view = match self.block(&function.block, &mut scope) {
            Ok(value) | Err(Stop::Return(value)) => self.view(value, function.block.span())?,
            Err(Stop::Problem(problem)) => return Err(problem),
            Err(_) => return Err(Problem::new(function.span(), "`break` stands outside of a loop")),
        };
        let mut pdf = uxpdf::Pdf::new(title.unwrap_or_else(|| snake(name)), view);
        for (name, value) in options {
            pdf = crate::views::option(pdf, &name, value)?;
        }
        Ok(pdf)
    }

    // --- Data ---

    fn input(&self, ty: &Type, data: &str) -> Done<Value> {
        let wrong = |message: String| Problem::new(Span::call_site(), message);
        let Type::Path(path) = ty else { return Err(unknown(ty.span(), "this kind of input")) };
        let last = path.path.segments.last().expect("a path has a part");
        let inner = |segment: &syn::PathSegment| match &segment.arguments {
            syn::PathArguments::AngleBracketed(arguments) => {
                arguments.args.iter().find_map(|argument| match argument {
                    syn::GenericArgument::Type(ty) => Some(ty.clone()),
                    _ => None,
                })
            }
            _ => None,
        };
        let read = match last.ident.to_string().as_str() {
            "String" => return Ok(Value::text(data)),
            "Json" => Data::parse(data).map_err(|errors| wrong(format!("cannot read the input: {errors}")))?,
            _ => return Err(unknown(ty.span(), "this kind of input: take `Json<…>` or `String`")),
        };
        let ty = inner(last).ok_or_else(|| Problem::new(ty.span(), "say what is in it: `Json<Input>`"))?;
        self.typed(&ty, &read, "").map_err(|message| wrong(format!("cannot read the input: {message}")))
    }

    /// Data as a type of the code wants it, as uxv does it.
    fn typed(&self, ty: &Type, data: &Data<'_>, place: &str) -> Result<Value, String> {
        let at = if place.is_empty() { String::new() } else { format!(" in `{place}`") };
        if let Type::Reference(reference) = ty {
            return self.typed(&reference.elem, data, place);
        }
        let Type::Path(path) = ty else { return Err(format!("this type is not known{at}")) };
        let last = path.path.segments.last().ok_or("a type has a name")?;
        let name = last.ident.to_string();
        let inner = || match &last.arguments {
            syn::PathArguments::AngleBracketed(arguments) => {
                arguments.args.iter().rev().find_map(|argument| match argument {
                    syn::GenericArgument::Type(ty) => Some(ty.clone()),
                    _ => None,
                })
            }
            _ => None,
        };
        let expected = |what: &str| Err(format!("expected {what}{at}, not `{data}`"));
        match name.as_str() {
            "f64" | "f32" => data.as_number().map(Value::Float).map_or_else(|| expected("a number"), Ok),
            "u8" | "u16" | "u32" | "u64" | "usize" => data
                .as_number::<u64>()
                .map(|number| Value::Int(number as i64))
                .map_or_else(|| expected("a whole number"), Ok),
            "i8" | "i16" | "i32" | "i64" | "isize" => {
                data.as_number().map(Value::Int).map_or_else(|| expected("a whole number"), Ok)
            }
            "bool" => data.as_bool().map(Value::Bool).map_or_else(|| expected("`true` or `false`"), Ok),
            "String" | "str" => data.as_text().map(Value::text).map_or_else(|| expected("a text"), Ok),
            "Color" => match data.as_text() {
                Some(text) => Color::parse(text).map(Value::Color).map_err(|error| error.to_string()),
                None => expected("a color such as \"#D9480F\""),
            },
            "Theme" => <Theme as uxv::Uxv>::from_value(data.clone())
                .map(|theme| Value::Theme(Rc::new(theme)))
                .map_err(|errors| format!("{errors}{at}")),
            "Option" => match (data, inner()) {
                (Data::Null, _) => Ok(Value::Option(None)),
                (_, Some(ty)) => Ok(Value::option(Some(self.typed(&ty, data, place)?))),
                _ => Err("say what is in the `Option`".into()),
            },
            "Vec" => match (data, inner()) {
                (Data::List(list), Some(ty)) => {
                    let list = list
                        .iter()
                        .enumerate()
                        .map(|(index, data)| self.typed(&ty, data, &format!("{place}[{index}]")));
                    Ok(Value::List(Rc::new(list.collect::<Result<_, _>>()?)))
                }
                _ => expected("a list"),
            },
            _ => {
                if let Some(names) = self.enums.get(&name) {
                    let text = data.as_text().unwrap_or_default();
                    let known = names.iter().find(|known| *known == text || snake(known) == text);
                    return known
                        .map(|known| Value::Name(format!("{name}::{known}").into()))
                        .map_or_else(|| expected("one of its names"), Ok);
                }
                let Some(structure) = self.structs.get(&name) else {
                    return Err(format!("the type `{name}` is not known{at}"));
                };
                let Data::Object(fields) = data else { return expected("an object") };
                let known = |key: &str| structure.fields.iter().any(|(own, ..)| own == key);
                if let Some((key, _)) = fields.iter().find(|(key, _)| !structure.is_loose && !known(key)) {
                    return Err(format!("{key} is not known{}", if at.is_empty() { " here" } else { &at }));
                }
                let mut value = BTreeMap::new();
                for (field, ty, has_default) in &structure.fields {
                    let place = if place.is_empty() { field.clone() } else { format!("{place}.{field}") };
                    let is_option = matches!(ty, Type::Path(path) if path.path.segments.last().is_some_and(|last| last.ident == "Option"));
                    let read = match data.get(field) {
                        Some(data) => self.typed(ty, data, &place)?,
                        None if is_option => Value::Option(None),
                        None if *has_default => empty(ty).ok_or(format!("`{place}` has no default"))?,
                        None => return Err(format!("{place} is missing")),
                    };
                    value.insert(field.clone(), read);
                }
                Ok(Value::Struct(Rc::new(value)))
            }
        }
    }

    // --- Names and patterns ---

    pub fn name(&self, name: &str, scope: &Scope) -> Option<Value> {
        if let Some(value) = scope.find(name) {
            return Some(value.borrow().clone());
        }
        let constant = self.constants.get(name)?.clone();
        self.plain(&constant, &mut Scope::default()).ok()
    }

    pub fn field(&self, value: &Value, name: &str, span: Span) -> Done<Value> {
        let missing = || Problem::new(span, format!("{} has no field `{name}`", value.kind()));
        match value {
            Value::Struct(fields) => fields.get(name).cloned().ok_or_else(missing),
            Value::Tuple(parts) => {
                name.parse::<usize>().ok().and_then(|index| parts.get(index)).cloned().ok_or_else(missing)
            }
            // `Json(input)` has its value under 0.
            _ if name == "0" => Ok(value.clone()),
            _ => Err(missing()),
        }
    }

    pub fn bind(&self, pattern: &Pat, value: Value, scope: &mut Scope) -> Done<()> {
        if self.fits(pattern, &value, scope)? {
            Ok(())
        } else {
            Err(Problem::new(pattern.span(), "the value does not fit this pattern"))
        }
    }

    /// Whether a value fits, with the names that it gets then.
    pub fn fits(&self, pattern: &Pat, value: &Value, scope: &mut Scope) -> Done<bool> {
        match pattern {
            Pat::Wild(_) | Pat::Rest(_) => Ok(true),
            Pat::Ident(name) => {
                if name.ident == "None" {
                    return Ok(matches!(value, Value::Option(None)));
                }
                if let Some((_, inner)) = &name.subpat {
                    let fits = self.fits(inner, value, scope)?;
                    scope.add(name.ident.to_string(), value.clone());
                    return Ok(fits);
                }
                if self.constants.contains_key(&name.ident.to_string()) {
                    let constant = self.name(&name.ident.to_string(), &Scope::default());
                    return Ok(constant.and_then(|constant| constant.same(value)).unwrap_or(false));
                }
                scope.add(name.ident.to_string(), value.clone());
                Ok(true)
            }
            Pat::Reference(reference) => self.fits(&reference.pat, value, scope),
            Pat::Paren(inner) => self.fits(&inner.pat, value, scope),
            Pat::Type(typed) => self.fits(&typed.pat, value, scope),
            Pat::Or(or) => {
                for case in &or.cases {
                    if self.fits(case, value, scope)? {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
            Pat::Tuple(tuple) => match value {
                Value::Tuple(parts) if parts.len() == tuple.elems.len() => {
                    for (pattern, part) in tuple.elems.iter().zip(parts.iter()) {
                        if !self.fits(pattern, part, scope)? {
                            return Ok(false);
                        }
                    }
                    Ok(true)
                }
                _ => Err(Problem::new(pattern.span(), format!("this is {}", value.kind()))),
            },
            Pat::TupleStruct(tuple) => {
                let name = tuple.path.segments.last().map(|last| last.ident.to_string()).unwrap_or_default();
                match (name.as_str(), value, tuple.elems.first()) {
                    ("Some", Value::Option(Some(value)), Some(inner)) => self.fits(inner, value, scope),
                    ("Some", Value::Option(None), _) => Ok(false),
                    ("Json" | "Yaml", _, Some(inner)) => self.fits(inner, value, scope),
                    _ => Err(unknown(pattern.span(), "this pattern")),
                }
            }
            Pat::Struct(structure) => {
                for field in &structure.fields {
                    let syn::Member::Named(name) = &field.member else {
                        return Err(unknown(field.span(), "this pattern"));
                    };
                    let part = self.field(value, &name.to_string(), field.span())?;
                    if !self.fits(&field.pat, &part, scope)? {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            Pat::Slice(slice) => match value {
                Value::List(list) if list.len() == slice.elems.len() => {
                    for (pattern, part) in slice.elems.iter().zip(list.iter()) {
                        if !self.fits(pattern, part, scope)? {
                            return Ok(false);
                        }
                    }
                    Ok(true)
                }
                _ => Ok(false),
            },
            Pat::Lit(literal) => {
                let wanted = literal_value(&literal.lit)?;
                wanted.same(value).ok_or_else(|| Problem::new(pattern.span(), format!("this is {}", value.kind())))
            }
            Pat::Path(path) => {
                let wanted = self.path(&path.path, scope, path.span())?;
                Ok(wanted.same(value).unwrap_or(false))
            }
            Pat::Range(range) => {
                let mut empty = Scope::default();
                let start = range.start.as_ref().map(|start| self.plain(start, &mut empty)).transpose()?;
                let end = range.end.as_ref().map(|end| self.plain(end, &mut empty)).transpose()?;
                let is_closed = matches!(range.limits, syn::RangeLimits::Closed(_));
                let after = start.is_none_or(|start| start.order(value).is_some_and(|order| order.is_le()));
                let before = end.is_none_or(|end| {
                    value.order(&end).is_some_and(|order| if is_closed { order.is_le() } else { order.is_lt() })
                });
                Ok(after && before)
            }
            Pat::Guard(guarded) => Ok(self.fits(&guarded.pat, value, scope)? && self.condition(&guarded.guard, scope)?),
            other => Err(unknown(other.span(), "this pattern")),
        }
    }

    // --- Code ---

    /// An expression that neither returns nor breaks.
    pub fn plain(&self, expr: &Expr, scope: &mut Scope) -> Done<Value> {
        match self.expr(expr, scope) {
            Ok(value) => Ok(value),
            Err(Stop::Problem(problem)) => Err(problem),
            Err(_) => Err(unknown(expr.span(), "`return`, `break` or `continue` at this place")),
        }
    }

    pub fn condition(&self, expr: &Expr, scope: &mut Scope) -> Done<bool> {
        match self.plain(expr, scope)? {
            Value::Bool(value) => Ok(value),
            other => Err(Problem::new(
                expr.span(),
                format!("a condition is `true` or `false`, and this is {}", other.kind()),
            )),
        }
    }

    pub fn block_value(&self, block: &Block, scope: &mut Scope) -> Done<Value> {
        match self.block(block, scope) {
            Ok(value) => Ok(value),
            Err(Stop::Problem(problem)) => Err(problem),
            Err(_) => Err(unknown(block.span(), "`return` at this place")),
        }
    }

    fn block(&self, block: &Block, scope: &mut Scope) -> Step<Value> {
        let names = scope.0.len();
        let mut last = Value::Unit;
        for statement in &block.stmts {
            last = Value::Unit;
            match statement {
                Stmt::Local(local) => {
                    let Some(init) = &local.init else {
                        return Err(unknown(local.span(), "a `let` without a value").into());
                    };
                    let mut value = self.expr(&init.expr, scope)?;
                    if let Pat::Type(typed) = &local.pat {
                        value = self.as_type(value, &typed.ty);
                    }
                    let mut inner = scope.clone();
                    if self.fits(&local.pat, &value, &mut inner)? {
                        *scope = inner;
                    } else if let Some((_, otherwise)) = &init.diverge {
                        self.expr(otherwise, scope)?;
                    } else {
                        return Err(Problem::new(local.pat.span(), "the value does not fit this pattern").into());
                    }
                }
                Stmt::Expr(expr, semi) => {
                    let value = self.expr(expr, scope)?;
                    last = if semi.is_some() { Value::Unit } else { value };
                }
                Stmt::Macro(call) => {
                    let value = self.macro_call(&call.mac, scope)?;
                    last = if call.semi_token.is_some() { Value::Unit } else { value };
                }
                Stmt::Item(item) => {
                    return Err(unknown(item.span(), "a function or a type inside of a function").into());
                }
            }
        }
        scope.0.truncate(names);
        Ok(last)
    }

    /// `let total: f64 = …`: the type can decide what a whole number is.
    fn as_type(&self, value: Value, ty: &Type) -> Value {
        match (&value, ty) {
            (Value::Int(0), Type::Path(path)) if path.path.is_ident("f64") => Value::Float(0.0),
            _ => value,
        }
    }

    fn list(&self, value: Value, span: Span) -> Done<Rc<Vec<Value>>> {
        match value {
            Value::List(list) => Ok(list),
            Value::Option(value) => Ok(Rc::new(value.into_iter().map(|value| (*value).clone()).collect())),
            other => Err(Problem::new(span, format!("this is {}, and not a list", other.kind()))),
        }
    }

    pub fn items(&self, expr: &Expr, scope: &mut Scope) -> Done<Rc<Vec<Value>>> {
        let value = self.plain(expr, scope)?;
        self.list(value, expr.span())
    }

    fn expr(&self, expr: &Expr, scope: &mut Scope) -> Step<Value> {
        self.steps.set(self.steps.get() + 1);
        if self.steps.get() > MOST_STEPS {
            return Err(Problem::new(
                expr.span(),
                "this takes too long: the playground stops after three million steps",
            )
            .into());
        }
        let span = expr.span();
        match expr {
            Expr::Lit(literal) => Ok(literal_value(&literal.lit)?),
            Expr::Path(path) => Ok(self.path(&path.path, scope, span)?),
            Expr::Paren(inner) => self.expr(&inner.expr, scope),
            Expr::Group(inner) => self.expr(&inner.expr, scope),
            Expr::Reference(reference) => self.expr(&reference.expr, scope),
            Expr::Block(block) => self.block(&block.block, scope),
            Expr::Field(field) => {
                let value = self.expr(&field.base, scope)?;
                let name = match &field.member {
                    syn::Member::Named(name) => name.to_string(),
                    syn::Member::Unnamed(index) => index.index.to_string(),
                };
                Ok(self.field(&value, &name, field.member.span())?)
            }
            Expr::Unary(unary) => {
                let value = self.expr(&unary.expr, scope)?;
                match (&unary.op, value) {
                    (UnOp::Deref(_), value) => Ok(value),
                    (UnOp::Not(_), Value::Bool(value)) => Ok(Value::Bool(!value)),
                    (UnOp::Neg(_), Value::Int(value)) => Ok(Value::Int(-value)),
                    (UnOp::Neg(_), Value::Float(value)) => Ok(Value::Float(-value)),
                    (_, value) => Err(Problem::new(span, format!("this does not work with {}", value.kind())).into()),
                }
            }
            Expr::Binary(binary) => self.binary(binary, scope),
            Expr::Assign(assign) => {
                let value = self.expr(&assign.right, scope)?;
                self.assign(&assign.left, value, scope)?;
                Ok(Value::Unit)
            }
            Expr::If(branch) => {
                let mut inner = scope.clone();
                let holds = self.holds(&branch.cond, &mut inner)?;
                match (&branch.else_branch, holds) {
                    (_, true) => self.block(&branch.then_branch, &mut inner),
                    (Some((_, otherwise)), false) => self.expr(otherwise, scope),
                    (None, false) => Ok(Value::Unit),
                }
            }
            Expr::Let(_) => Ok(Value::Bool(self.holds(expr, scope)?)),
            Expr::Match(choice) => {
                let value = self.expr(&choice.expr, scope)?;
                for arm in &choice.arms {
                    let mut inner = scope.clone();
                    if !self.fits(&arm.pat, &value, &mut inner)? {
                        continue;
                    }
                    return self.expr(&arm.body, &mut inner);
                }
                Err(Problem::new(span, "no case fits the value").into())
            }
            Expr::ForLoop(looped) => {
                let list = self.items(&looped.expr, scope)?;
                for value in list.iter() {
                    let mut inner = scope.clone();
                    self.bind(&looped.pat, value.clone(), &mut inner)?;
                    match self.block(&looped.body, &mut inner) {
                        Err(Stop::Break) => break,
                        Ok(_) | Err(Stop::Continue) => {}
                        Err(stop) => return Err(stop),
                    }
                }
                Ok(Value::Unit)
            }
            Expr::While(looped) => loop {
                let mut inner = scope.clone();
                if !self.holds(&looped.cond, &mut inner)? {
                    return Ok(Value::Unit);
                }
                match self.block(&looped.body, &mut inner) {
                    Err(Stop::Break) => return Ok(Value::Unit),
                    Ok(_) | Err(Stop::Continue) => {}
                    Err(stop) => return Err(stop),
                }
            },
            Expr::Break(_) => Err(Stop::Break),
            Expr::Continue(_) => Err(Stop::Continue),
            Expr::Return(back) => {
                let value = back.expr.as_ref().map(|expr| self.expr(expr, scope)).transpose()?;
                Err(Stop::Return(value.unwrap_or(Value::Unit)))
            }
            Expr::Tuple(tuple) if tuple.elems.is_empty() => Ok(Value::Unit),
            Expr::Tuple(tuple) => Ok(Value::Tuple(Rc::new(self.all(&tuple.elems, scope)?))),
            Expr::Array(array) => Ok(Value::List(Rc::new(self.all(&array.elems, scope)?))),
            Expr::Repeat(repeat) => {
                let value = self.expr(&repeat.expr, scope)?;
                let count = self.expr(&repeat.len, scope)?;
                let Value::Int(count @ 0..=100_000) = count else {
                    return Err(Problem::new(span, "this is too long").into());
                };
                Ok(Value::list(std::iter::repeat_n(value, count as usize)))
            }
            Expr::Range(range) => {
                let end = |expr: &Option<Box<Expr>>, scope: &mut Scope| match expr {
                    Some(expr) => match self.plain(expr, scope)? {
                        Value::Int(number) => Ok(Some(number)),
                        other => Err(Problem::new(
                            expr.span(),
                            format!("a range goes over whole numbers, and this is {}", other.kind()),
                        )),
                    },
                    None => Ok(None),
                };
                let (start, last) = (end(&range.start, scope)?, end(&range.end, scope)?);
                let (Some(start), Some(last)) = (start, last) else {
                    return Err(unknown(span, "a range without an end").into());
                };
                let last = if matches!(range.limits, syn::RangeLimits::Closed(_)) { last } else { last - 1 };
                if last - start > 200_000 {
                    return Err(Problem::new(span, "this is too long for the playground").into());
                }
                Ok(Value::list((start..=last).map(Value::Int)))
            }
            Expr::Index(index) => {
                let list = self.expr(&index.expr, scope)?;
                if let Expr::Range(range) = &*index.index {
                    let list = self.list(list, span)?;
                    let place = |expr: &Option<Box<Expr>>, usual: usize, scope: &mut Scope| -> Done<usize> {
                        match expr.as_ref().map(|expr| self.plain(expr, scope)).transpose()? {
                            None => Ok(usual),
                            Some(Value::Int(place)) => Ok(place.max(0) as usize),
                            Some(other) => Err(Problem::new(
                                span,
                                format!("a place is a whole number, and this is {}", other.kind()),
                            )),
                        }
                    };
                    let from = place(&range.start, 0, scope)?;
                    let to = place(&range.end, list.len(), scope)?
                        + usize::from(matches!(range.limits, syn::RangeLimits::Closed(_)) && range.end.is_some());
                    let part = list
                        .get(from..to)
                        .ok_or_else(|| Problem::new(span, format!("the list has only {} entries", list.len())))?;
                    return Ok(Value::list(part.iter().cloned()));
                }
                let place = self.expr(&index.index, scope)?;
                match (list, place) {
                    (Value::List(list), Value::Int(place)) => {
                        usize::try_from(place).ok().and_then(|place| list.get(place).cloned()).ok_or_else(|| {
                            Problem::new(span, format!("there is no entry {place}: the list has {}", list.len())).into()
                        })
                    }
                    (other, _) => Err(Problem::new(span, format!("this is {}, and not a list", other.kind())).into()),
                }
            }
            Expr::Cast(cast) => {
                let value = self.expr(&cast.expr, scope)?;
                let ty = &cast.ty;
                let ty = quote::quote!(#ty).to_string();
                Ok(match (value, ty.as_str()) {
                    (Value::Int(value), "f64" | "f32") => Value::Float(value as f64),
                    (Value::Float(value), "f64" | "f32") => Value::Float(value),
                    (Value::Float(value), "u8" | "u16" | "u32" | "u64" | "usize") => Value::Int(value.max(0.0) as i64),
                    (Value::Float(value), _) => Value::Int(value as i64),
                    (value @ Value::Int(_), _) => value,
                    (Value::Bool(value), _) => Value::Int(i64::from(value)),
                    (other, _) => {
                        return Err(Problem::new(span, format!("{} cannot become a number", other.kind())).into());
                    }
                })
            }
            Expr::Closure(closure) => Ok(Value::Closure(Rc::new(closure.clone()), scope.clone())),
            Expr::Struct(structure) => {
                let mut fields = BTreeMap::new();
                for field in &structure.fields {
                    let syn::Member::Named(name) = &field.member else { continue };
                    fields.insert(name.to_string(), self.expr(&field.expr, scope)?);
                }
                Ok(Value::Struct(Rc::new(fields)))
            }
            Expr::Macro(call) => self.macro_call(&call.mac, scope),
            Expr::Call(call) => {
                let arguments = self.all(&call.args, scope)?;
                if let Expr::Path(path) = &*call.func {
                    return Ok(self.call(&path.path, arguments, scope, span)?);
                }
                let function = self.expr(&call.func, scope)?;
                Ok(self.apply(&function, arguments, span)?)
            }
            Expr::MethodCall(call) => {
                let value = self.expr(&call.receiver, scope)?;
                // These change the list they are called on.
                if matches!(call.method.to_string().as_str(), "push" | "push_str" | "sort" | "reverse") {
                    let arguments = self.all(&call.args, scope)?;
                    let changed = self.change(value, &call.method.to_string(), arguments, span)?;
                    self.assign(&call.receiver, changed, scope)?;
                    return Ok(Value::Unit);
                }
                let arguments = self.all(&call.args, scope)?;
                Ok(self.method(value, call, arguments, span)?)
            }
            other => Err(unknown(other.span(), "this expression").into()),
        }
    }

    fn all(&self, list: &Punctuated<Expr, Token![,]>, scope: &mut Scope) -> Step<Vec<Value>> {
        list.iter().map(|expr| self.expr(expr, scope)).collect()
    }

    /// A condition, which can bind names with `let`.
    pub fn holds(&self, expr: &Expr, scope: &mut Scope) -> Done<bool> {
        match expr {
            Expr::Let(binding) => {
                let value = self.plain(&binding.expr, scope)?;
                self.fits(&binding.pat, &value, scope)
            }
            Expr::Binary(binary) if matches!(binary.op, BinOp::And(_)) => {
                Ok(self.holds(&binary.left, scope)? && self.holds(&binary.right, scope)?)
            }
            _ => self.condition(expr, scope),
        }
    }

    fn assign(&self, to: &Expr, value: Value, scope: &mut Scope) -> Done<()> {
        if let Expr::Path(path) = to
            && let Some(name) = path.path.get_ident()
            && let Some(place) = scope.find(&name.to_string())
        {
            *place.borrow_mut() = value;
            return Ok(());
        }
        Err(unknown(to.span(), "a change of something other than a name"))
    }

    fn binary(&self, binary: &syn::ExprBinary, scope: &mut Scope) -> Step<Value> {
        let left = self.expr(&binary.left, scope)?;
        let span = binary.span();
        match (&binary.op, &left) {
            (BinOp::And(_), Value::Bool(false)) => return Ok(Value::Bool(false)),
            (BinOp::Or(_), Value::Bool(true)) => return Ok(Value::Bool(true)),
            _ => {}
        }
        let right = self.expr(&binary.right, scope)?;
        let is_change =
            matches!(binary.op, BinOp::AddAssign(_) | BinOp::SubAssign(_) | BinOp::MulAssign(_) | BinOp::DivAssign(_));
        let mixed = || {
            Problem::new(
                span,
                format!(
                    "Rust does not calculate with {} and {}: write `f64::from(…)` or `… as f64`",
                    left.kind(),
                    right.kind()
                ),
            )
        };
        let value = match (&binary.op, &left, &right) {
            (BinOp::And(_) | BinOp::Or(_), _, Value::Bool(value)) => Value::Bool(*value),
            (BinOp::Eq(_), ..) => Value::Bool(left.same(&right).ok_or_else(mixed)?),
            (BinOp::Ne(_), ..) => Value::Bool(!left.same(&right).ok_or_else(mixed)?),
            (BinOp::Lt(_), ..) => Value::Bool(left.order(&right).ok_or_else(mixed)?.is_lt()),
            (BinOp::Le(_), ..) => Value::Bool(left.order(&right).ok_or_else(mixed)?.is_le()),
            (BinOp::Gt(_), ..) => Value::Bool(left.order(&right).ok_or_else(mixed)?.is_gt()),
            (BinOp::Ge(_), ..) => Value::Bool(left.order(&right).ok_or_else(mixed)?.is_ge()),
            (op, Value::Float(a), Value::Float(b)) => Value::Float(match op {
                BinOp::Add(_) | BinOp::AddAssign(_) => a + b,
                BinOp::Sub(_) | BinOp::SubAssign(_) => a - b,
                BinOp::Mul(_) | BinOp::MulAssign(_) => a * b,
                BinOp::Div(_) | BinOp::DivAssign(_) => a / b,
                BinOp::Rem(_) => a % b,
                _ => return Err(unknown(span, "this sign").into()),
            }),
            (op, Value::Int(a), Value::Int(b)) => {
                let result = match op {
                    BinOp::Add(_) | BinOp::AddAssign(_) => a.checked_add(*b),
                    BinOp::Sub(_) | BinOp::SubAssign(_) => a.checked_sub(*b),
                    BinOp::Mul(_) | BinOp::MulAssign(_) => a.checked_mul(*b),
                    BinOp::Div(_) | BinOp::DivAssign(_) => a.checked_div(*b),
                    BinOp::Rem(_) => a.checked_rem(*b),
                    _ => return Err(unknown(span, "this sign").into()),
                };
                Value::Int(result.ok_or_else(|| Problem::new(span, "this cannot be calculated"))?)
            }
            (BinOp::Add(_) | BinOp::AddAssign(_), Value::Text(a), Value::Text(b)) => Value::text(format!("{a}{b}")),
            _ => return Err(mixed().into()),
        };
        if is_change {
            self.assign(&binary.left, value, scope)?;
            return Ok(Value::Unit);
        }
        Ok(value)
    }

    fn macro_call(&self, call: &syn::Macro, scope: &mut Scope) -> Step<Value> {
        let name = call.path.segments.last().map(|last| last.ident.to_string()).unwrap_or_default();
        let span = call.span();
        match name.as_str() {
            "uxpdf" => {
                let key = std::ptr::from_ref(call);
                let known = self.read.borrow().get(&key).cloned();
                let items = match known {
                    Some(items) => items,
                    None => {
                        let items = Rc::new(syn::parse2::<Items>(call.tokens.clone()).map_err(Problem::from)?);
                        self.read.borrow_mut().insert(key, items.clone());
                        items
                    }
                };
                Ok(Value::view(self.elements(&items, scope)?))
            }
            "format" => {
                let parser = Punctuated::<Expr, Token![,]>::parse_terminated;
                let all = parser.parse2(call.tokens.clone()).map_err(Problem::from)?;
                let mut all = all.into_iter();
                let Some(Expr::Lit(syn::ExprLit { lit: Lit::Str(text), .. })) = all.next() else {
                    return Err(Problem::new(span, "`format!` begins with a text in quotes").into());
                };
                let mut values = Vec::new();
                for expr in all {
                    match &expr {
                        Expr::Assign(named) => {
                            let name = &named.left;
                            values.push((Some(quote::quote!(#name).to_string()), self.expr(&named.right, scope)?));
                        }
                        _ => values.push((None, self.expr(&expr, scope)?)),
                    }
                }
                Ok(Value::text(self.format(&text.value(), text.span(), &values, scope)?))
            }
            "vec" => {
                let parser = Punctuated::<Expr, Token![,]>::parse_terminated;
                let all = parser.parse2(call.tokens.clone()).map_err(Problem::from)?;
                Ok(Value::List(Rc::new(self.all(&all, scope)?)))
            }
            "include_str" | "include_bytes" => {
                let file: syn::LitStr = syn::parse2(call.tokens.clone()).map_err(Problem::from)?;
                let name = file.value();
                match name.rsplit('/').next().unwrap_or_default() {
                    "logo.svg" => Ok(Value::text(include_str!("../files/logo.svg"))),
                    "photo.jpg" => Ok(Value::Bytes(include_bytes!("../files/photo.jpg"))),
                    _ => {
                        Err(Problem::new(file.span(), "the playground has two files: `logo.svg` and `photo.jpg`")
                            .into())
                    }
                }
            }
            _ => Err(unknown(span, &format!("`{name}!`")).into()),
        }
    }

    // --- Functions ---

    fn path(&self, path: &syn::Path, scope: &Scope, span: Span) -> Done<Value> {
        let names: Vec<String> = path.segments.iter().map(|segment| segment.ident.to_string()).collect();
        if let [name] = &names[..] {
            if name == "None" {
                return Ok(Value::Option(None));
            }
            return self.name(name, scope).ok_or_else(|| Problem::new(span, format!("there is no `{name}` here")));
        }
        let (kind, name) = (&names[names.len() - 2], &names[names.len() - 1]);
        let value = match (kind.as_str(), name.as_str()) {
            ("Color", name) => Value::Color(match name {
                "TEXT" => Color::TEXT,
                "MUTED" => Color::MUTED,
                "ACCENT" => Color::ACCENT,
                "ON_ACCENT" => Color::ON_ACCENT,
                "LINE" => Color::LINE,
                "SURFACE" => Color::SURFACE,
                "BLACK" => Color::BLACK,
                "WHITE" => Color::WHITE,
                "GRAY" => Color::GRAY,
                "LIGHT_GRAY" => Color::LIGHT_GRAY,
                "RED" => Color::RED,
                "GREEN" => Color::GREEN,
                "BLUE" => Color::BLUE,
                "ORANGE" => Color::ORANGE,
                _ => return Err(Problem::new(span, format!("`Color` has no `{name}`"))),
            }),
            ("Numbers", "ENGLISH") => Value::Numbers(Numbers::ENGLISH),
            ("Numbers", "GERMAN") => Value::Numbers(Numbers::GERMAN),
            ("Numbers", "POLISH") => Value::Numbers(Numbers::POLISH),
            ("Numbers", "SWISS") => Value::Numbers(Numbers::SWISS),
            ("PageSize", "A3") => Value::PageSize(PageSize::A3),
            ("PageSize", "A4") => Value::PageSize(PageSize::A4),
            ("PageSize", "A5") => Value::PageSize(PageSize::A5),
            ("PageSize", "LETTER") => Value::PageSize(PageSize::LETTER),
            ("PageSize", "LEGAL") => Value::PageSize(PageSize::LEGAL),
            ("f64", "MAX") => Value::Float(f64::MAX),
            ("Align" | "Justify" | "Place" | "Fit" | "TableLook", _) => Value::Name(format!("{kind}::{name}").into()),
            _ if self.enums.get(kind).is_some_and(|names| names.contains(name)) => {
                Value::Name(format!("{kind}::{name}").into())
            }
            _ => return Err(unknown(span, &format!("`{kind}::{name}`"))),
        };
        Ok(value)
    }

    fn call(&self, path: &syn::Path, arguments: Vec<Value>, scope: &Scope, span: Span) -> Done<Value> {
        let names: Vec<String> = path.segments.iter().map(|segment| segment.ident.to_string()).collect();
        let last = names.last().cloned().unwrap_or_default();
        if names.len() == 1 {
            if let Some(function) = scope.find(&last) {
                let function = function.borrow().clone();
                return self.apply(&function, arguments, span);
            }
            if last == "Some" {
                return Ok(Value::option(arguments.into_iter().next()));
            }
            let function = self.functions.get(&last).cloned();
            let function = function.ok_or_else(|| Problem::new(span, format!("there is no function `{last}`")))?;
            return self.run(&function, arguments, span);
        }
        let kind = names[names.len() - 2].as_str();
        let number = |index: usize| match arguments.get(index) {
            Some(Value::Int(value)) => Ok(*value as f64),
            Some(Value::Float(value)) => Ok(*value),
            _ => Err(Problem::new(span, format!("`{kind}::{last}` needs a number here"))),
        };
        let small = |index: usize| number(index).map(|number| number.clamp(0.0, 255.0) as u8);
        let first = arguments.first().cloned();
        let value = match (kind, last.as_str()) {
            ("Color", "hex") => Value::Color(Color::hex(number(0)? as u32)),
            ("Color", "rgb") => Value::Color(Color::rgb(small(0)?, small(1)?, small(2)?)),
            ("Column", "share") => Value::Column(Column::share(number(0)?)),
            ("Column", "points") => Value::Column(Column::points(number(0)?)),
            ("Column", "fit") => Value::Column(Column::fit()),
            ("Theme", "default") => Value::Theme(Rc::new(Theme::default())),
            ("Theme", "new") => match first {
                Some(Value::Color(color)) => Value::Theme(Rc::new(Theme::new(color))),
                _ => return Err(Problem::new(span, "`Theme::new` needs a color")),
            },
            ("PageSize", "points") => Value::PageSize(PageSize::points(number(0)?, number(1)?)),
            ("PageSize", "millimeters") => Value::PageSize(PageSize::millimeters(number(0)?, number(1)?)),
            ("Numbers", "new") => match (&arguments[..], span) {
                ([Value::Char(thousands), Value::Char(decimal)], _) => {
                    Value::Numbers(Numbers::new(*thousands, *decimal))
                }
                _ => return Err(Problem::new(span, "`Numbers::new` needs two signs: `Numbers::new('.', ',')`")),
            },
            ("f64" | "f32", "from") => Value::Float(number(0)?),
            ("i64" | "i32" | "u64" | "usize", "from") => Value::Int(number(0)? as i64),
            ("String", "from") => first.ok_or_else(|| Problem::new(span, "`String::from` needs a text"))?,
            ("String", "new") => Value::text(""),
            ("Vec", "new") => Value::list([]),
            ("Font" | "fs", _) => {
                return Err(Problem::new(
                    span,
                    "the playground has no other fonts and no files. In a project, `Font::new` takes any `.ttf`",
                ));
            }
            _ => return Err(unknown(span, &format!("`{kind}::{last}`"))),
        };
        Ok(value)
    }

    pub fn function(&self, name: &str) -> Option<Rc<ItemFn>> {
        self.functions.get(name).cloned()
    }

    pub fn run(&self, function: &ItemFn, arguments: Vec<Value>, span: Span) -> Done<Value> {
        let inputs = &function.sig.inputs;
        if arguments.len() != inputs.len() {
            let message =
                format!("`{}` takes {} values, and here are {}", function.sig.ident, inputs.len(), arguments.len());
            return Err(Problem::new(span, message));
        }
        if self.depth.get() > 60 {
            return Err(Problem::new(span, "the functions call each other without an end"));
        }
        let mut scope = Scope::default();
        for (input, value) in inputs.iter().zip(arguments) {
            if let FnArg::Typed(input) = input {
                self.bind(&input.pat, value, &mut scope)?;
            }
        }
        self.depth.set(self.depth.get() + 1);
        let result = self.block(&function.block, &mut scope);
        self.depth.set(self.depth.get() - 1);
        match result {
            Ok(value) | Err(Stop::Return(value)) => Ok(value),
            Err(Stop::Problem(problem)) => Err(problem),
            Err(_) => Err(Problem::new(span, "`break` stands outside of a loop")),
        }
    }

    pub fn apply(&self, function: &Value, arguments: Vec<Value>, span: Span) -> Done<Value> {
        let Value::Closure(closure, scope) = function else {
            return Err(Problem::new(span, format!("this is {}, and not a function", function.kind())));
        };
        let mut scope = scope.clone();
        for (pattern, value) in closure.inputs.iter().zip(arguments) {
            self.bind(pattern, value, &mut scope)?;
        }
        self.plain(&closure.body, &mut scope)
    }

    fn change(&self, value: Value, name: &str, arguments: Vec<Value>, span: Span) -> Done<Value> {
        let first = arguments.into_iter().next();
        match (value, name, first) {
            (Value::List(list), "push", Some(more)) => {
                let mut list = (*list).clone();
                list.push(more);
                Ok(Value::List(Rc::new(list)))
            }
            (Value::Text(text), "push_str", Some(Value::Text(more))) => Ok(Value::text(format!("{text}{more}"))),
            (Value::Text(text), "push", Some(Value::Char(more))) => Ok(Value::text(format!("{text}{more}"))),
            (Value::List(list), "reverse", None) => Ok(Value::list(list.iter().rev().cloned())),
            (Value::List(list), "sort", None) => {
                let mut list = (*list).clone();
                list.sort_by(|a, b| a.order(b).unwrap_or(std::cmp::Ordering::Equal));
                Ok(Value::List(Rc::new(list)))
            }
            (value, ..) => Err(unknown(span, &format!("`{name}` for {}", value.kind()))),
        }
    }

    fn method(&self, value: Value, call: &syn::ExprMethodCall, arguments: Vec<Value>, span: Span) -> Done<Value> {
        let name = call.method.to_string();
        let first = arguments.first();
        let apply = |value: &Value| match first {
            Some(function) => self.apply(function, vec![value.clone()], span),
            None => Err(Problem::new(span, format!("`{name}` needs a function"))),
        };
        let test = |value: &Value| match apply(value)? {
            Value::Bool(value) => Ok(value),
            other => Err(Problem::new(
                span,
                format!("the function of `{name}` says `true` or `false`, and this is {}", other.kind()),
            )),
        };
        // What changes nothing here, since values are copied anyway.
        if arguments.is_empty()
            && matches!(
                name.as_str(),
                "clone"
                    | "cloned"
                    | "copied"
                    | "iter"
                    | "into_iter"
                    | "as_str"
                    | "as_ref"
                    | "to_owned"
                    | "into"
                    | "borrow"
                    | "as_deref"
                    | "collect"
                    | "to_vec"
                    | "as_slice"
            )
        {
            return Ok(value);
        }
        let count = |index: usize| match arguments.get(index) {
            Some(Value::Int(count)) => Ok((*count).max(0) as usize),
            _ => Err(Problem::new(span, format!("`{name}` needs a whole number"))),
        };
        let number = |index: usize| match arguments.get(index) {
            Some(Value::Int(number)) => Ok(*number as f64),
            Some(Value::Float(number)) => Ok(*number),
            _ => Err(Problem::new(span, format!("`{name}` needs a number"))),
        };
        let result = match (&value, name.as_str()) {
            (Value::List(list), _) => match name.as_str() {
                "len" | "count" => Value::Int(list.len() as i64),
                "is_empty" => Value::Bool(list.is_empty()),
                "first" => Value::option(list.first().cloned()),
                "last" => Value::option(list.last().cloned()),
                "get" => Value::option(list.get(count(0)?).cloned()),
                "enumerate" => Value::list(
                    list.iter()
                        .enumerate()
                        .map(|(index, value)| Value::Tuple(Rc::new(vec![Value::Int(index as i64), value.clone()]))),
                ),
                "rev" => Value::list(list.iter().rev().cloned()),
                "take" => Value::list(list.iter().take(count(0)?).cloned()),
                "skip" => Value::list(list.iter().skip(count(0)?).cloned()),
                "step_by" => Value::list(list.iter().step_by(count(0)?.max(1)).cloned()),
                "chunks" => Value::list(list.chunks(count(0)?.max(1)).map(|part| Value::list(part.iter().cloned()))),
                "map" => Value::List(Rc::new(list.iter().map(apply).collect::<Done<_>>()?)),
                "filter" => {
                    let mut kept = Vec::new();
                    for value in list.iter() {
                        if test(value)? {
                            kept.push(value.clone());
                        }
                    }
                    Value::List(Rc::new(kept))
                }
                "any" => Value::Bool(list.iter().map(test).collect::<Done<Vec<_>>>()?.contains(&true)),
                "all" => Value::Bool(!list.iter().map(test).collect::<Done<Vec<_>>>()?.contains(&false)),
                "zip" => {
                    let other = self.list(first.cloned().unwrap_or(Value::Unit), span)?;
                    Value::list(
                        list.iter().zip(other.iter()).map(|(a, b)| Value::Tuple(Rc::new(vec![a.clone(), b.clone()]))),
                    )
                }
                "chain" => {
                    let other = self.list(first.cloned().unwrap_or(Value::Unit), span)?;
                    Value::list(list.iter().chain(other.iter()).cloned())
                }
                "contains" => {
                    Value::Bool(list.iter().any(|value| first.is_some_and(|first| value.same(first) == Some(true))))
                }
                "fold" => {
                    let [start, function] = &arguments[..] else {
                        return Err(Problem::new(span, "`fold` needs a value and a function"));
                    };
                    let mut result = start.clone();
                    for value in list.iter() {
                        result = self.apply(function, vec![result, value.clone()], span)?;
                    }
                    result
                }
                "join" => {
                    let Some(Value::Text(between)) = first else {
                        return Err(Problem::new(span, "`join` needs a text"));
                    };
                    let texts = list.iter().map(|value| match value {
                        Value::Text(text) => Ok(text.to_string()),
                        other => {
                            Err(Problem::new(span, format!("`join` puts texts together, and this is {}", other.kind())))
                        }
                    });
                    Value::text(texts.collect::<Done<Vec<_>>>()?.join(between))
                }
                "sum" => {
                    let is_float =
                        call.turbofish.as_ref().is_some_and(|kind| quote::quote!(#kind).to_string().contains("f64"));
                    let mut sum = if is_float { Value::Float(0.0) } else { Value::Int(0) };
                    for value in list.iter() {
                        sum = match (&sum, value) {
                            (Value::Int(sum), Value::Int(value)) => Value::Int(sum + value),
                            (Value::Float(sum), Value::Float(value)) => Value::Float(sum + value),
                            (Value::Int(0), Value::Float(value)) => Value::Float(*value),
                            _ => {
                                return Err(Problem::new(
                                    span,
                                    format!("`sum` adds numbers, and this is {}", value.kind()),
                                ));
                            }
                        };
                    }
                    sum
                }
                "max" | "min" => {
                    let wanted = if name == "max" { std::cmp::Ordering::Greater } else { std::cmp::Ordering::Less };
                    let mut best: Option<&Value> = None;
                    for value in list.iter() {
                        if best.is_none_or(|best| value.order(best) == Some(wanted)) {
                            best = Some(value);
                        }
                    }
                    Value::option(best.cloned())
                }
                _ => return Err(unknown(call.method.span(), &format!("`.{name}()` for a list"))),
            },
            (Value::Text(text), _) => match name.as_str() {
                "to_string" => value.clone(),
                "len" => Value::Int(text.len() as i64),
                "is_empty" => Value::Bool(text.is_empty()),
                "trim" => Value::text(text.trim()),
                "to_uppercase" => Value::text(text.to_uppercase()),
                "to_lowercase" => Value::text(text.to_lowercase()),
                "lines" => Value::list(text.lines().map(Value::text)),
                "chars" => Value::list(text.chars().map(Value::Char)),
                "repeat" => {
                    let count = count(0)?;
                    if count * text.len() > 1_000_000 {
                        return Err(Problem::new(span, "this is too long for the playground"));
                    }
                    Value::text(text.repeat(count))
                }
                "contains" | "starts_with" | "ends_with" | "split" | "replace" => {
                    let part = match first {
                        Some(Value::Text(part)) => part.to_string(),
                        Some(Value::Char(part)) => part.to_string(),
                        _ => return Err(Problem::new(span, format!("`{name}` needs a text"))),
                    };
                    match (name.as_str(), arguments.get(1)) {
                        ("contains", _) => Value::Bool(text.contains(&part)),
                        ("starts_with", _) => Value::Bool(text.starts_with(&part)),
                        ("ends_with", _) => Value::Bool(text.ends_with(&part)),
                        ("split", _) => Value::list(text.split(&part).map(Value::text)),
                        (_, Some(Value::Text(new))) => Value::text(text.replace(&part, new)),
                        _ => return Err(Problem::new(span, "`replace` needs two texts")),
                    }
                }
                _ => return Err(unknown(call.method.span(), &format!("`.{name}()` for a text"))),
            },
            (Value::Option(option), _) => match (name.as_str(), option) {
                ("is_some", _) => Value::Bool(option.is_some()),
                ("is_none", _) => Value::Bool(option.is_none()),
                ("unwrap" | "expect" | "unwrap_or" | "unwrap_or_default", Some(value)) => (**value).clone(),
                ("unwrap" | "expect", None) => return Err(Problem::new(span, "there is no value: it is `None`")),
                ("unwrap_or", None) => first.cloned().unwrap_or(Value::Unit),
                ("map", Some(value)) => Value::option(Some(apply(value)?)),
                ("map", None) => Value::Option(None),
                ("is_some_and", Some(value)) => Value::Bool(test(value)?),
                ("is_some_and", None) => Value::Bool(false),
                ("map_or", Some(value)) => {
                    self.apply(&arguments[arguments.len() - 1], vec![(**value).clone()], span)?
                }
                ("map_or", None) => first.cloned().unwrap_or(Value::Unit),
                _ => return Err(unknown(call.method.span(), &format!("`.{name}()` for an `Option`"))),
            },
            (Value::Float(value), _) => match name.as_str() {
                "round" => Value::Float(value.round()),
                "floor" => Value::Float(value.floor()),
                "ceil" => Value::Float(value.ceil()),
                "abs" => Value::Float(value.abs()),
                "sqrt" => Value::Float(value.sqrt()),
                "powi" => Value::Float(value.powi(count(0)? as i32)),
                "max" => Value::Float(value.max(number(0)?)),
                "min" => Value::Float(value.min(number(0)?)),
                "clamp" => Value::Float(value.max(number(0)?).min(number(1)?)),
                "to_string" => Value::text(value.to_string()),
                _ => return Err(unknown(call.method.span(), &format!("`.{name}()` for a number"))),
            },
            (Value::Int(value), _) => match name.as_str() {
                "abs" => Value::Int(value.abs()),
                "max" => Value::Int((*value).max(number(0)? as i64)),
                "min" => Value::Int((*value).min(number(0)? as i64)),
                "pow" => Value::Int(
                    value.checked_pow(count(0)? as u32).ok_or_else(|| Problem::new(span, "the number is too large"))?,
                ),
                "to_string" => Value::text(value.to_string()),
                _ => return Err(unknown(call.method.span(), &format!("`.{name}()` for a whole number"))),
            },
            (Value::Char(letter), "to_string") => Value::text(letter.to_string()),
            (Value::Color(color), "tint") => Value::Color(color.tint(number(0)?)),
            (Value::Column(column), "end") => Value::Column(column.end()),
            (Value::Column(column), "center") => Value::Column(column.center()),
            (Value::Numbers(numbers), "show") => Value::text(numbers.show(number(0)?, count(1)?)),
            (Value::Theme(theme), _) => {
                let argument = first.cloned().ok_or_else(|| Problem::new(span, format!("`{name}` needs a value")))?;
                Value::Theme(Rc::new(crate::views::theme((**theme).clone(), &call.method, argument)?))
            }
            (other, _) => return Err(unknown(call.method.span(), &format!("`.{name}()` for {}", other.kind()))),
        };
        Ok(result)
    }

    /// A value where an element can stand.
    pub fn view(&self, value: Value, span: Span) -> Done<PdfView> {
        use uxpdf::IntoPdfView;
        Ok(match value {
            Value::View(view) => view.borrow_mut().take().ok_or_else(|| {
                Problem::new(span, "a view can be shown once: make it in a function for a second time")
            })?,
            Value::Text(text) => (*text).into_view(),
            Value::Unit | Value::Option(None) => ().into_view(),
            Value::Option(Some(value)) => self.view((*value).clone(), span)?,
            Value::List(list) => {
                list.iter().map(|value| self.view(value.clone(), span)).collect::<Done<Vec<_>>>()?.into_view()
            }
            other => {
                let message = format!("{} cannot stand in `uxpdf!`: write it as a text, `\"{{value}}\"`", other.kind());
                return Err(Problem::new(span, message));
            }
        })
    }
}

fn literal_value(literal: &Lit) -> Done<Value> {
    Ok(match literal {
        Lit::Str(text) => Value::text(text.value()),
        Lit::Char(letter) => Value::Char(letter.value()),
        Lit::Bool(value) => Value::Bool(value.value),
        Lit::Int(number) if number.suffix().starts_with('f') => {
            Value::Float(number.base10_parse().map_err(Problem::from)?)
        }
        Lit::Int(number) => Value::Int(number.base10_parse().map_err(Problem::from)?),
        Lit::Float(number) => Value::Float(number.base10_parse().map_err(Problem::from)?),
        other => return Err(unknown(other.span(), "this kind of value")),
    })
}

/// Whether a struct or a field has `#[uxv(wanted)]`. Anything else in there would change what the document takes, and
/// the playground does not know it.
fn attributes(all: &[syn::Attribute], wanted: &str) -> Done<bool> {
    let mut is_there = false;
    for attribute in all.iter().filter(|attribute| attribute.path().is_ident("uxv")) {
        let list = attribute.meta.require_list()?;
        for name in Punctuated::<syn::Meta, Token![,]>::parse_terminated.parse2(list.tokens.clone())? {
            if !name.path().is_ident(wanted) || name.require_path_only().is_err() {
                return Err(unknown(name.span(), "this in `#[uxv(…)]`"));
            }
            is_there = true;
        }
    }
    Ok(is_there)
}

/// What `#[uxv(default)]` gives.
fn empty(ty: &Type) -> Option<Value> {
    let Type::Path(path) = ty else { return None };
    Some(match path.path.segments.last()?.ident.to_string().as_str() {
        "f64" | "f32" => Value::Float(0.0),
        "u8" | "u16" | "u32" | "u64" | "usize" | "i8" | "i16" | "i32" | "i64" => Value::Int(0),
        "bool" => Value::Bool(false),
        "String" => Value::text(""),
        "Vec" => Value::list([]),
        "Theme" => Value::Theme(Rc::new(Theme::default())),
        _ => return None,
    })
}

/// `MonthlyReport` becomes `monthly_report`.
fn snake(name: &str) -> String {
    let mut snake = String::new();
    for letter in name.chars() {
        if letter.is_uppercase() && !snake.is_empty() && !snake.ends_with('_') {
            snake.push('_');
        }
        snake.extend(letter.to_lowercase());
    }
    snake
}
