//! Writes the code. It is put together as text, and what comes from the app goes in as it was, so that the compiler
//! shows a mistake where it is.

use proc_macro::{Group, Span, TokenStream, TokenTree};

use crate::input::{Body, Container, Default, Field, Input, Rules, Shape, Variant, Way};
use crate::{Problem, Result};

/// What goes into the text later, under a name.
#[derive(std::default::Default)]
struct Parts(Vec<TokenStream>);

const PART: &str = "__uxv_part_";

impl Parts {
    fn put(&mut self, tokens: TokenStream) -> String {
        self.0.push(tokens);
        format!("{PART}{}", self.0.len() - 1)
    }

    /// Code that the compiler shows at this place if something is wrong with it.
    fn put_at(&mut self, span: Span, code: &str) -> String {
        fn place(code: TokenStream, span: Span) -> TokenStream {
            let move_to = |mut token: TokenTree| {
                if let TokenTree::Group(group) = &token {
                    token = TokenTree::Group(Group::new(group.delimiter(), place(group.stream(), span)));
                }
                token.set_span(span);
                token
            };
            code.into_iter().map(move_to).collect()
        }
        let code = code.parse().unwrap_or_default();
        // With a space, since another name may follow.
        self.put(place(code, span)) + " "
    }

    fn fill(&self, code: TokenStream) -> TokenStream {
        code.into_iter()
            .flat_map(|token| match token {
                TokenTree::Ident(ident) => match ident.to_string().strip_prefix(PART).map(str::parse::<usize>) {
                    Some(Ok(place)) => self.fill(self.0[place].clone()),
                    _ => TokenTree::Ident(ident).into(),
                },
                TokenTree::Group(group) => {
                    let mut filled = Group::new(group.delimiter(), self.fill(group.stream()));
                    filled.set_span(group.span());
                    TokenTree::Group(filled).into()
                }
                other => TokenStream::from(other),
            })
            .collect()
    }
}

pub fn all(input: Input) -> Result<TokenStream> {
    let mut parts = Parts::default();
    let name = input.name.to_string();
    let span = input.name.span();
    let words = words(&input.docs, &mut parts);
    let has_wheres = !input.generics.wheres.is_empty();
    let whole = match &input.attributes.whole {
        Some(whole) => parts.put(whole.clone()),
        None => "Self".to_string(),
    };
    let made = match &input.body {
        Body::Struct(shape) => of_struct(shape, &input.attributes, &words, &whole, &mut parts),
        Body::Enum(variants) => of_enum(variants, &input.attributes, &words, &whole, &mut parts),
    };
    let generics = input.generics;
    let types = generics.types;
    let (params, names, wheres) = (parts.put(generics.params), parts.put(generics.names), parts.put(generics.wheres));
    let Made { uxv, fields, walk, alone, serve: [serve, serve_alone] } = made;
    let constants = match &input.body {
        Body::Struct(Shape::Named(fields)) => constants(fields, &mut parts),
        _ => String::new(),
    };
    let fields = fields.map_or(String::new(), |fields| {
        format!(
            "#[automatically_derived] impl<{params}> ::uxv::made::Fields for {name} {names} {wheres} {{ {fields} }}"
        )
    });
    // A struct is a whole of its own and stands anywhere, or a part of the one that it names.
    let (whole, outer, more, given) = match &input.attributes.whole {
        Some(whole) => (parts.put(whole.clone()), parts.put(whole.clone()), String::new(), "let whole = __outer;"),
        None => (
            "Self".to_string(),
            "__Outer".to_string(),
            "__Outer".to_string(),
            "let whole = self; let __from = at.begin();",
        ),
    };
    let any = parts.put(input.attributes.any.params.clone());
    let back = if more.is_empty() { "" } else { "at.from(__from);" };
    // What a generic struct holds has to fit as well. A field that holds the struct itself would ask in circles.
    let generic: Vec<String> = match types.is_empty() {
        true => Vec::new(),
        false => {
            let is_asked =
                |field: &&Field| mentions(&field.kind, &types) && !mentions(&field.kind, std::slice::from_ref(&name));
            let usual = |field: &&Field| matches!(field.way, Way::Usual | Way::Flatten);
            held(&input.body)
                .into_iter()
                .filter(usual)
                .filter(is_asked)
                .map(|field| parts.put(field.kind.clone()))
                .collect()
        }
    };
    let bounds = |whole: &str| {
        let all: String = types.iter().chain(&generic).map(|kind| format!("{kind}: ::uxv::Part<{whole}>, ")).collect();
        match (all.is_empty(), has_wheres) {
            (true, _) => wheres.clone(),
            (false, true) => format!("{wheres} {all}"),
            (false, false) => format!("where {all}"),
        }
    };
    let (wheres_and, wheres_alone) = (bounds(&whole), bounds(ALONE));
    let own: String = input
        .attributes
        .own
        .iter()
        .map(|rule| {
            let path = parts.put(rule.path.clone());
            let call =
                format!("::uxv::made::of_all::<{whole}, _, _, _>({path}, {:?}, self, {SOME}(whole), at);", rule.name);
            parts.put_at(rule.span, &call)
        })
        .collect();
    let of_server = |whole: &str, given: &str, parts: &mut Parts| -> String {
        let call = |rule: &crate::input::Rule| {
            let path = parts.put(rule.path.clone());
            let call = format!("at.rule::<{path}, {whole}, _, _, _>({:?}, self, (), {given});", rule.name);
            parts.put_at(rule.span, &call)
        };
        input.attributes.server.iter().map(call).collect()
    };
    let served = of_server(&whole, "::core::option::Option::Some(whole)", &mut parts);
    // A part can be checked alone too, without the rules for which it needs its whole.
    let alone = match &input.attributes.whole {
        None => String::new(),
        Some(_) => {
            let is_known = input.attributes.any.params.is_empty();
            let own: String = input
                .attributes
                .own
                .iter()
                .filter(|_| is_known)
                .map(|rule| {
                    let path = parts.put(rule.path.clone());
                    let call =
                        format!("::uxv::made::of_all::<{outer}, _, _, _>({path}, {:?}, self, {NONE}, at);", rule.name);
                    parts.put_at(rule.span, &call)
                })
                .collect();
            let served = if is_known { of_server(&outer, NONE, &mut parts) } else { String::new() };
            format!(
                "#[automatically_derived] #[allow(clippy::all, unused)] \
                 impl<{params}> ::uxv::Part<{ALONE}> for {name} {names} {wheres_alone} {{ \
                     fn walk(&self, whole: &{ALONE}, at: &mut ::uxv::Check) {{ {alone} {own} }} \
                     fn serve<'__a>(&'__a self, whole: &'__a {ALONE}, at: &mut ::uxv::made::Serving<'__a>) {{ {serve_alone} {served} }} \
                 }}"
            )
        }
    };
    let asks = {
        let usual = |field: &&Field| matches!(field.way, Way::Usual | Way::Flatten) && !is_plain(&field.kind);
        let fields: Vec<&Field> = held(&input.body);
        let mut all: String = fields
            .iter()
            .copied()
            .filter(usual)
            .map(|field| {
                let kind = parts.put(field.kind.clone());
                format!("::core::marker::PhantomData<<{kind} as ::uxv::made::Asks>::Of<__C>>, ")
            })
            .collect();
        let of_fields = fields
            .iter()
            .flat_map(|field| field.rules.server.iter().chain(field.rules.each.iter().flat_map(|each| &each.server)));
        for rule in of_fields.chain(&input.attributes.server) {
            let path = parts.put(rule.path.clone());
            let kind = format!("<{path} as ::uxv::made::OnServer>::Context");
            all.push_str(&parts.put_at(rule.span, &format!("::uxv::made::Needs<__C, {kind}>, ")));
        }
        let inner = parts.put(generics.inner);
        let asked: String = types.iter().map(|name| format!("{name}: ::uxv::made::Asks, ")).collect();
        let wheres = match (asked.is_empty(), has_wheres) {
            (true, _) => wheres.clone(),
            (false, true) => format!("{wheres} {asked}"),
            (false, false) => format!("where {asked}"),
        };
        let types: String = types.iter().map(|name| format!("{name}, ")).collect();
        format!(
            "#[automatically_derived] #[allow(dead_code, private_interfaces, private_bounds, unreachable_pub, missing_docs, clippy::all)] \
             const _: () = {{ \
                 pub struct Asked<{params} __C>({all} ::core::marker::PhantomData<fn() -> ({types} __C,)>) {wheres}; \
                 impl<{params}> ::uxv::made::Asks for {name} {names} {wheres} {{ type Of<__C> = Asked<{inner} __C>; }} \
             }};"
        )
    };
    let code = format!(
        "{alone} #[automatically_derived] #[allow(clippy::all, unused)] impl<{params}> ::uxv::Uxv for {name} {names} {wheres} {{ {uxv} }} {fields} \
         #[automatically_derived] #[allow(clippy::all, unused)] \
         impl<{params} {any} {more}> ::uxv::Part<{outer}> for {name} {names} {wheres_and} {{ \
             fn walk(&self, __outer: &{outer}, at: &mut ::uxv::Check) {{ {given} {walk} {own} {back} }} \
             fn serve<'__a>(&'__a self, __outer: &'__a {outer}, at: &mut ::uxv::made::Serving<'__a>) {{ {given} {serve} {served} {back} }} \
         }} \
         {asks} \
         #[automatically_derived] impl<{params}> ::uxv::made::Nested for {name} {names} {wheres} {{ type Inside = Self; }} \
         #[automatically_derived] #[allow(dead_code, missing_docs, unreachable_pub, private_interfaces, private_bounds)] \
         impl<{params}> {name} {names} {wheres} {{ {constants} }}"
    );
    let code = code.parse().map_err(|error| Problem(span, format!("uxv has written code that is none: {error}")))?;
    Ok(parts.fill(code))
}

/// All fields, also those of variants.
fn held(body: &Body) -> Vec<&Field> {
    fn of(shape: &Shape) -> &[Field] {
        match shape {
            Shape::Unit => &[],
            Shape::Tuple(fields) | Shape::Named(fields) => fields,
        }
    }
    match body {
        Body::Struct(shape) => of(shape).iter().collect(),
        Body::Enum(variants) => variants.iter().flat_map(|variant| of(&variant.shape)).collect(),
    }
}

/// Whether one of these names stands in a type.
fn mentions(kind: &TokenStream, names: &[String]) -> bool {
    kind.clone().into_iter().any(|token| match token {
        TokenTree::Ident(ident) => names.contains(&ident.to_string()),
        TokenTree::Group(group) => mentions(&group.stream(), names),
        _ => false,
    })
}

/// `SignUp::EMAIL`, a name for each field that the compiler knows.
fn constants(fields: &[Field], parts: &mut Parts) -> String {
    let of = |field: &&Field| !matches!(field.way, Way::Skip | Way::Flatten);
    let write = |field: &Field| {
        let (constant, kind) = (field.own.trim_start_matches("r#").to_uppercase(), parts.put(field.kind.clone()));
        format!("pub const {constant}: ::uxv::Field<Self, {kind}> = ::uxv::Field::new({:?});", field.names[0])
    };
    fields.iter().filter(of).map(write).collect()
}

struct Made {
    uxv: String,
    /// For those that have names, which can stand among those of another struct.
    fields: Option<String>,
    /// Runs the rules that read `whole`.
    walk: String,
    /// Goes through what is in it, where it has no whole.
    alone: String,
    /// Collects the rules for a server: in its whole, and alone.
    serve: [String; 2],
}

const READ: &str = "fn read(json: ::uxv::Json<'_>, at: &mut ::uxv::Check) -> ::core::option::Option<Self>";
const WRITE: &str = "fn write(&self, out: &mut ::std::string::String)";
const SCHEMA: &str = "fn schema(schemas: &mut ::uxv::Schemas) -> ::uxv::Json<'static>";
const CHECK: &str = "fn check_in(&self, at: &mut ::uxv::Check)";
const SOME: &str = "::core::option::Option::Some";
const NONE: &str = "::core::option::Option::None";

fn words(docs: &[TokenTree], parts: &mut Parts) -> String {
    let lines: Vec<String> = docs.iter().map(|line| parts.put(line.clone().into())).collect();
    format!("&[{}]", lines.join(", "))
}

/// When rules run, with the code for the type of the whole.
#[derive(Clone, Copy)]
enum Phase<'a> {
    /// While the data is read, or for a value that the program has made.
    Near(&'a str),
    /// Once all of it is there: only the rules that read the whole.
    Far(&'a str),
    /// The same for a struct with `in = for<T> …`: all of its own rules, since before nobody knows the `T`.
    Late(&'a str),
    /// For a struct with `in = …` that stands in nothing: only what is in it, without rules that read a whole.
    Alone,
    /// Collects the rules for a server.
    Serve(&'a str),
    /// The same for a struct that stands in nothing. The type of the whole is there only if it is known.
    ServeAlone(Option<&'a str>),
}

const ALONE: &str = "::uxv::made::Alone";

impl Phase<'_> {
    /// Goes into a value.
    fn into(self, field: &Field, value: &str, parts: &mut Parts) -> String {
        let (whole, run) = match self {
            Phase::Near(_) => return format!("::uxv::Uxv::check_in({value}, at);"),
            _ if is_plain(&field.kind) => return String::new(),
            Phase::Far(whole) | Phase::Late(whole) => (whole, "walk"),
            Phase::Alone => (ALONE, "walk"),
            Phase::Serve(whole) => (whole, "serve"),
            Phase::ServeAlone(_) => (ALONE, "serve"),
        };
        let kind = parts.put(field.kind.clone());
        let span = field.kind.clone().into_iter().next().map_or_else(Span::call_site, |token| token.span());
        parts.put_at(span, &format!("<{kind} as ::uxv::Part<{whole}>>::{run}({value}, whole, at);"))
    }
}

/// How the rules for a server are collected, in the whole and alone.
fn serving<'a>(attributes: &Container, whole: &'a str) -> [Phase<'a>; 2] {
    [Phase::Serve(whole), Phase::ServeAlone(attributes.any.params.is_empty().then_some(whole))]
}

fn phases<'a>(attributes: &Container, whole: &'a str) -> (Phase<'a>, Phase<'a>) {
    match attributes.any.params.is_empty() {
        true => (Phase::Near(whole), Phase::Far(whole)),
        false => (Phase::Near(""), Phase::Late(whole)),
    }
}

/// Whether nothing in this type can have rules, so that nobody has to go through a list of numbers.
fn is_plain(kind: &TokenStream) -> bool {
    const PLAIN: [&str; 21] = [
        "String", "bool", "char", "u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128",
        "isize", "f32", "f64", "Option", "Vec", "Box", "str",
    ];
    kind.clone().into_iter().all(|token| match token {
        TokenTree::Ident(ident) => PLAIN.contains(&ident.to_string().as_str()),
        TokenTree::Punct(punct) => matches!(punct.as_char(), '<' | '>' | ','),
        _ => false,
    })
}

fn of_struct(shape: &Shape, attributes: &Container, words: &str, whole: &str, parts: &mut Parts) -> Made {
    let (near, far) = phases(attributes, whole);
    let of_self: fn(&Field) -> String = |field| format!("(&self.{})", field.own);
    match shape {
        Shape::Unit => Made {
            uxv: format!(
                "{READ} {{ <() as ::uxv::Uxv>::read(json, at).map(|_| Self) }}
                {WRITE} {{ out.push_str(\"null\"); }}
                {SCHEMA} {{ <() as ::uxv::Uxv>::schema(schemas) }}"
            ),
            fields: None,
            walk: String::new(),
            alone: String::new(),
            serve: [String::new(), String::new()],
        },
        Shape::Named(fields) => {
            let code = Named::new(fields, attributes.has_default, near, parts);
            let close = if attributes.is_loose { "" } else { "object.close(at);" };
            let default = match attributes.has_default {
                true => "let __default: Self = ::core::default::Default::default();",
                false => "",
            };
            Made {
                uxv: format!(
                    "{READ} {{
                        let mut object = ::uxv::made::Object::open(json, at)?;
                        let value = <Self as ::uxv::made::Fields>::read_fields(&mut object, at);
                        {close}
                        value
                    }}
                    {WRITE} {{
                        ::uxv::made::Entries::write(out, |entries| ::uxv::made::Fields::write_fields(self, entries));
                    }}
                    {SCHEMA} {{
                        schemas.named::<Self>(|schemas| {{
                            let mut shape = ::uxv::made::Shape::default();
                            <Self as ::uxv::made::Fields>::shape(&mut shape, schemas);
                            ::uxv::made::described(shape.end({loose}), {words})
                        }})
                    }}
                    {CHECK} {{ {check} }}",
                    loose = attributes.is_loose,
                    check = check_named(fields, of_self, near, parts),
                ),
                walk: check_named(fields, of_self, far, parts),
                alone: check_named(fields, of_self, Phase::Alone, parts),
                serve: serving(attributes, whole).map(|phase| check_named(fields, of_self, phase, parts)),
                fields: Some(format!(
                    "fn read_fields(object: &mut ::uxv::made::Object<'_>, at: &mut ::uxv::Check) -> ::core::option::Option<Self> {{
                        {default}
                        {read}
                        {SOME}(Self {{ {all} }})
                    }}
                    fn write_fields(&self, entries: &mut ::uxv::made::Entries<'_>) {{ {write} }}
                    fn shape(shape: &mut ::uxv::made::Shape, schemas: &mut ::uxv::Schemas) {{ {shape} }}",
                    read = code.read,
                    all = code.all,
                    write = write_named(fields, of_self, parts),
                    shape = code.shape,
                )),
            }
        }
        Shape::Tuple(fields) => {
            let content = tuple(fields, near, parts);
            // One field alone is the value itself, with what may be missing in it.
            let like_it = match &fields[..] {
                [field] if matches!(field.way, Way::Usual) => {
                    let kind = parts.put(field.kind.clone());
                    format!(
                        "fn null() -> ::core::option::Option<Self> {{ <{kind} as ::uxv::Uxv>::null().map(Self) }}
                        fn missing() -> ::core::option::Option<Self> {{ <{kind} as ::uxv::Uxv>::missing().map(Self) }}
                        fn is_missing(&self) -> bool {{ ::uxv::Uxv::is_missing(&self.0) }}"
                    )
                }
                _ => String::new(),
            };
            Made {
                uxv: format!(
                    "{READ} {{ {read} {SOME}(Self({all})) }}
                    {WRITE} {{ {write} }}
                    {SCHEMA} {{ schemas.named::<Self>(|schemas| ::uxv::made::described({schema}, {words})) }}
                    {CHECK} {{ {check} }}
                    {like_it}",
                    read = content.read,
                    all = content.all,
                    write = write_tuple(fields, of_self, parts),
                    schema = content.schema,
                    check = check_tuple(fields, of_self, near, parts),
                ),
                fields: None,
                walk: check_tuple(fields, of_self, far, parts),
                alone: check_tuple(fields, of_self, Phase::Alone, parts),
                serve: serving(attributes, whole).map(|phase| check_tuple(fields, of_self, phase, parts)),
            }
        }
    }
}

/// How a field is read from `json`.
fn read_one(field: &Field, parts: &mut Parts) -> String {
    let kind = parts.put(field.kind.clone());
    match &field.way {
        Way::Text => format!("::uxv::made::read_text::<{kind}>(json, at)"),
        Way::With(path) => format!("{}::read(json, at)", parts.put(path.clone())),
        _ => format!("<{kind} as ::uxv::Uxv>::read(json, at)"),
    }
}

fn write_one(field: &Field, value: &str, parts: &mut Parts) -> String {
    match &field.way {
        Way::Text => format!("::uxv::made::write_as_text({value}, out)"),
        Way::With(path) => format!("{}::write({value}, out)", parts.put(path.clone())),
        _ => format!("::uxv::Uxv::write({value}, out)"),
    }
}

fn schema_one(field: &Field, parts: &mut Parts) -> String {
    let kind = parts.put(field.kind.clone());
    let mut schema = match &field.way {
        Way::Text => "::uxv::of_type(\"string\")".to_string(),
        Way::With(path) => format!("{}::schema(schemas)", parts.put(path.clone())),
        _ => format!("<{kind} as ::uxv::Uxv>::schema(schemas)"),
    };
    if let Some(label) = &field.label {
        schema.push_str(&format!(".with(\"title\", {})", parts.put(label.clone())));
    }
    schema.push_str(&keywords(&field.rules, &kind, parts));
    if let (Some(Default::Value(value)), Way::Usual) = (&field.default, &field.way) {
        let value = parts.put(value.clone());
        schema.push_str(&format!(".with(\"default\", ::uxv::made::value_of::<{kind}>(&({value})))"));
    }
    format!("::uxv::made::described({schema}, {})", words(&field.docs, parts))
}

/// The rules that JSON Schema has words for.
fn keywords(rules: &Rules, kind: &str, parts: &mut Parts) -> String {
    let mut all = String::new();
    for (limit, place) in [(&rules.min, 0), (&rules.max, 1)] {
        if let Some(limit) = limit {
            let limit = parts.put(limit.clone());
            all.push_str(&format!(
                ".with(::uxv::made::codes::<{kind}>().{place}, ::uxv::made::limit::<{kind}>({limit}))"
            ));
        }
    }
    match rules.form {
        Some("url") => all.push_str(".with(\"format\", \"uri\")"),
        Some(form) => all.push_str(&format!(".with(\"format\", \"{form}\")")),
        None if rules.is_password => all.push_str(".with(\"format\", \"password\")"),
        None => {}
    }
    if let Some(each) = &rules.each {
        let inner = keywords(each, &format!("<{kind} as ::uxv::made::Items>::Item"), parts);
        if !inner.is_empty() {
            all = format!("{all}.with_items(|items| items{inner})");
        }
    }
    all
}

/// The checks of a field whose value is `__v`. `__o3` is the fourth field, and `__w3` whether that is right.
fn checks(rules: &Rules, fields: &[Field], phase: Phase, parts: &mut Parts) -> String {
    let mut all = String::new();
    let place = |other: &proc_macro::Ident| fields.iter().position(|field| field.own == other.to_string()).unwrap_or(0);
    if let Phase::Near(_) = phase {
        for (limit, name) in [(&rules.min, "min"), (&rules.max, "max")] {
            if let Some(limit) = limit {
                all.push_str(&format!("::uxv::made::{name}(__v, {}, at);", parts.put(limit.clone())));
            }
        }
        if let Some(form) = rules.form {
            all.push_str(&format!("::uxv::made::form(__v, {form:?}, at);"));
        }
        if let Some(other) = &rules.same_as {
            let (at, name) = (place(other), &fields[place(other)].names[0]);
            all.push_str(&format!(
                "if let ({SOME}(__o), true) = (__r{at}, __w{at}) {{ ::uxv::made::same(__v, __o, {name:?}, at); }}"
            ));
        }
    }
    for rule in &rules.own {
        // Nobody knows the whole yet, not even its type.
        if matches!(phase, Phase::Near("") | Phase::Alone | Phase::Serve(_) | Phase::ServeAlone(_)) {
            break;
        }
        let path = parts.put(rule.path.clone());
        let others: Vec<usize> = rule.others.iter().map(place).collect();
        let list = |write: &dyn Fn(&usize) -> String| others.iter().map(write).collect::<String>();
        let given = list(&|at| format!("__o{at}, "));
        // One function for both phases, so that a mistake is shown once.
        let (whole, given_whole) = match phase {
            Phase::Near(whole) => (whole, NONE.to_string()),
            Phase::Far(whole) | Phase::Late(whole) => (whole, format!("{SOME}(whole)")),
            _ => (ALONE, NONE.to_string()),
        };
        let run = if matches!(phase, Phase::Late(_)) { "late" } else { "rule" };
        let call = format!(
            "::uxv::made::{run}::<{whole}, _, _, _, _>({path}, {:?}, __v, ({given}), {given_whole}, at);",
            rule.name
        );
        let call = parts.put_at(rule.span, &call);
        let (found, looked) =
            (list(&|at| format!("{SOME}(__o{at}), true, ")), list(&|at| format!("__r{at}, __w{at}, ")));
        all.push_str(&match others.is_empty() {
            true => call,
            false => format!("if let ({found}) = ({looked}) {{ {call} }}"),
        });
    }
    let served = match phase {
        Phase::Serve(whole) => Some((whole, format!("{SOME}(whole)"))),
        Phase::ServeAlone(Some(whole)) => Some((whole, NONE.to_string())),
        _ => None,
    };
    for rule in rules.server.iter().filter(|_| served.is_some()) {
        let (whole, given_whole) = served.clone().unwrap_or_default();
        let path = parts.put(rule.path.clone());
        let others: Vec<usize> = rule.others.iter().map(place).collect();
        let list = |write: &dyn Fn(&usize) -> String| others.iter().map(write).collect::<String>();
        let given = list(&|at| format!("__o{at}, "));
        let call = format!("at.rule::<{path}, {whole}, _, _, _>({:?}, __v, ({given}), {given_whole});", rule.name);
        let call = parts.put_at(rule.span, &call);
        let (found, looked) = (list(&|at| format!("{SOME}(__o{at}), ")), list(&|at| format!("__r{at}, ")));
        all.push_str(&format!("if let ({found}) = ({looked}) {{ {call} }}"));
    }
    if let Some(each) = &rules.each {
        let inner = checks(each, fields, phase, parts);
        if !inner.is_empty() {
            all.push_str(&format!("::uxv::made::Items::each(__v, |__i, __v| at.item(__i, |at| {{ {inner} }}));"));
        }
    }
    all
}

/// Runs the rules of all fields, where `__r0` and so on are those that there are. A field comes after those that its
/// rules name, and these rules run only when those are right: one mistake is not to become two.
fn rules(fields: &[Field], phase: Phase, place: impl Fn(usize, &Field, &str) -> String, parts: &mut Parts) -> String {
    let order = crate::input::in_order(fields).unwrap_or_default();
    let mut all = String::new();
    for at in order {
        let field = &fields[at];
        let code = checks(&field.rules, fields, phase, parts);
        if !code.is_empty() {
            all.push_str(&format!("if let {SOME}(__v) = __r{at} {{ {} }}", place(at, field, &code)));
        }
        let waits = !matches!(phase, Phase::Serve(_) | Phase::ServeAlone(_));
        if waits && fields.iter().any(|other| other.rules.names().any(|name| name.to_string() == field.own)) {
            // Rules that have not run say nothing: a field is right only if those that it waits for are right too.
            let others: String = field
                .rules
                .names()
                .filter_map(|name| fields.iter().position(|other| other.own == name.to_string()))
                .map(|other| format!("__w{other} && "))
                .collect();
            let own = match field.way {
                Way::Flatten | Way::Skip => "true".to_string(),
                _ => place(at, field, "at.is_right()").trim_end_matches(';').to_string(),
            };
            all.push_str(&format!("let __w{at} = {others}{own};"));
        }
    }
    all
}

fn in_field(_: usize, field: &Field, code: &str) -> String {
    format!("at.key({:?}, |at| {{ {code} }});", field.names[0])
}

struct Named {
    /// Gives `__f0` and so on, and runs their rules.
    read: String,
    /// What stands in the braces of the new value.
    all: String,
    shape: String,
}

impl Named {
    /// Reads from `object`.
    fn new(fields: &[Field], has_default: bool, near: Phase, parts: &mut Parts) -> Named {
        let mut read = String::new();
        // What is flattened gets what the others have left.
        let (rest, own): (Vec<_>, Vec<_>) =
            fields.iter().enumerate().partition(|(_, field)| matches!(field.way, Way::Flatten));
        for (at, field) in own.into_iter().chain(rest) {
            let kind = parts.put(field.kind.clone());
            let missing = match &field.default {
                Some(Default::OfType) => format!("{SOME}(::core::default::Default::default())"),
                Some(Default::Value(value)) => format!("{SOME}({})", parts.put(value.clone())),
                None if has_default => format!("{SOME}(__default.{})", field.own),
                None if matches!(field.way, Way::Skip) => format!("{SOME}(::core::default::Default::default())"),
                None if matches!(field.way, Way::Usual) => format!("<{kind} as ::uxv::Uxv>::missing()"),
                None => NONE.to_string(),
            };
            let value = match field.way {
                Way::Skip => missing,
                Way::Flatten => format!("<{kind} as ::uxv::made::Fields>::read_fields(object, at)"),
                _ => {
                    let one = read_one(field, parts);
                    format!("object.field(&{:?}, at, || {missing}, |json, at| {one})", field.names)
                }
            };
            read.push_str(&format!("let __f{at}: ::core::option::Option<{kind}> = {value};"));
        }
        for at in 0..fields.len() {
            read.push_str(&format!("let __r{at} = __f{at}.as_ref();"));
        }
        read.push_str(&rules(fields, near, in_field, parts));
        let all = fields.iter().enumerate().map(|(at, field)| format!("{}: __f{at}?, ", field.own)).collect();
        let mut shape = String::new();
        for field in fields {
            let kind = parts.put(field.kind.clone());
            match field.way {
                Way::Skip => {}
                Way::Flatten => shape.push_str(&format!("<{kind} as ::uxv::made::Fields>::shape(shape, schemas);")),
                _ => {
                    let needed = match (&field.default, &field.way) {
                        (None, Way::Usual) if !has_default => format!("<{kind} as ::uxv::Uxv>::missing().is_none()"),
                        (None, _) => (!has_default).to_string(),
                        _ => "false".to_string(),
                    };
                    let schema = schema_one(field, parts);
                    shape.push_str(&format!("shape.field({:?}, {schema}, {needed});", field.names[0]));
                }
            }
        }
        Named { read, all, shape }
    }
}

/// Runs the rules for a value that is there.
fn check_named(fields: &[Field], value: impl Fn(&Field) -> String, phase: Phase, parts: &mut Parts) -> String {
    let mut code = String::new();
    for (at, field) in fields.iter().enumerate() {
        let value = value(field);
        code.push_str(&format!("let __r{at} = {SOME}({value});"));
        let into = phase.into(field, &value, parts);
        match field.way {
            Way::Usual if !into.is_empty() => code.push_str(&in_field(at, field, &into)),
            Way::Flatten => code.push_str(&into),
            _ => {}
        }
    }
    code + &rules(fields, phase, in_field, parts)
}

/// Writes into `entries`.
fn write_named(fields: &[Field], value: impl Fn(&Field) -> String, parts: &mut Parts) -> String {
    let write = |field: &Field| {
        let (name, value) = (&field.names[0], value(field));
        match field.way {
            Way::Skip => String::new(),
            Way::Flatten => format!("::uxv::made::Fields::write_fields({value}, entries);"),
            Way::Usual if !field.writes_null => format!("entries.field({name:?}, {value});"),
            _ => format!("entries.entry({name:?}, |out| {});", write_one(field, &value, parts)),
        }
    };
    fields.iter().map(write).collect()
}

struct Tuple {
    read: String,
    all: String,
    schema: String,
}

/// Reads from `json`. One field is the value itself, and more of them are a list.
fn tuple(fields: &[Field], near: Phase, parts: &mut Parts) -> Tuple {
    let (mut read, mut schemas) = (String::new(), Vec::new());
    if let [field] = fields {
        let (kind, one) = (parts.put(field.kind.clone()), read_one(field, parts));
        read = format!("let __f0: ::core::option::Option<{kind}> = {one};");
        schemas.push(schema_one(field, parts));
    } else {
        let names: Vec<String> = (0..fields.len()).map(|at| format!("__j{at}")).collect();
        read.push_str(&format!("let [{}] = ::uxv::made::exactly::<{}>(json, at)?;", names.join(", "), fields.len()));
        for (at, field) in fields.iter().enumerate() {
            let (kind, one) = (parts.put(field.kind.clone()), read_one(field, parts));
            read.push_str(&format!(
                "let __f{at}: ::core::option::Option<{kind}> = {{ let json = __j{at}; at.item({at}, |at| {one}) }};"
            ));
            schemas.push(schema_one(field, parts));
        }
    }
    for at in 0..fields.len() {
        read.push_str(&format!("let __r{at} = __f{at}.as_ref();"));
    }
    read.push_str(&rules(fields, near, in_place(fields.len()), parts));
    let schema = match &schemas[..] {
        [one] => one.clone(),
        all => format!("::uxv::made::tuple(::std::vec![{}])", all.join(", ")),
    };
    Tuple { read, all: (0..fields.len()).map(|at| format!("__f{at}?, ")).collect(), schema }
}

fn in_place(count: usize) -> impl Fn(usize, &Field, &str) -> String {
    move |at, _, code| if count == 1 { code.to_string() } else { format!("at.item({at}, |at| {{ {code} }});") }
}

fn write_tuple(fields: &[Field], value: impl Fn(&Field) -> String, parts: &mut Parts) -> String {
    let mut all: Vec<String> = fields.iter().map(|field| write_one(field, &value(field), parts)).collect();
    if all.len() == 1 {
        return all.remove(0);
    }
    let all: Vec<String> = all.iter().map(|one| format!("&|out| {one}")).collect();
    format!("::uxv::made::write_list(out, &[{}])", all.join(", "))
}

fn check_tuple(fields: &[Field], value: impl Fn(&Field) -> String, phase: Phase, parts: &mut Parts) -> String {
    let place = in_place(fields.len());
    let mut code = String::new();
    for (at, field) in fields.iter().enumerate() {
        let value = value(field);
        code.push_str(&format!("let __r{at} = {SOME}({value});"));
        let into = phase.into(field, &value, parts);
        if matches!(field.way, Way::Usual) && !into.is_empty() {
            code.push_str(&place(at, field, &into));
        }
    }
    code + &rules(fields, phase, place, parts)
}

/// The name that a field of a variant has in the code.
fn bound(field: &Field) -> String {
    format!("__b_{}", field.own.trim_start_matches("r#"))
}

/// `Self::Name { a: __b_a }` to take a variant apart.
fn pattern(variant: &Variant) -> String {
    let name = &variant.ident;
    match &variant.shape {
        Shape::Unit => format!("Self::{name}"),
        Shape::Tuple(fields) => {
            format!("Self::{name}({})", fields.iter().map(|field| bound(field) + ", ").collect::<String>())
        }
        Shape::Named(fields) => {
            let all: String = fields.iter().map(|field| format!("{}: {}, ", field.own, bound(field))).collect();
            format!("Self::{name} {{ {all} }}")
        }
    }
}

fn of_enum(variants: &[Variant], attributes: &Container, words: &str, whole: &str, parts: &mut Parts) -> Made {
    let (near, far) = phases(attributes, whole);
    let [serve, serve_alone] = serving(attributes, whole);
    // What runs in the variants, each in a `match` of its own.
    let mut walks = [const { String::new() }; 4];
    let (mut read, mut write, mut check) = (String::new(), String::new(), String::new());
    let (mut schemas, mut units) = (Vec::new(), Vec::new());
    let tag = attributes.tag.as_deref();
    let close = if attributes.is_loose { "" } else { "object.close(at);" };
    let value: fn(&Field) -> String = bound;
    for variant in variants {
        let (ident, name, pattern) = (&variant.ident, &variant.names[0], pattern(variant));
        let names = variant.names.iter().map(|name| format!("{name:?}")).collect::<Vec<_>>().join(" | ");
        // From an object that is open: reads, closes and gives the value.
        let from_object = |fields: &[Field], parts: &mut Parts| {
            let code = Named::new(fields, false, near, parts);
            let read = format!(
                "{{
                    let value = (|object: &mut ::uxv::made::Object<'_>, at: &mut ::uxv::Check| -> ::core::option::Option<Self> {{
                        {} {SOME}(Self::{ident} {{ {} }})
                    }})(&mut object, at);
                    {close}
                    value
                }}",
                code.read, code.all
            );
            (read, code.shape.clone(), check_named(fields, value, near, parts))
        };
        let (content, written, checked, schema);
        match (&variant.shape, tag) {
            (Shape::Unit, Some(_)) => {
                content = format!("{{ {close} {SOME}(Self::{ident}) }}");
                written = String::new();
                checked = String::new();
                schema = String::new();
            }
            (Shape::Unit, None) => {
                content = format!("<() as ::uxv::Uxv>::read(json, at).map(|_| Self::{ident})");
                written = "out.push_str(\"null\")".to_string();
                checked = String::new();
                schema = "::uxv::of_type(\"null\")".to_string();
            }
            (Shape::Tuple(fields), Some(_)) => {
                let kind = parts.put(fields[0].kind.clone());
                content = format!(
                    "{{
                        let value = <{kind} as ::uxv::made::Fields>::read_fields(&mut object, at).map(Self::{ident});
                        {close}
                        value
                    }}"
                );
                written = format!("::uxv::made::Fields::write_fields({}, entries);", bound(&fields[0]));
                checked = check_tuple(fields, value, near, parts);
                schema = format!("<{kind} as ::uxv::made::Fields>::shape(shape, schemas);");
            }
            (Shape::Tuple(fields), None) => {
                let code = tuple(fields, near, parts);
                content = format!("{{ {} {SOME}(Self::{ident}({})) }}", code.read, code.all);
                written = write_tuple(fields, value, parts);
                checked = check_tuple(fields, value, near, parts);
                schema = code.schema;
            }
            (Shape::Named(fields), Some(_)) => {
                (content, schema, checked) = from_object(fields, parts);
                written = write_named(fields, value, parts);
            }
            (Shape::Named(fields), None) => {
                let (inner, shape, code) = from_object(fields, parts);
                content = format!("{{ let mut object = ::uxv::made::Object::open(json, at)?; {inner} }}");
                checked = code;
                let inner = write_named(fields, value, parts);
                written = format!("::uxv::made::Entries::write(out, |entries| {{ {inner} }})");
                schema = format!(
                    "{{
                        let mut own = ::uxv::made::Shape::default();
                        let shape = &mut own;
                        {shape}
                        own.end({})
                    }}",
                    attributes.is_loose
                );
            }
        }
        // Without a tag, the name of the variant is a step on the way.
        let is_bare = attributes.is_untagged || tag.is_some() || matches!(variant.shape, Shape::Unit);
        for (phase, all) in [far, Phase::Alone, serve, serve_alone].into_iter().zip(&mut walks) {
            let walked = match &variant.shape {
                Shape::Unit => String::new(),
                Shape::Tuple(fields) => check_tuple(fields, value, phase, parts),
                Shape::Named(fields) => check_named(fields, value, phase, parts),
            };
            all.push_str(&match is_bare {
                true => format!("{pattern} => {{ {walked} }}"),
                false => format!("{pattern} => at.key({name:?}, |at| {{ {walked} }}), "),
            });
        }
        if attributes.is_untagged {
            read.push_str(&format!(
                "|json: ::uxv::Json<'_>, at: &mut ::uxv::Check| -> ::core::option::Option<Self> {{ {content} }}, "
            ));
            write.push_str(&format!("{pattern} => {{ {written}; }}"));
            check.push_str(&format!("{pattern} => {{ {checked} }}"));
            schemas.push(schema);
        } else if let Some(tag) = tag {
            if variant.is_other {
                read.push_str(&format!("_ => {SOME}(Self::{ident}), "));
            } else {
                read.push_str(&format!("{names} => {content}, "));
            }
            write.push_str(&format!(
                "{pattern} => ::uxv::made::Entries::write(out, |entries| {{
                    entries.entry({tag:?}, |out| ::uxv::made::write_text({name:?}, out));
                    {written}
                }}), "
            ));
            check.push_str(&format!("{pattern} => {{ {checked} }}"));
            let (title, loose) = (
                if variant.is_other { NONE.to_string() } else { format!("{SOME}({name:?})") },
                attributes.is_loose || variant.is_other,
            );
            schemas.push(format!(
                "{{
                    let mut own = ::uxv::made::Shape::tagged({tag:?}, {title});
                    let shape = &mut own;
                    {schema}
                    own.end({loose})
                }}"
            ));
        } else if matches!(variant.shape, Shape::Unit) {
            if variant.is_other {
                read.push_str(&format!("_ => {SOME}(Self::{ident}), "));
                schemas.push("::uxv::of_type(\"string\")".to_string());
            } else {
                read.push_str(&format!(
                    "({names}, {NONE}) => {SOME}(Self::{ident}),
                    ({names}, {SOME}(_)) => {{ ::uxv::made::wrong_content(at, {name:?}, true); {NONE} }}, "
                ));
                units.push(format!("{name:?}"));
            }
            write.push_str(&format!("{pattern} => ::uxv::made::write_text({name:?}, out), "));
            check.push_str(&format!("{pattern} => {{}}"));
        } else {
            read.push_str(&format!(
                "({names}, {SOME}(json)) => at.key({name:?}, |at| {content}),
                ({names}, {NONE}) => {{ ::uxv::made::wrong_content(at, {name:?}, false); {NONE} }}, "
            ));
            write.push_str(&format!(
                "{pattern} => ::uxv::made::Entries::write(out, |entries| entries.entry({name:?}, |out| {{ {written} }})), "
            ));
            check.push_str(&format!("{pattern} => at.key({name:?}, |at| {{ {checked} }}), "));
            schemas.push(format!("::uxv::made::holds({name:?}, {schema})"));
        }
    }
    let has_other = variants.iter().any(|variant| variant.is_other);
    let names: Vec<String> = variants.iter().map(|variant| format!("{:?}", variant.names[0])).collect();
    let none = |tag: &str| match has_other {
        true => String::new(),
        false => format!("_ => {{ ::uxv::made::no_such_variant(at, {tag}, &[{}]); {NONE} }}", names.join(", ")),
    };
    let read = if attributes.is_untagged {
        format!("::uxv::made::first_that_fits(json, at, &[{read}])")
    } else if let Some(tag) = tag {
        let none = none(&format!("{SOME}({tag:?})"));
        format!("let (name, mut object) = ::uxv::made::tagged(json, {tag:?}, at)?; match &*name {{ {read} {none} }}")
    } else {
        let none = none(NONE);
        format!("let (name, content) = ::uxv::made::variant(json, at)?; match (&*name, content) {{ {read} {none} }}")
    };
    if !units.is_empty() {
        schemas.insert(0, format!("::uxv::made::one_of(&[{}])", units.join(", ")));
    }
    // An enum without variants has no value to look at.
    let on_self = if variants.is_empty() { "*self" } else { "self" };
    let [walk, alone, serve, serve_alone] = walks.map(|walk| format!("match {on_self} {{ {walk} }}"));
    let serve = [serve, serve_alone];
    Made {
        uxv: format!(
            "{READ} {{ {read} }}
            {WRITE} {{ match {on_self} {{ {write} }} }}
            {SCHEMA} {{
                schemas.named::<Self>(|schemas| {{
                    ::uxv::made::described(::uxv::made::any_of(::std::vec![{}]), {words})
                }})
            }}
            {CHECK} {{ match {on_self} {{ {check} }} }}",
            schemas.join(", ")
        ),
        fields: None,
        walk,
        alone,
        serve,
    }
}
