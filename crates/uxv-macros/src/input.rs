//! Reads what the macro stands on. Written by hand: with `syn`, the smallest program with uxv would compile three
//! libraries of others first.

use std::iter::Peekable;
use std::vec::IntoIter;

use proc_macro::{Delimiter, Group, Ident, Span, TokenStream, TokenTree};

use crate::{Problem, Result};

pub struct Input {
    pub name: Ident,
    pub generics: Generics,
    pub attributes: Container,
    pub docs: Vec<TokenTree>,
    pub body: Body,
}

/// `<T: Bound>` in the three ways in which an `impl` needs it.
#[derive(Default)]
pub struct Generics {
    /// With bounds, and that of uxv, between `<` and `>`.
    pub params: TokenStream,
    /// The names of the types alone.
    pub types: Vec<String>,
    pub names: TokenStream,
    /// The same without `<` and `>`.
    pub inner: TokenStream,
    pub wheres: TokenStream,
}

pub enum Body {
    Struct(Shape),
    Enum(Vec<Variant>),
}

pub struct Variant {
    pub ident: Ident,
    /// The names in JSON. It is written with the first one.
    pub names: Vec<String>,
    pub is_other: bool,
    pub shape: Shape,
}

pub enum Shape {
    Unit,
    Tuple(Vec<Field>),
    Named(Vec<Field>),
}

pub struct Field {
    /// Its name in Rust, or its place.
    pub own: String,
    pub names: Vec<String>,
    pub kind: TokenStream,
    pub docs: Vec<TokenTree>,
    pub label: Option<TokenStream>,
    pub default: Option<Default>,
    pub way: Way,
    pub writes_null: bool,
    pub rules: Rules,
}

pub enum Default {
    OfType,
    Value(TokenStream),
}

/// How a field gets into JSON.
pub enum Way {
    Usual,
    Skip,
    Flatten,
    Text,
    With(TokenStream),
}

#[derive(Default)]
pub struct Rules {
    pub min: Option<TokenStream>,
    pub max: Option<TokenStream>,
    pub form: Option<&'static str>,
    pub is_password: bool,
    pub same_as: Option<Ident>,
    pub own: Vec<Rule>,
    /// Those that only a server runs.
    pub server: Vec<Rule>,
    pub each: Option<Box<Rules>>,
}

/// A function of the app, with the other fields that it looks at.
pub struct Rule {
    pub path: TokenStream,
    pub span: Span,
    pub name: String,
    pub others: Vec<Ident>,
}

#[derive(Default)]
pub struct Container {
    pub case: Option<Case>,
    /// For the fields in the variants of an enum.
    pub case_inside: Option<Case>,
    /// What it is a part of.
    pub whole: Option<TokenStream>,
    /// What stands in `in = for<T> Order<T>`.
    pub any: Generics,
    /// Rules about all of it.
    pub own: Vec<Rule>,
    pub server: Vec<Rule>,
    pub is_loose: bool,
    pub has_default: bool,
    pub is_untagged: bool,
    pub tag: Option<String>,
}

type Tokens = Peekable<IntoIter<TokenTree>>;

fn open(stream: TokenStream) -> Tokens {
    stream.into_iter().collect::<Vec<_>>().into_iter().peekable()
}

fn is(token: Option<&TokenTree>, char: char) -> bool {
    matches!(token, Some(TokenTree::Punct(punct)) if punct.as_char() == char)
}

fn fail<T>(span: Span, text: impl Into<String>) -> Result<T> {
    Err(Problem(span, text.into()))
}

pub fn read(stream: TokenStream) -> Result<Input> {
    let mut tokens = open(stream);
    let (items, docs) = attributes(&mut tokens)?;
    let attributes = container(items)?;
    visibility(&mut tokens);
    let kind = ident(&mut tokens)?;
    let name = ident(&mut tokens)?;
    let mut generics = generics(&mut tokens)?;
    let body = match kind.to_string().as_str() {
        "struct" => {
            let body = Body::Struct(shape(&mut tokens, attributes.case, &mut generics)?);
            if attributes.tag.is_some() || attributes.is_untagged {
                return fail(name.span(), "`tag` and `untagged` are for an enum");
            }
            if attributes.case_inside.is_some() {
                return fail(
                    name.span(),
                    "`rename_all_fields` is for an enum. On a struct, `rename_all` is about its fields",
                );
            }
            body
        }
        "enum" => {
            wheres(&mut tokens, &mut generics);
            let Some(TokenTree::Group(group)) = tokens.next() else {
                return fail(name.span(), "an enum without variants");
            };
            Body::Enum(variants(group, &attributes)?)
        }
        _ => return fail(kind.span(), "`Uxv` is for a struct or an enum"),
    };
    Ok(Input { name, generics, attributes, docs, body })
}

fn ident(tokens: &mut Tokens) -> Result<Ident> {
    match tokens.next() {
        Some(TokenTree::Ident(ident)) => Ok(ident),
        Some(other) => fail(other.span(), "expected a name"),
        None => fail(Span::call_site(), "expected a name"),
    }
}

fn visibility(tokens: &mut Tokens) {
    if matches!(tokens.peek(), Some(TokenTree::Ident(ident)) if ident.to_string() == "pub") {
        tokens.next();
        if matches!(tokens.peek(), Some(TokenTree::Group(group)) if group.delimiter() == Delimiter::Parenthesis) {
            tokens.next();
        }
    }
}

/// Everything up to a comma that is not inside of `<…>`, without that comma.
fn until_comma(tokens: &mut Tokens, mut ends: impl FnMut(&TokenTree) -> bool) -> Vec<TokenTree> {
    let (mut depth, mut found) = (0, Vec::new());
    while let Some(token) = tokens.peek() {
        if let TokenTree::Punct(punct) = token {
            let is_arrow = punct.as_char() == '>' && is(found.last(), '-');
            match punct.as_char() {
                ',' if depth == 0 => break,
                '<' => depth += 1,
                '>' if !is_arrow => depth -= 1,
                _ => {}
            }
        }
        if depth == 0 && ends(token) {
            break;
        }
        found.extend(tokens.next());
    }
    found
}

fn generics(tokens: &mut Tokens) -> Result<Generics> {
    if !is(tokens.peek(), '<') {
        return Ok(Generics::default());
    }
    tokens.next();
    let (mut params, mut names, mut types) = (String::new(), String::new(), Vec::new());
    while !is(tokens.peek(), '>') {
        let mut depth = 0;
        let mut param = Vec::new();
        while let Some(token) = tokens.peek() {
            let is_arrow = is(Some(token), '>') && is(param.last(), '-');
            if depth == 0 && (is(Some(token), ',') || is(Some(token), '>')) {
                break;
            }
            depth += i32::from(is(Some(token), '<')) - i32::from(is(Some(token), '>') && !is_arrow);
            param.extend(tokens.next());
        }
        if is(tokens.peek(), ',') {
            tokens.next();
        }
        let Some(first) = param.first() else { break };
        if is(Some(first), '\'') {
            return fail(first.span(), "`Uxv` needs a type that owns its data: `String` and not `&str`");
        }
        // Without `= Default`, which an `impl` does not take.
        let end = param.iter().position(|token| is(Some(token), '=')).unwrap_or(param.len());
        let param = &param[..end];
        let is_const = param[0].to_string() == "const";
        names.push_str(&format!("{}, ", param[usize::from(is_const)]));
        if !is_const {
            types.push(param[0].to_string());
        }
        let text: TokenStream = param.iter().cloned().collect();
        let bound = match (is_const, param.len()) {
            (true, _) => "",
            (_, 1) => ": ::uxv::Uxv",
            _ => " + ::uxv::Uxv",
        };
        params.push_str(&format!("{text}{bound}, "));
    }
    tokens.next();
    let parse = |text: String| text.parse().unwrap_or_default();
    Ok(Generics {
        params: parse(params),
        types,
        names: parse(format!("<{names}>")),
        inner: parse(names),
        wheres: TokenStream::new(),
    })
}

fn wheres(tokens: &mut Tokens, generics: &mut Generics) {
    if !matches!(tokens.peek(), Some(TokenTree::Ident(ident)) if ident.to_string() == "where") {
        return;
    }
    let mut found = Vec::new();
    while let Some(token) = tokens.peek() {
        let is_body = matches!(token, TokenTree::Group(group) if group.delimiter() == Delimiter::Brace);
        if is_body || is(Some(token), ';') {
            break;
        }
        found.extend(tokens.next());
    }
    // So that more can follow.
    if found.len() > 1 && !is(found.last(), ',') {
        found.push(TokenTree::Punct(proc_macro::Punct::new(',', proc_macro::Spacing::Alone)));
    }
    generics.wheres = found.into_iter().collect();
}

fn shape(tokens: &mut Tokens, case: Option<Case>, generics: &mut Generics) -> Result<Shape> {
    wheres(tokens, generics);
    let shape = match tokens.peek() {
        Some(TokenTree::Group(group)) if group.delimiter() == Delimiter::Brace => {
            Shape::Named(fields(group.stream(), true, case)?)
        }
        Some(TokenTree::Group(group)) if group.delimiter() == Delimiter::Parenthesis => {
            Shape::Tuple(fields(group.stream(), false, case)?)
        }
        _ => return Ok(Shape::Unit),
    };
    tokens.next();
    // Of a struct with parentheses it stands behind them.
    wheres(tokens, generics);
    Ok(shape)
}

fn variants(group: Group, container: &Container) -> Result<Vec<Variant>> {
    let mut tokens = open(group.stream());
    let mut all = Vec::new();
    while tokens.peek().is_some() {
        let (items, _) = attributes(&mut tokens)?;
        let ident = ident(&mut tokens)?;
        // `rename_all` is about the variants here, and `rename_all_fields` about what is in them.
        let shape = shape(&mut tokens, container.case_inside, &mut Generics::default())?;
        until_comma(&mut tokens, |_| false);
        tokens.next();
        let plain = plain(&ident);
        let mut names = vec![container.case.map_or(plain.clone(), |case| case.write(&plain))];
        let mut is_other = false;
        for item in items {
            match item.name.as_str() {
                "rename" => names[0] = item.text()?,
                "alias" => names.push(item.text()?),
                "other" => is_other = true,
                _ => return item.unknown("a variant", &["rename", "alias", "other"]),
            }
        }
        match &shape {
            Shape::Unit => {}
            _ if is_other => return fail(ident.span(), "`other` is for a variant without a value"),
            Shape::Tuple(fields) if container.tag.is_some() && fields.len() != 1 => {
                let text = "with `tag` a variant has named fields, or one struct: the tag stands among their names";
                return fail(ident.span(), text);
            }
            _ => {}
        }
        all.push(Variant { ident, names, is_other, shape });
    }
    Ok(all)
}

/// A name without `r#`.
fn plain(ident: &Ident) -> String {
    ident.to_string().trim_start_matches("r#").to_string()
}

fn fields(stream: TokenStream, is_named: bool, case: Option<Case>) -> Result<Vec<Field>> {
    let mut tokens = open(stream);
    let mut all: Vec<Field> = Vec::new();
    while tokens.peek().is_some() {
        let (items, docs) = attributes(&mut tokens)?;
        visibility(&mut tokens);
        let (own, name) = if is_named {
            let ident = ident(&mut tokens)?;
            tokens.next();
            let plain = plain(&ident);
            (ident.to_string(), case.map_or(plain.clone(), |case| case.write(&plain)))
        } else {
            (all.len().to_string(), all.len().to_string())
        };
        let kind = until_comma(&mut tokens, |_| false).into_iter().collect();
        tokens.next();
        let names = vec![name];
        let (rules, way) = (Rules::default(), Way::Usual);
        let mut field = Field { own, names, kind, docs, label: None, default: None, way, writes_null: false, rules };
        for item in items {
            field.take(item, is_named)?;
        }
        all.push(field);
    }
    for field in &all {
        let rules = field.rules.own.iter().chain(&field.rules.server);
        let others = rules.flat_map(|rule| &rule.others).chain(&field.rules.same_as);
        for other in others {
            if !all.iter().any(|field| field.own == other.to_string()) {
                return fail(other.span(), format!("there is no field `{other}`"));
            }
        }
    }
    in_order(&all)?;
    Ok(all)
}

/// The places of the fields, each after those that its rules name: a rule waits until these are right.
pub fn in_order(fields: &[Field]) -> Result<Vec<usize>> {
    let mut order: Vec<usize> = Vec::new();
    while order.len() < fields.len() {
        let waits = |field: &Field| {
            let mut named = field.rules.names();
            named.find(|name| !order.iter().any(|at| fields[*at].own == name.to_string())).cloned()
        };
        let next = (0..fields.len()).find(|at| !order.contains(at) && waits(&fields[*at]).is_none());
        let Some(next) = next else {
            let (_, stuck) = (0..fields.len())
                .filter(|at| !order.contains(at))
                .find_map(|at| waits(&fields[at]).map(|name| (at, name)))
                .expect("a field that cannot come next waits for another one");
            let text = "these rules wait for each other, since a rule runs only when the fields that it names are right. \
                        Put them into one: a rule of the struct, `#[uxv(rule = …)]` above it";
            return fail(stuck.span(), text);
        };
        order.push(next);
    }
    Ok(order)
}

const RULES: [&str; 11] =
    ["min", "max", "email", "url", "uuid", "date", "date_time", "password", "rule", "each", "same_as"];
const FIELD: [&str; 9] = ["rename", "alias", "label", "default", "skip", "flatten", "text", "with", "null"];

impl Field {
    fn take(&mut self, item: Item, is_named: bool) -> Result<()> {
        let needs_name = ["rename", "alias", "flatten", "skip", "null"].contains(&item.name.as_str());
        if needs_name && !is_named {
            return fail(item.span, format!("`{}` needs a field with a name", item.name));
        }
        match item.name.as_str() {
            "rename" => self.names[0] = item.text()?,
            "alias" => self.names.push(item.text()?),
            "label" => self.label = Some(item.value()?),
            "default" if item.value.is_empty() => self.default = Some(Default::OfType),
            "default" => self.default = Some(Default::Value(item.value()?)),
            "skip" => self.way = Way::Skip,
            "flatten" => self.way = Way::Flatten,
            "text" => self.way = Way::Text,
            "with" => self.way = Way::With(item.value()?),
            "null" => self.writes_null = true,
            _ => return self.rules.take(item, true),
        }
        Ok(())
    }
}

impl Rules {
    /// The other fields that the rules look at.
    pub fn names(&self) -> impl Iterator<Item = &Ident> {
        self.own.iter().flat_map(|rule| &rule.others).chain(&self.same_as)
    }

    fn take(&mut self, item: Item, of_field: bool) -> Result<()> {
        let form = match item.name.as_str() {
            "min" => return item.value().map(|value| self.min = Some(value)),
            "max" => return item.value().map(|value| self.max = Some(value)),
            "password" => {
                self.is_password = true;
                return Ok(());
            }
            "same_as" if of_field => {
                let other = item.value()?.into_iter().next();
                let Some(TokenTree::Ident(other)) = other else { return fail(item.span, "write `same_as = a_field`") };
                self.same_as = Some(other);
                return Ok(());
            }
            "rule" => return item.rule(of_field).map(|rule| self.own.push(rule)),
            "server" => return item.rule(of_field).map(|rule| self.server.push(rule)),
            "each" if of_field => {
                let mut rules = Rules::default();
                let inner = item.inside()?;
                for item in split(inner, item.span)? {
                    rules.take(item, false)?;
                }
                self.each = Some(Box::new(rules));
                return Ok(());
            }
            "email" => "email",
            "url" => "url",
            "uuid" => "uuid",
            "date" => "date",
            "date_time" => "date-time",
            _ if of_field => return item.unknown("a field", &[&RULES[..], &FIELD[..]].concat()),
            _ => return item.unknown("items", &RULES[..9]),
        };
        self.form = Some(form);
        Ok(())
    }
}

fn container(items: Vec<Item>) -> Result<Container> {
    let mut all = Container::default();
    for item in items {
        match item.name.as_str() {
            "rename_all" | "rename_all_fields" => {
                let name = item.text()?;
                let case = Case::ALL.iter().find(|(own, _)| *own == name);
                let Some((_, case)) = case else {
                    return fail(
                        item.span,
                        format!("`{}` takes one of {}", item.name, list(&Case::ALL.map(|(name, _)| name))),
                    );
                };
                let place = if item.name == "rename_all" { &mut all.case } else { &mut all.case_inside };
                *place = Some(*case);
            }
            "loose" => all.is_loose = true,
            "default" => all.has_default = true,
            "untagged" => all.is_untagged = true,
            "tag" => all.tag = Some(item.text()?),
            "in" => {
                let mut value = open(item.value()?);
                if matches!(value.peek(), Some(TokenTree::Ident(ident)) if ident.to_string() == "for") {
                    value.next();
                    all.any = generics(&mut value)?;
                }
                all.whole = Some(value.collect());
            }
            "rule" => all.own.push(item.rule(false)?),
            "server" => all.server.push(item.rule(false)?),
            _ => {
                let known =
                    ["rename_all", "rename_all_fields", "loose", "default", "tag", "untagged", "in", "rule", "server"];
                return item.unknown("a struct or an enum", &known);
            }
        }
    }
    Ok(all)
}

/// One entry of `#[uxv(…)]`.
struct Item {
    name: String,
    span: Span,
    /// What stands behind the name, with `=` if there is one.
    value: Vec<TokenTree>,
}

fn list(names: &[&str]) -> String {
    names.iter().map(|name| format!("`{name}`")).collect::<Vec<_>>().join(", ")
}

impl Item {
    fn unknown<T>(&self, place: &str, known: &[&str]) -> Result<T> {
        fail(self.span, format!("`{}` is not known for {place}. There are {}", self.name, list(known)))
    }

    /// What stands behind `=`.
    fn value(&self) -> Result<TokenStream> {
        if !is(self.value.first(), '=') || self.value.len() < 2 {
            return fail(self.span, format!("write `{} = …`", self.name));
        }
        Ok(self.value[1..].iter().cloned().collect())
    }

    /// A text in quotes behind `=`.
    fn text(&self) -> Result<String> {
        let text = self.value()?.to_string();
        let inner = text.strip_prefix('"').and_then(|text| text.strip_suffix('"'));
        match inner {
            Some(inner) if !inner.contains('\\') => Ok(inner.to_string()),
            _ => fail(self.span, format!("write `{} = \"…\"`", self.name)),
        }
    }

    /// What stands in parentheses.
    fn inside(&self) -> Result<TokenStream> {
        match &self.value[..] {
            [TokenTree::Group(group)] => Ok(group.stream()),
            _ => fail(self.span, format!("write `{}(…)`", self.name)),
        }
    }

    /// `rule = path::name` or `rule = path::name(another, field)`.
    fn rule(&self, of_field: bool) -> Result<Rule> {
        let mut path: Vec<TokenTree> = self.value()?.into_iter().collect();
        let mut others = Vec::new();
        if let Some(TokenTree::Group(group)) = path.last() {
            if !of_field {
                return fail(group.span(), "only the rule of a field can name other fields");
            }
            for token in group.stream() {
                match token {
                    TokenTree::Ident(other) => others.push(other),
                    token if is(Some(&token), ',') => {}
                    token => return fail(token.span(), "here stand names of other fields"),
                }
            }
            if others.len() > 5 {
                let text = "a rule can name five other fields. One that needs more stands above the struct and gets all of it: `#[uxv(rule = a_function)]`";
                return fail(others[5].span(), text);
            }
            path.pop();
        }
        // `name::<T>` is called `name`.
        let end = path.windows(3).position(|next| is(next.first(), ':') && is(next.get(2), '<')).unwrap_or(path.len());
        let Some(TokenTree::Ident(name)) = path[..end].last() else {
            return fail(self.span, "write `rule = a_function`");
        };
        let (name, span) = (plain(name), name.span());
        Ok(Rule { span, path: path.into_iter().collect(), name, others })
    }
}

/// The attributes in front of something: those of uxv, and the lines of documentation.
fn attributes(tokens: &mut Tokens) -> Result<(Vec<Item>, Vec<TokenTree>)> {
    let (mut items, mut docs) = (Vec::new(), Vec::new());
    while is(tokens.peek(), '#') {
        tokens.next();
        let Some(TokenTree::Group(group)) = tokens.next() else { break };
        let inner: Vec<TokenTree> = group.stream().into_iter().collect();
        match &inner[..] {
            [TokenTree::Ident(name), TokenTree::Group(group)] if name.to_string() == "uxv" => {
                items.extend(split(group.stream(), name.span())?);
            }
            [TokenTree::Ident(name), _, TokenTree::Literal(text)] if name.to_string() == "doc" => {
                docs.push(TokenTree::Literal(text.clone()));
            }
            _ => {}
        }
    }
    Ok((items, docs))
}

fn split(stream: TokenStream, span: Span) -> Result<Vec<Item>> {
    let mut tokens = open(stream);
    let mut items: Vec<Item> = Vec::new();
    while let Some(token) = tokens.next() {
        let TokenTree::Ident(name) = token else { return fail(token.span(), "expected a name such as `min`") };
        let mut value = until_comma(&mut tokens, |_| false);
        tokens.next();
        // A comma in an expression, as in `a < b, c > d`, would end up here. Nobody writes that in an attribute.
        if let [TokenTree::Group(group)] = &value[..] {
            if group.delimiter() != Delimiter::Parenthesis {
                return fail(group.span(), "expected `(…)`");
            }
        } else if !value.is_empty() && !is(value.first(), '=') {
            return fail(value.remove(0).span(), "expected `=`, `(` or `,`");
        }
        items.push(Item { name: name.to_string(), span: name.span(), value });
    }
    if items.is_empty() { fail(span, "`#[uxv()]` says nothing") } else { Ok(items) }
}

/// How names are written in JSON.
#[derive(Clone, Copy)]
pub enum Case {
    Camel,
    Snake,
    Kebab,
    Pascal,
    Scream,
    Lower,
    Upper,
}

impl Case {
    const ALL: [(&'static str, Case); 7] = [
        ("camelCase", Case::Camel),
        ("snake_case", Case::Snake),
        ("kebab-case", Case::Kebab),
        ("PascalCase", Case::Pascal),
        ("SCREAMING_SNAKE_CASE", Case::Scream),
        ("lowercase", Case::Lower),
        ("UPPERCASE", Case::Upper),
    ];

    /// Of the name of a field, `in_this_way`, or of a variant, `InThisWay`.
    fn write(self, name: &str) -> String {
        let mut words: Vec<String> = Vec::new();
        for part in name.split('_').filter(|part| !part.is_empty()) {
            for (index, char) in part.chars().enumerate() {
                if index == 0 || char.is_uppercase() {
                    words.push(String::new());
                }
                words.last_mut().expect("the first one begins a word").extend(char.to_lowercase());
            }
        }
        let large = |word: &String| {
            let mut chars = word.chars();
            chars.next().into_iter().flat_map(char::to_uppercase).chain(chars).collect::<String>()
        };
        match self {
            Case::Camel => {
                words.iter().enumerate().map(|(at, word)| if at == 0 { word.clone() } else { large(word) }).collect()
            }
            Case::Pascal => words.iter().map(large).collect(),
            Case::Snake => words.join("_"),
            Case::Kebab => words.join("-"),
            Case::Scream => words.join("_").to_uppercase(),
            Case::Lower => name.to_lowercase(),
            Case::Upper => name.to_uppercase(),
        }
    }
}
