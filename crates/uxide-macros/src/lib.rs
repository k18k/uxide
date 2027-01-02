//! Macros of the `uxide` framework. Use them through `uxide`, which
//! re-exports them; the generated code refers to `::uxide`.

mod config;
mod patches;
mod rpc;
mod texts;

use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote, quote_spanned};
use syn::parse::ParseStream;
use syn::parse::discouraged::Speculative;
use syn::spanned::Spanned;
use syn::{Block, Expr, FnArg, Ident, ItemFn, LitStr, Pat, Token, braced, parse_macro_input};

use config::Config;

mod module;
mod route;
mod targets;

type Items = Vec<Item>;

/// The elements the framework provides; any other name is a component.
const BUILT_IN: [&str; 30] = [
    "Form",
    "Field",
    "IconButton",
    "Split",
    "Slider",
    "Select",
    "Segments",
    "RadioGroup",
    "Checkbox",
    "ProgressBar",
    "Lottie",
    "Video",
    "VideoFrames",
    "WebView",
    "View",
    "Row",
    "ScrollView",
    "Layers",
    "Text",
    "Button",
    "TextInput",
    "Image",
    "Switch",
    "Spinner",
    "Icon",
    "Canvas",
    "List",
    "Tabs",
    "Tab",
    "Stack",
];

/// One `Name { ... }` in a `ux!`.
struct Element {
    name: Ident,
    items: Vec<Item>,
    /// What stands behind `else`: for a target that the component is not for.
    otherwise: Option<Items>,
}

enum Item {
    /// `padding: 24,`
    Prop(Ident, Expr),
    /// `"Hello"` or `"Count: {count}"`
    Text(LitStr),
    /// `t!("key")`
    Translated(syn::Macro),
    /// A nested `Name { ... }`
    Element(Element),
    /// `{ expression }` that evaluates to a view
    Block(Block),
    /// `if condition { ... } else { ... }`
    If { keyword: Token![if], condition: Expr, then: Items, otherwise: Items },
    /// `if let pattern = value { ... } else { ... }`
    IfLet { keyword: Token![if], pattern: Pat, value: Expr, then: Items, otherwise: Items },
    /// `match value { pattern => { ... } ... }`
    Match { keyword: Token![match], value: Expr, arms: Vec<Arm> },
    /// `for pattern in list { ... }`
    For { keyword: Token![for], pattern: Pat, list: Expr, body: Items },
    /// The name of a property or an element, with nothing after it so far.
    Unfinished(Ident),
    /// Code in braces that does not parse yet.
    Raw(TokenStream2),
}

thread_local! {
    /// What is wrong in the `ux!` that is being read. Reading goes on after a
    /// mistake, so that an editor can complete code that is half written.
    static MISTAKES: std::cell::RefCell<Vec<syn::Error>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn complain(error: syn::Error) {
    MISTAKES.with_borrow_mut(|mistakes| mistakes.push(error));
}

/// Whether rust-analyzer expands the macro, for completion and hover. It sets
/// this for the process that runs macros.
fn in_editor() -> bool {
    std::env::var_os("RUST_ANALYZER_INTERNALS_DO_NOT_USE").is_some()
}

/// The tokens up to where `ends` says, without looking into brackets.
fn tokens_until(input: ParseStream, ends: impl Fn(ParseStream) -> bool) -> TokenStream2 {
    let mut tokens = TokenStream2::new();
    while !input.is_empty() && !ends(input) {
        match input.parse::<proc_macro2::TokenTree>() {
            Ok(token) => tokens.extend([token]),
            Err(_) => break,
        }
    }
    tokens
}

/// Parses a value, or takes what is there until `ends` if it is not one yet.
fn value(
    input: ParseStream,
    parse: impl Fn(ParseStream) -> syn::Result<Expr>,
    ends: impl Fn(ParseStream) -> bool,
) -> Expr {
    let ahead = input.fork();
    match parse(&ahead) {
        Ok(value) => {
            input.advance_to(&ahead);
            value
        }
        Err(error) => {
            complain(error);
            Expr::Verbatim(tokens_until(input, ends))
        }
    }
}

/// The value before the `{` of an `if`, a `for` or a `match`.
fn head(input: ParseStream) -> Expr {
    value(input, Expr::parse_without_eager_brace, |input| input.peek(syn::token::Brace))
}

/// One `pattern if guard => { ... }` of a `match`.
struct Arm {
    pattern: Pat,
    guard: Option<Expr>,
    body: Items,
}

/// Parses `{ items }`.
fn braced_items(input: ParseStream) -> syn::Result<Items> {
    if !input.peek(syn::token::Brace) {
        complain(input.error("expected `{`"));
        return Ok(Vec::new());
    }
    let content;
    braced!(content in input);
    parse_items(&content)
}

/// Parses the `if ...` after the keyword check, including `else if` chains.
fn parse_if(input: ParseStream) -> syn::Result<Item> {
    let keyword: Token![if] = input.parse()?;
    let binding = if input.parse::<Option<Token![let]>>()?.is_some() {
        let pattern = Pat::parse_multi_with_leading_vert(input)?;
        input.parse::<Token![=]>()?;
        Some(pattern)
    } else {
        None
    };
    let condition = head(input);
    let then = braced_items(input)?;
    let otherwise = if input.parse::<Option<Token![else]>>()?.is_some() {
        if input.peek(Token![if]) { vec![parse_if(input)?] } else { braced_items(input)? }
    } else {
        Vec::new()
    };
    Ok(match binding {
        Some(pattern) => Item::IfLet { keyword, pattern, value: condition, then, otherwise },
        None => Item::If { keyword, condition, then, otherwise },
    })
}

/// Parses a `match`, whose arms hold elements instead of expressions.
fn parse_match(input: ParseStream) -> syn::Result<Item> {
    let keyword: Token![match] = input.parse()?;
    let matched = head(input);
    let mut arms = Vec::new();
    if !input.peek(syn::token::Brace) {
        complain(input.error("expected `{` and the cases"));
        return Ok(Item::Match { keyword, value: matched, arms });
    }
    let content;
    braced!(content in input);
    while !content.is_empty() {
        let pattern = Pat::parse_multi_with_leading_vert(&content)?;
        let is_arrow = |input: ParseStream| input.peek(Token![=>]);
        let guard = content.parse::<Option<Token![if]>>()?.map(|_| value(&content, |input| input.parse(), is_arrow));
        if let Err(error) = content.parse::<Token![=>]>() {
            complain(error);
            tokens_until(&content, |_| false);
            arms.push(Arm { pattern, guard, body: Vec::new() });
            break;
        }
        // `1 => { ... }`, or `1 => Text { ... }` for a single element.
        let body = if content.peek(syn::token::Brace) {
            braced_items(&content)?
        } else if content.peek(LitStr) {
            vec![Item::Text(content.parse()?)]
        } else if content.peek(Ident) {
            vec![parse_element(&content)?]
        } else {
            complain(content.error("expected the element to show for this case, or `{ ... }` with several"));
            tokens_until(&content, |input| input.peek(Token![,]));
            Vec::new()
        };
        let _ = content.parse::<Option<Token![,]>>()?;
        arms.push(Arm { pattern, guard, body });
    }
    Ok(Item::Match { keyword, value: matched, arms })
}

/// Parses everything between an element's braces.
fn parse_items(content: ParseStream) -> syn::Result<Items> {
    let mut items = Vec::new();
    while !content.is_empty() {
        let is_left = content.cursor();
        if let Err(error) = parse_item(content, &mut items) {
            complain(error);
            // Always goes on, so that this comes to an end.
            if content.cursor() == is_left {
                content.parse::<proc_macro2::TokenTree>()?;
            }
        }
        // Commas between items are optional, except after a property.
        let _ = content.parse::<Option<Token![,]>>()?;
    }
    Ok(items)
}

fn parse_item(content: ParseStream, items: &mut Items) -> syn::Result<()> {
    if content.peek(LitStr) {
        items.push(Item::Text(content.parse()?));
    } else if content.peek(Ident) && content.peek2(Token![!]) {
        let call: syn::Macro = content.parse()?;
        if !call.path.is_ident("t") {
            let message = "of the macros only `t!` can stand here; put braces around another one: `{ name!(…) }`";
            return Err(syn::Error::new(call.path.span(), message));
        }
        items.push(Item::Translated(call));
    } else if content.peek(syn::token::Brace) {
        let ahead = content.fork();
        match ahead.parse() {
            Ok(block) => {
                content.advance_to(&ahead);
                items.push(Item::Block(block));
            }
            Err(error) => {
                complain(error);
                items.push(Item::Raw(content.parse::<proc_macro2::TokenTree>()?.into()));
            }
        }
    } else if content.peek(Token![if]) {
        items.push(parse_if(content)?);
    } else if content.peek(Token![match]) {
        items.push(parse_match(content)?);
    } else if content.peek(Token![for]) {
        let keyword: Token![for] = content.parse()?;
        let pattern = Pat::parse_single(content)?;
        content.parse::<Token![in]>()?;
        let list = head(content);
        let body = braced_items(content)?;
        items.push(Item::For { keyword, pattern, list, body });
    } else if content.peek(Ident) && content.peek2(Token![:]) && !content.peek2(Token![::]) {
        let prop: Ident = content.parse()?;
        content.parse::<Token![:]>()?;
        let value = value(content, |input| input.parse(), |input| input.peek(Token![,]));
        if !content.is_empty() && !content.peek(Token![,]) {
            complain(syn::Error::new(value.span(), format!("expected `,` after the value of `{prop}`")));
        }
        items.push(Item::Prop(prop, value));
    } else if is_short_prop(content) {
        // `Order { id }` is `Order { id: id }`.
        let prop: Ident = content.parse()?;
        items.push(Item::Prop(prop.clone(), syn::parse_quote!(#prop)));
    } else if content.peek(Ident) {
        items.push(parse_element(content)?);
    } else {
        return Err(content.error(
            "expected a property (`name: value,`), a text (`\"...\"`), a child element \
                 (`Name { ... }`), an `if`, a `match`, a `for` or a `{ expression }`",
        ));
    }
    Ok(())
}

/// Whether a property follows that has the name of its value: a small letter
/// first, and then a comma or the end.
fn is_short_prop(content: ParseStream) -> bool {
    let ahead = content.fork();
    ahead.parse::<Ident>().is_ok_and(|name| name.to_string().starts_with(|first: char| first.is_lowercase()))
        && (ahead.is_empty() || ahead.peek(Token![,]))
}

fn parse_element(input: ParseStream) -> syn::Result<Item> {
    let name: Ident =
        input.parse().map_err(|error| syn::Error::new(error.span(), "expected an element, like `View { ... }`"))?;
    let first = name.to_string();
    let is_small = first.starts_with(|first: char| first.is_lowercase());
    if !input.peek(syn::token::Brace) {
        let message = if is_small {
            format!("`{name}` needs a value: `{name}: ...,`")
        } else {
            format!("expected `{{` after `{name}`: write `{name} {{ ... }}`")
        };
        complain(syn::Error::new(name.span(), message));
        return Ok(Item::Unfinished(name));
    }
    if is_small {
        let capital = first[..1].to_uppercase() + &first[1..];
        complain(syn::Error::new(
            name.span(),
            format!("`{first}` is not an element: their names start with a capital letter, like `{capital}`"),
        ));
    }
    let items = braced_items(input)?;
    let has_other = input.parse::<Option<Token![else]>>()?.is_some();
    let otherwise = if has_other { Some(braced_items(input)?) } else { None };
    Ok(Item::Element(Element { name, items, otherwise }))
}

/// Whether a text contains `{...}` to interpolate (ignoring `{{` and `}}`).
fn interpolates(text: &str) -> bool {
    text.replace("{{", "").replace("}}", "").contains('{')
}

/// The plain names a text interpolates: `a` and `b` in `"{a} of {b:>3}"`.
fn interpolated_names(text: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let text = text.replace("{{", "");
    for part in text.split('{').skip(1) {
        let name: &str = part.split(['}', ':']).next().unwrap_or("").trim();
        let is_name = name.chars().next().is_some_and(|first| first.is_alphabetic() || first == '_')
            && name.chars().all(|c| c.is_alphanumeric() || c == '_');
        if is_name && !names.iter().any(|known| known == name) {
            names.push(name.to_string());
        }
    }
    names
}

/// `MAX` is a constant, which needs no copy. It could not have one either: in
/// `let MAX = …` it would be a value to compare with and not a new name.
fn is_constant(name: &str) -> bool {
    name.contains(|c: char| c.is_uppercase()) && !name.contains(|c: char| c.is_lowercase())
}

fn text_call(text: &LitStr) -> TokenStream2 {
    if interpolates(&text.value()) {
        // The text gets its own copy of each value it shows, so it can be
        // written anywhere, including inside `if`, `match` and `for`. For a
        // signal the copy is just the handle; formatting it reads the signal,
        // which subscribes this text to it.
        let names = interpolated_names(&text.value()).into_iter().filter(|name| !is_constant(name));
        let names = names.map(|name| Ident::new(&name, text.span()));
        quote_spanned!(text.span()=> .text_with({
            #(
                #[allow(clippy::clone_on_copy)]
                let #names = ::core::clone::Clone::clone(&#names);
            )*
            #[allow(clippy::useless_format)]
            let text = move || ::std::format!(#text);
            text
        }))
    } else {
        // Braces are escaped the same way in every text, so `{{` shows as `{`.
        let plain = text.value().replace("{{", "{").replace("}}", "}");
        quote_spanned!(text.span()=> .text(#plain))
    }
}

/// `t!(…)` as the text of an element: it follows the signals it reads.
fn translated_call(call: &syn::Macro) -> TokenStream2 {
    let variables: Vec<_> = match texts::parse(call.tokens.clone()) {
        Ok(call) => call.variables().into_iter().filter(|name| !is_constant(&name.to_string())).collect(),
        Err(error) => {
            let error = error.to_compile_error();
            return quote!(.text({ #error; "" }));
        }
    };
    let tokens = &call.tokens;
    quote_spanned!(call.span()=> .text_with({
        #(
            #[allow(clippy::clone_on_copy)]
            let #variables = ::core::clone::Clone::clone(&#variables);
        )*
        move || ::uxide::t!(#tokens)
    }))
}

/// `{ expression }` as tokens. A single expression loses its braces, so the
/// generated code does not trip the "unnecessary braces" warning.
fn block_value(block: &Block) -> TokenStream2 {
    match block.stmts.as_slice() {
        [syn::Stmt::Expr(expression, None)] => quote_spanned!(block.span()=> #expression),
        _ => quote_spanned!(block.span()=> #block),
    }
}

/// The children of an `if` branch or a `for` body, as a `Vec<Node>` expression.
fn nodes(items: &Items) -> TokenStream2 {
    let nodes = items.iter().map(node);
    quote!(::std::vec![#(#nodes),*])
}

/// One child as a `Node` expression.
fn node(item: &Item) -> TokenStream2 {
    match item {
        Item::Prop(prop, _) => quote_spanned!(prop.span()=>
            ::core::compile_error!("a property belongs directly inside an element, like `View { padding: 8 }`, and not beside elements or inside `if` or `for`")
        ),
        Item::Text(text) => {
            let call = text_call(text);
            quote!(::uxide::IntoView::into_view(::uxide::Text::new() #call))
        }
        Item::Translated(call) => {
            let call = translated_call(call);
            quote!(::uxide::IntoView::into_view(::uxide::Text::new() #call))
        }
        Item::Element(child) => {
            let child = expand(child);
            quote!(::uxide::IntoView::into_view(#child))
        }
        Item::Block(block) => {
            let value = block_value(block);
            quote_spanned!(block.span()=> ::uxide::IntoView::into_view(#value))
        }
        Item::Unfinished(name) => quote_spanned!(name.span()=> ::uxide::IntoView::into_view(#name)),
        Item::Raw(tokens) => quote!(::uxide::IntoView::into_view(#tokens)),
        Item::If { keyword, condition, then, otherwise } => {
            let (then, otherwise) = (nodes(then), nodes(otherwise));
            // Signals are `Copy`, so each `move` closure gets its own handle.
            quote_spanned!(keyword.span=>
                ::uxide::Node::when(
                    move || ::uxide::view::Condition::holds(#condition),
                    move || #then,
                    move || #otherwise,
                )
            )
        }
        Item::IfLet { keyword, pattern, value, then, otherwise } => {
            let (then, otherwise) = (nodes(then), nodes(otherwise));
            quote_spanned!(keyword.span=>
                {
                    // It may be nothing but a call of a closure of the app.
                    #[allow(clippy::redundant_closure)]
                    let __value = move || #value;
                    ::uxide::Node::switch(__value, move |__value| {
                        #[allow(unreachable_patterns)]
                        match __value {
                            #pattern => #then,
                            _ => #otherwise,
                        }
                    })
                }
            )
        }
        Item::Match { keyword, value, arms } => {
            let arms = arms.iter().map(|arm| {
                let Arm { pattern, guard, body } = arm;
                let guard = guard.as_ref().map(|guard| quote!(if #guard));
                let body = nodes(body);
                quote!(#pattern #guard => #body,)
            });
            quote_spanned!(keyword.span=>
                {
                    #[allow(clippy::redundant_closure)]
                    let __value = move || #value;
                    ::uxide::Node::switch(__value, move |__value| match __value { #(#arms)* })
                }
            )
        }
        Item::For { keyword, pattern, list, body } => {
            let is_key = |item: &&Item| matches!(item, Item::Prop(name, _) if name == "key");
            let key = body.iter().find(is_key).map(|item| match item {
                Item::Prop(_, key) => key,
                _ => unreachable!("only a property is a key"),
            });
            let rest = body.iter().filter(|item| !is_key(item)).map(node);
            if let Some(key) = key {
                return quote_spanned!(keyword.span=>
                    ::uxide::Node::each_keyed(
                        move || {
                            #[allow(clippy::clone_on_copy)]
                            let list = ::core::clone::Clone::clone(&(#list));
                            list
                        },
                        move |item| {
                            #[allow(unused_variables, clippy::clone_on_copy)]
                            let #pattern = ::core::clone::Clone::clone(item);
                            #key
                        },
                        move |item| {
                            // It may be there for the key alone.
                            #[allow(unused_variables)]
                            let #pattern = item;
                            ::std::vec![#(#rest),*]
                        },
                    )
                );
            }
            let body = nodes(body);
            // The list is cloned for each run, so a plain `Vec` works as well
            // as a signal's `.get()`.
            quote_spanned!(keyword.span=>
                ::uxide::Node::each(
                    move || {
                        #[allow(clippy::clone_on_copy)]
                        let list = ::core::clone::Clone::clone(&(#list));
                        list
                    },
                    move |#pattern| #body,
                )
            )
        }
    }
}

impl Element {
    fn has(&self, wanted: &str) -> bool {
        self.items.iter().any(|item| matches!(item, Item::Prop(name, _) if name == wanted))
    }
}

/// Whether something in `items` may give a button its name. What the macro
/// cannot look into, such as a component, counts as a name.
fn may_name(items: &Items) -> bool {
    items.iter().any(|item| match item {
        Item::Prop(name, _) => name == "text",
        Item::Text(_) | Item::Translated(_) | Item::Block(_) | Item::Unfinished(_) | Item::Raw(_) => true,
        Item::Element(child) => match child.name.to_string().as_str() {
            "View" | "Row" | "Layers" | "ScrollView" | "Split" => child.has("label") || may_name(&child.items),
            "Icon" | "Spinner" | "Canvas" => child.has("label"),
            "Image" => child.has("label") || child.has("alt"),
            _ => true,
        },
        Item::If { then, otherwise, .. } | Item::IfLet { then, otherwise, .. } => may_name(then) || may_name(otherwise),
        Item::Match { arms, .. } => arms.iter().any(|arm| may_name(&arm.body)),
        Item::For { body, .. } => may_name(body),
    })
}

/// The function in `uxide::advice` whose warning fits an element that a
/// screen reader has no name for.
fn missing_name(element: &Element) -> Option<Ident> {
    if element.has("label") {
        return None;
    }
    let advice = match element.name.to_string().as_str() {
        "View" | "Row" | "Layers" | "ScrollView"
            if (element.has("on_click") || element.has("menu")) && !may_name(&element.items) =>
        {
            "button_without_a_name"
        }
        "IconButton" => "button_without_a_name",
        "TextInput" if !element.has("placeholder") => "text_field_without_a_name",
        "Slider" | "Select" | "Segments" | "RadioGroup" | "ProgressBar" => "control_without_a_name",
        _ => return None,
    };
    Some(Ident::new(advice, element.name.span()))
}

thread_local! {
    /// Whether the `ux!` that is being written is in a component for some targets, see `targets::inside_of`.
    static WITHIN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Of every element whose `else` is being written: the code that tells whether it fits here.
    static INSTEAD_OF: std::cell::RefCell<Vec<TokenStream2>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// An element, or what stands behind its `else` on a target that it is not for. Only one of the
/// two is a part of the app, and which one the compiler knows.
fn expand(element: &Element) -> TokenStream2 {
    let name = &element.name;
    // Without it the compiler would only say that it does not know a type.
    if name == "Form" && element.has("form") && !element.has("on_submit") {
        let message = "a `Form` needs `on_submit`: a closure that gets the data, `|data| …`, or a procedure";
        return syn::Error::new(name.span(), message).to_compile_error();
    }
    let built = expand_alone(element);
    let is_here = || {
        if BUILT_IN.contains(&name.to_string().as_str()) {
            quote_spanned!(name.span()=> <::uxide::#name as ::uxide::targets::Fits>::HERE)
        } else if element.items.is_empty() {
            quote_spanned!(name.span()=> ::uxide::targets::fits(#name))
        } else {
            quote_spanned!(name.span()=> ::uxide::targets::fits_with(#name))
        }
    };
    let Some(otherwise) = &element.otherwise else {
        let around = INSTEAD_OF.with_borrow(Clone::clone);
        if around.is_empty() {
            return match (BUILT_IN.contains(&name.to_string().as_str()), WITHIN.get()) {
                (true, _) => built,
                (_, false) => quote_spanned!(name.span()=> ::uxide::targets::everywhere(#built)),
                (_, true) => quote_spanned!(name.span()=> ::uxide::targets::within(__Here, #built)),
            };
        }
        // It has to fit only where it is shown. The type of a branch is checked everywhere, so
        // this asks for the target by itself.
        let (own, message) = (is_here(), format!("`{name}` is not for this target either: give it an `else` too"));
        return quote_spanned!(name.span()=> {
            const _: () = ::core::assert!(#(#around)||* || #own, #message);
            ::uxide::targets::Fits::shown(#built)
        });
    };
    let is_here = is_here();
    INSTEAD_OF.with_borrow_mut(|all| all.push(is_here.clone()));
    let otherwise = nodes(otherwise);
    INSTEAD_OF.with_borrow_mut(Vec::pop);
    quote_spanned!(name.span()=>
        if #is_here {
            ::uxide::targets::Fits::shown(#built)
        } else {
            ::uxide::Node::Fragment(#otherwise)
        }
    )
}

fn expand_alone(element: &Element) -> TokenStream2 {
    let name = &element.name;

    if BUILT_IN.contains(&name.to_string().as_str()) {
        let mut calls = TokenStream2::new();
        for item in &element.items {
            calls.extend(match item {
                Item::Prop(prop, value) => {
                    // `name: move || ...` keeps the property in sync with the
                    // signals the closure reads. Handlers (`on_...`) and
                    // closures that take arguments are passed as they are.
                    if let Expr::Closure(closure) = value
                        && closure.asyncness.is_some()
                    {
                        let handler = match closure.inputs.len() {
                            // Not for those that say something new each time, such as `on_blur`.
                            0 if ["on_click", "on_submit", "on_long_press"].iter().any(|name| prop == name) => {
                                format_ident!("handler_once")
                            }
                            0 => format_ident!("handler"),
                            _ => format_ident!("handler_with"),
                        };
                        calls.extend(quote_spanned!(prop.span()=> .#prop(::uxide::tasks::#handler(#value))));
                        continue;
                    }
                    let reactive = matches!(value, Expr::Closure(closure) if closure.inputs.is_empty())
                        && !prop.to_string().starts_with("on_");
                    if reactive {
                        let method = format_ident!("{}_with", prop);
                        quote_spanned!(prop.span()=> .#method(#value))
                    } else {
                        quote_spanned!(prop.span()=> .#prop(#value))
                    }
                }
                Item::Unfinished(prop) if prop.to_string().starts_with(char::is_lowercase) => {
                    quote_spanned!(prop.span()=> .#prop())
                }
                Item::Text(text) => text_call(text),
                Item::Translated(call) => translated_call(call),
                Item::Element(child) => {
                    let child = expand(child);
                    quote!(.child(#child))
                }
                Item::Block(block) => {
                    let value = block_value(block);
                    quote_spanned!(block.span()=> .child(#value))
                }
                dynamic => {
                    let dynamic = node(dynamic);
                    quote!(.child(#dynamic))
                }
            });
        }
        let built = quote_spanned!(name.span()=> ::uxide::#name::new() #calls);
        return match missing_name(element) {
            // Stable Rust lets a macro warn only through something deprecated.
            Some(advice) => quote_spanned!(name.span()=> { ::uxide::advice::#advice(); #built }),
            None => built,
        };
    }

    // A component: its properties become the fields of the struct `<Name>`, and
    // anything nested inside it becomes the `children` field.
    let mut fields = Vec::new();
    let mut children = Vec::new();
    for item in &element.items {
        match item {
            // An editor completes the names of fields only where no value follows.
            Item::Prop(prop, value) if in_editor() && matches!(value, Expr::Path(path) if path.path.is_ident(prop)) => {
                fields.push(quote!(#prop));
            }
            Item::Unfinished(prop) if prop.to_string().starts_with(char::is_lowercase) => fields.push(quote!(#prop)),
            Item::Prop(prop, value) => {
                fields.push(quote_spanned!(prop.span()=> #prop: ::core::convert::Into::into(#value)))
            }
            child => children.push(node(child)),
        }
    }
    if !children.is_empty() {
        fields.push(quote_spanned!(name.span()=> children: ::std::vec![#(#children),*]));
    }
    if fields.is_empty() {
        quote_spanned!(name.span()=> ::uxide::view::NoProps::build(#name))
    } else {
        // The struct has the name of the component, so one import brings both.
        quote_spanned!(name.span()=> #name(#name { #(#fields),* }))
    }
}

/// Describes a piece of UI as nested elements.
///
/// ```ignore
/// ux! {
///     View {
///         padding: 24,
///         gap: 16,
///
///         Text { font_size: 24, "Hello Rust!" }
///         Text { "Counter: {count}" }
///         Button {
///             on_click: move || count.update(|n| *n += 1),
///             "Increment"
///         }
///     }
/// }
/// ```
///
/// Inside an element: `name: value,` sets a property (`name,` when the
/// value has the same name), a string is its text,
/// `Name { ... }` is a child, and `{ expression }` inserts any view. A text
/// that mentions signals, like `"Counter: {count}"`, stays up to date by
/// itself.
///
/// Children can come and go:
///
/// ```ignore
/// if count.get() >= 5 { Text { "That is a lot!" } } else { Text { "Keep going" } }
/// for name in names.get() { Text { "Hello, {name}" } }
/// match posts.get() {
///     Load::Loading => { Spinner {} }
///     Load::Failed(error) => { Text { "{error}" } }
///     Load::Ready(posts) => { for post in posts { Text { text: post.title.clone() } } }
/// }
/// ```
///
/// Several elements can stand side by side at the top. They take their place
/// next to each other in the element around the component. An `if` or a `match`
/// can stand there too, to show one of two whole screens.
///
/// An `if` swaps its children only when the condition flips, a `match` or
/// `if let` when the value becomes different, and a `for` creates its rows
/// again when the list changes. With a `key`, as in
/// `for todo in todos.get() { key: todo.id, Row { ... } }`, it keeps the rows
/// of items that did not change. Nothing outside them is touched.
///
/// A property given as a closure without arguments, or as a signal, is reactive:
/// `disabled: move || name.get().is_empty()` keeps that one property in sync.
/// Handlers (`on_click: move || ...`) are just called.
///
/// The built-in elements are `View`, `Row`, `ScrollView`, `Layers`, `Text`, `Button`,
/// `TextInput`, `Image`, `Switch`, `Spinner`, `Icon`, `List`, `Tabs`, `Tab`
/// and `Stack`. Any other name is one of your `#[component]` functions; elements
/// nested inside it arrive as its `children`.
#[proc_macro]
pub fn ux(input: TokenStream) -> TokenStream {
    MISTAKES.take();
    let is_within = matches!(input.clone().into_iter().next(), Some(proc_macro::TokenTree::Ident(word)) if word.to_string() == targets::WITHIN);
    WITHIN.set(is_within);
    // `__within __Here;`
    let input: TokenStream = input.into_iter().skip(if is_within { 3 } else { 0 }).collect();
    let items = parse_macro_input!(input with parse_items);
    let mistakes = MISTAKES.take();
    if let Some(first) = mistakes.first()
        && !in_editor()
    {
        // The others may only follow from it.
        return first.to_compile_error().into();
    }
    let view = match items.as_slice() {
        // Keeps its type, so that more can be done with it.
        [Item::Element(element)] => expand(element),
        [Item::Unfinished(name)] => quote!(#name),
        [only] => node(only),
        several => {
            let several = several.iter().map(node);
            quote!(::uxide::Node::Fragment(::std::vec![#(#several),*]))
        }
    };
    if mistakes.is_empty() {
        return view.into();
    }
    // An editor asks about the first tokens with the place of the cursor. Those
    // must be the code and not the messages about it.
    let mistakes = mistakes.iter().map(syn::Error::to_compile_error);
    quote!({ let view = #view; #(#mistakes;)* view }).into()
}

/// Gives the variants of an enum an address each, for `uxide::routes`:
///
/// ```ignore
/// #[derive(Route)]
/// enum Page {
///     #[route("/")]
///     Home,
///     #[route("/orders/{id}")]
///     Order { id: u32 },
///     #[route("/search?text={text}&page={page}")]
///     Search { text: String, page: Option<u32> },
/// }
/// ```
///
/// Every `{name}` is a field of the variant: a number, a `bool`, a `char`, a
/// `String` or a type of yours that implements `RouteValue`. After the `?` a
/// field can be an `Option`, for a value that may be left out.
#[proc_macro_derive(Route, attributes(route))]
pub fn route(input: TokenStream) -> TokenStream {
    route::derive(parse_macro_input!(input as syn::DeriveInput)).unwrap_or_else(syn::Error::into_compile_error).into()
}

/// Describes a native module: functions written in Swift, Kotlin or JavaScript
/// and called from Rust.
///
/// ```ignore
/// #[native_module(ios, android)]
/// trait Biometrics {
///     fn unlock(reason: String) -> bool;
/// }
///
/// Biometrics::unlock("Sign in").or(|| false).then(move |ok| signed_in.set(ok));
/// ```
///
/// The list says which platforms have the code. Calling the module on another
/// one does not compile without a fallback: `.or(|| value)` or
/// `.otherwise(|| action())`. A function can return any type with `#[derive(Uxv)]`, a
/// `Result<T, String>` when it may fail, or `Events<T>` for many values over
/// time.
#[proc_macro_attribute]
pub fn native_module(platforms: TokenStream, item: TokenStream) -> TokenStream {
    let platforms = parse_macro_input!(platforms as module::Platforms);
    module::expand(platforms, parse_macro_input!(item as syn::ItemTrait))
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// `#[rpc::query]`: a procedure that reads. The first argument is the context, the others are the input:
///
/// ```ignore
/// #[rpc::query]
/// pub async fn list(app: App, open_only: bool) -> rpc::Result<Vec<Todo>> {
///     Ok(app.db.todos(open_only).await?)
/// }
/// ```
///
/// The app calls it as `list(open_only)`. Its body is only in the server. See `uxide::rpc`.
#[proc_macro_attribute]
pub fn rpc_query(limits: TokenStream, item: TokenStream) -> TokenStream {
    let limits = parse_macro_input!(limits as rpc::Limits);
    rpc::procedure(rpc::Kind::Query, limits, parse_macro_input!(item as ItemFn))
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// `#[rpc::mutation]`: a procedure that changes something. Uxide never sends it twice.
/// `#[rpc::mutation(max_body = 10 << 20)]` gives it limits of its own. See `uxide::rpc`.
#[proc_macro_attribute]
pub fn rpc_mutation(limits: TokenStream, item: TokenStream) -> TokenStream {
    let limits = parse_macro_input!(limits as rpc::Limits);
    rpc::procedure(rpc::Kind::Mutation, limits, parse_macro_input!(item as ItemFn))
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// `#[rpc::subscription]`: a procedure that sends one message after the other, and returns
/// `rpc::Result<rpc::Feed<T>>`. See `uxide::rpc`.
#[proc_macro_attribute]
pub fn rpc_subscription(limits: TokenStream, item: TokenStream) -> TokenStream {
    let limits = parse_macro_input!(limits as rpc::Limits);
    rpc::procedure(rpc::Kind::Subscription, limits, parse_macro_input!(item as ItemFn))
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// `#[rpc::middleware]`: makes one type of context out of another. A procedure that takes this type
/// passes through here by itself. See `uxide::rpc`.
#[proc_macro_attribute]
pub fn rpc_middleware(attribute: TokenStream, item: TokenStream) -> TokenStream {
    let function = parse_macro_input!(item as ItemFn);
    rpc::takes_nothing(&attribute.into(), "middleware")
        .and_then(|()| rpc::middleware(&function))
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// `#[rpc::root]`: the context that every request begins with. The server gives it to `api::router(…)`.
#[proc_macro_attribute]
pub fn rpc_root(attribute: TokenStream, item: TokenStream) -> TokenStream {
    let item = parse_macro_input!(item as syn::Item);
    rpc::takes_nothing(&attribute.into(), "root")
        .and_then(|()| rpc::root(&item))
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// `#[rpc::server]`: what follows is for the server alone, an import, a function or a module.
#[proc_macro_attribute]
pub fn rpc_server(attribute: TokenStream, item: TokenStream) -> TokenStream {
    rpc::server(&attribute.into(), &item.into()).unwrap_or_else(syn::Error::into_compile_error).into()
}

/// `rpc::router! { todos: { list, add } }`: which procedures there are. The way to one is its address, and
/// its module.
#[proc_macro]
pub fn rpc_router(input: TokenStream) -> TokenStream {
    rpc::router(&parse_macro_input!(input as rpc::Router)).unwrap_or_else(syn::Error::into_compile_error).into()
}

/// `#[derive(rpc::Error)]`: an error of a procedure that reaches the app with its type. If the type has a
/// `Display`, an app that does not know a variant yet shows its text.
#[proc_macro_derive(RpcError)]
pub fn rpc_error(input: TokenStream) -> TokenStream {
    rpc::error(&parse_macro_input!(input as syn::DeriveInput)).unwrap_or_else(syn::Error::into_compile_error).into()
}

/// How an expression creates a signal: `signal(...)` or `memo(...)`.
fn creates_signal(value: &Expr) -> Option<String> {
    let Expr::Call(call) = value else { return None };
    let Expr::Path(path) = &*call.func else { return None };
    let name = path.path.segments.last()?.ident.to_string();
    (name == "signal" || name == "memo").then_some(name)
}

/// Adds the names of the component's signals for the inspector, after each
/// `let name = signal(...)`.
fn name_signals(function: &mut ItemFn) {
    let component = function.sig.ident.to_string();
    let mut statements = Vec::new();
    for statement in std::mem::take(&mut function.block.stmts) {
        let mut names = Vec::new();
        if let syn::Stmt::Local(local) = &statement
            && let Some(start) = &local.init
        {
            let pattern = match &local.pat {
                Pat::Type(typed) => &*typed.pat,
                pattern => pattern,
            };
            match (pattern, &*start.expr) {
                (Pat::Ident(name), value) => names.extend(creates_signal(value).map(|how| (name.ident.clone(), how))),
                (Pat::Tuple(patterns), Expr::Tuple(values)) if patterns.elems.len() == values.elems.len() => {
                    for (pattern, value) in patterns.elems.iter().zip(&values.elems) {
                        if let Pat::Ident(name) = pattern
                            && let Some(how) = creates_signal(value)
                        {
                            names.push((name.ident.clone(), how));
                        }
                    }
                }
                _ => {}
            }
        }
        statements.push(statement);
        for (name, how) in names {
            let text = name.to_string();
            // A memo is computed anew after a hot reload.
            let keep = if how == "memo" {
                quote!(::core::option::Option::None)
            } else {
                quote!((&::uxide::inspect::probe(#name)).keep())
            };
            statements.push(syn::parse_quote! {
                if ::core::cfg!(debug_assertions) {
                    #[allow(unused_imports)]
                    use ::uxide::inspect::{Keepable as _, NotKeepable as _, NotWritable as _, Writable as _};
                    ::uxide::inspect::name(
                        #name, #text, #component, (&::uxide::inspect::probe(#name)).show(), #keep
                    );
                }
            });
        }
    }
    function.block.stmts = statements;
}

/// Marks a function as a component, so it can be used as an element in
/// `ux!`. The function's parameters become the element's properties:
///
/// ```ignore
/// #[component]
/// fn Greeting(name: String) -> impl IntoView {
///     ux! { Text { "Hello, {name}!" } }
/// }
///
/// ux! { Greeting { name: "Rust" } }
/// ```
///
/// # Targets
///
/// `#[component(ios, android)]` is a component for these targets only, and
/// `#[component(not(web))]` one for all but that. Using it on another one is an error of
/// the compiler, unless `else` says what is there instead: `ux! { Scanner {} else { Text { "…" } } }`,
/// or `else {}` for nothing. See the [guide](https://docs.uxide.dev/guide/targets.html).
///
/// # Patches
///
/// With the feature `patchable`, `#[component(patchable)]` makes a component that a patch can
/// replace in an app that is in the stores already, and `#[component(native)]` one that
/// always stays as it was built, also where a patchable one uses it. See the
/// [guide](https://docs.uxide.dev/guide/patches.html).
#[proc_macro_attribute]
pub fn component(attribute: TokenStream, item: TokenStream) -> TokenStream {
    let targets = match targets::Targets::of(&attribute.clone().into()) {
        Ok(targets) => targets,
        Err(error) => return error.into_compile_error().into(),
    };
    if let Some(targets) = targets {
        return targets.component(item.into()).unwrap_or_else(syn::Error::into_compile_error).into();
    }
    let mut function = parse_macro_input!(item as ItemFn);
    // What `patches` has made of a component with one of its words.
    let is_compiled = attribute.to_string() == "compiled";
    if !attribute.is_empty() && !is_compiled {
        return patches::component(attribute.into(), function).unwrap_or_else(|error| error.to_compile_error()).into();
    }
    name_signals(&mut function);
    // What the component provides as context stays inside it.
    let mut component = function.sig.ident.to_string();
    if is_compiled {
        component = component.trim_end_matches("Compiled").to_string();
    }
    let enter = syn::parse_quote!(let __uxide_context = ::uxide::context::enter(#component););
    function.block.stmts.insert(0, enter);
    if function.sig.inputs.is_empty() {
        return quote!(#[allow(non_snake_case)] #function).into();
    }

    let mut names = Vec::new();
    let mut types = Vec::new();
    let mut docs = Vec::new();
    for input in &function.sig.inputs {
        if let FnArg::Typed(argument) = input {
            let (about, others): (Vec<_>, Vec<_>) =
                argument.attrs.iter().cloned().partition(|attribute| attribute.path().is_ident("doc"));
            if let Some(other) = others.first() {
                let message = "a component property cannot have an attribute, and none can be left out: for a value that \
                               may be missing take an `Option`, and write `name: None`";
                return syn::Error::new(other.span(), message).to_compile_error().into();
            }
            docs.push(quote!(#(#about)*));
        }
        match input {
            FnArg::Typed(argument) => match &*argument.pat {
                Pat::Ident(pattern) => {
                    names.push(pattern.ident.clone());
                    types.push((*argument.ty).clone());
                }
                other => {
                    return syn::Error::new(
                        other.span(),
                        "a component property must be a plain name, like `title: String`",
                    )
                    .to_compile_error()
                    .into();
                }
            },
            FnArg::Receiver(receiver) => {
                return syn::Error::new(receiver.span(), "a component cannot take `self`").to_compile_error().into();
            }
        }
    }

    let visibility = &function.vis;
    let props = function.sig.ident.clone();
    // `fn Order(order: Order)`: the struct would hide the type it needs.
    let is_own_name = |ty: &syn::Type| matches!(ty, syn::Type::Path(path) if path.path.is_ident(&props));
    if let Some(ty) = types.iter().find(|ty| is_own_name(ty)) {
        let message = format!(
            "the component `{props}` has the name of a type it takes: call it `{props}View`, for example, \
             since `ux!` finds the properties of a component under its name"
        );
        return syn::Error::new(ty.span(), message).to_compile_error().into();
    }
    let old_name = format_ident!("{}Props", props);
    let doc = format!("Properties of the [`{}`] component.", function.sig.ident);
    function.sig.inputs = syn::parse_quote!(#props { #(#names),* }: #props);

    quote! {
        #[doc = #doc]
        #[allow(non_camel_case_types)]
        #visibility struct #props {
            #(#docs pub #names: #types),*
        }

        #[doc(hidden)]
        #[allow(dead_code, non_camel_case_types)]
        #visibility type #old_name = #props;

        #[allow(non_snake_case)]
        #function
    }
    .into()
}

/// The size of the window at the first start and the smallest one, for each target whose program asks
/// for it: `gtk(1000, 720, 360, 300), windows(…)`. The Mac has them in its `Info.plist`. The one for
/// Windows also gets the `scheme` of links, which other targets have in a file beside the program.
fn windows_of(of: impl Fn(&str, &str) -> Option<String>) -> TokenStream2 {
    let sizes = ["gtk", "windows"].map(|target| {
        let side = |key: &str, usual: i32| of(target, key).and_then(|size| size.parse().ok()).unwrap_or(usual);
        let (width, height) = (side("width", 1000), side("height", 720));
        let (min_width, min_height) = (side("min_width", 360), side("min_height", 300));
        quote!(#width, #height, #min_width, #min_height)
    });
    let (gtk, windows) = (&sizes[0], &sizes[1]);
    let scheme = of("app", "scheme").unwrap_or_default();
    quote!(gtk(#gtk), windows(#windows, #scheme))
}

/// What the app should know of its `uxide.toml`: the `languages`, a call that
/// hands over the rest, and code that builds the app again when that file
/// changes.
fn app_config() -> (Vec<String>, TokenStream2, TokenStream2, TokenStream2) {
    let Some(path) = std::env::var_os("CARGO_MANIFEST_DIR").map(|dir| std::path::Path::new(&dir).join("uxide.toml"))
    else {
        return (Vec::new(), TokenStream2::new(), TokenStream2::new(), windows_of(|_, _| None));
    };
    let Ok(source) = std::fs::read_to_string(&path) else {
        return (Vec::new(), TokenStream2::new(), TokenStream2::new(), windows_of(|_, _| None));
    };
    let path = path.to_string_lossy();
    let config = Config::read(&source, config::variant());
    let of = |section: &str, key: &str| config.get(section, key).map(|value| value.text().to_string());
    let value = |key: &str, usual: &str| of("app", key).unwrap_or_else(|| usual.to_string());
    let (name, id, version) = (value("name", ""), value("id", ""), value("version", "1.0.0"));
    let build = value("build", "1").parse::<u32>().unwrap_or(1);
    let id_of = |platform: &str| of(platform, "id").unwrap_or_else(|| id.clone());
    let (ios_id, android_id) = (id_of("ios"), id_of("android"));
    // As in the command: the app for the Mac is the one for the iPhone, until it says something else.
    let mac_id = of("mac", "id").unwrap_or_else(|| ios_id.clone());
    let variant = config::variant().unwrap_or_default();
    let tracked = config::tracked();
    (
        languages_in(&source),
        quote! {
            let id = if cfg!(target_abi = "macabi") {
                #mac_id
            } else if cfg!(target_os = "ios") {
                #ios_id
            } else if cfg!(target_os = "android") {
                #android_id
            } else {
                #id
            };
            ::uxide::set_app(#name, id, #version, #build, #variant);
        },
        quote!(
            const _: &[u8] = ::core::include_bytes!(#path);
            #tracked
        ),
        windows_of(of),
    )
}

/// The strings of the list `languages` in the section `[app]`. The command
/// checks the file properly, so this only has to find them.
fn languages_in(source: &str) -> Vec<String> {
    let app = source.split_once("[app]").map_or("", |(_, app)| app);
    let mut lines = app.lines().take_while(|line| !line.trim_start().starts_with('['));
    let Some(first) = lines.find(|line| line.trim_start().split(['=', ' ']).next() == Some("languages")) else {
        return Vec::new();
    };
    let list = &app[first.as_ptr() as usize - app.as_ptr() as usize..];
    let list = list.split(']').next().unwrap_or_default();
    // Every second part is between quotes.
    list.split(['"', '\'']).skip(1).step_by(2).map(str::to_string).collect()
}

/// A value from `uxide.toml`, built into the app: the address of its server, a
/// public key.
///
/// ```toml
/// [values]
/// server = "https://example.com"
/// retries = 3
///
/// [variant.staging]
/// id = "com.example.app.staging"
/// values = { server = "https://staging.example.com" }
/// ```
///
/// ```ignore
/// let server: &str = app_value!("server");
/// let retries: u32 = app_value!("retries");
/// ```
///
/// `uxide run ios --variant staging` builds the app with the other server. A
/// text is a `&'static str`; numbers and `true` are what they look like. The app
/// does not compile without the value.
///
/// Everyone who has the app can read them, so no secrets.
#[proc_macro]
pub fn app_value(input: TokenStream) -> TokenStream {
    let name = parse_macro_input!(input as LitStr);
    let folder = std::env::var_os("CARGO_MANIFEST_DIR").unwrap_or_default();
    let source = std::fs::read_to_string(std::path::Path::new(&folder).join("uxide.toml")).unwrap_or_default();
    let (_, _, tracked, _) = app_config();
    match config::expand(&name, &Config::read(&source, config::variant())) {
        Ok(value) => quote!({ #tracked #value }).into(),
        Err(error) => error.into_compile_error().into(),
    }
}

/// A text in the language of the user, from the files `texts/en.toml`,
/// `texts/pl.toml` and so on, one for each of the `languages` in `uxide.toml`:
///
/// ```toml
/// # texts/en.toml
/// hello = "Hello, {name}!"
///
/// [cart]
/// items.one = "{count} item"
/// items.other = "{count} items"
/// ```
///
/// ```ignore
/// ux! {
///     Text { t!("hello", name: name) }
///     Button { on_click: open_cart, t!("cart.items", count: items.get()) }
/// }
/// let title = t!("hello", name: "Ada"); // a `String`
/// ```
///
/// The app does not compile if a language lacks the text, one of its plural
/// forms or a value.
#[proc_macro]
pub fn t(input: TokenStream) -> TokenStream {
    let call = parse_macro_input!(input as texts::Call);
    let folder = std::env::var_os("CARGO_MANIFEST_DIR").unwrap_or_default();
    let (languages, _, tracked, _) = app_config();
    match texts::expand(&call, std::path::Path::new(&folder), &languages) {
        Ok(text) => quote!({ #tracked #text }).into(),
        Err(error) => error.into_compile_error().into(),
    }
}

/// Marks the function that starts the app. It should call
/// `uxide::launch` with the root component:
///
/// ```ignore
/// #[uxide::main(ios, android, web)]
/// fn main() {
///     uxide::launch(App);
/// }
/// ```
///
/// The list has the platforms that the app is for, among `ios`, `android`, `web`, `gtk`, `mac` and `windows`. Where
/// something does not work on all of them, the compiler asks what happens there, whichever one it compiles for.
///
/// On iOS this exports the `uxide_main` symbol that the Xcode project
/// calls; on Android, the `JNI_OnLoad` that connects the app to its
/// activity; on the web it becomes the function that runs when the page loads; for
/// `gtk` and `windows`, the one that the program of the generated project calls.
#[proc_macro_attribute]
pub fn main(attribute: TokenStream, item: TokenStream) -> TokenStream {
    let function = parse_macro_input!(item as ItemFn);
    let platforms = targets::Targets::of_app(attribute.into()).unwrap_or_else(syn::Error::into_compile_error);
    let name = &function.sig.ident;
    let is_component =
        |attribute: &syn::Attribute| attribute.path().segments.last().is_some_and(|last| last.ident == "component");
    if !matches!(function.sig.output, syn::ReturnType::Default)
        || !function.sig.inputs.is_empty()
        || function.attrs.iter().any(is_component)
    {
        let message = format!(
            "`#[uxide::main]` goes on the function that starts the app, not on a component: \
             `#[uxide::main] fn main() {{ uxide::launch({name}); }}`"
        );
        return syn::Error::new(name.span(), message).into_compile_error().into();
    }
    let (languages, about, tracked, window) = app_config();
    let testing = testing();
    let tested = tested();
    let (carry, describe) = patches::in_main();
    let whole = patches::whole();
    let start_tests = testing.is_some().then(|| {
        quote! {
            unsafe extern "Rust" {
                fn __uxide_tests() -> &'static [::uxide::testing::Test];
            }
            // SAFETY: made by `#[uxide::tests]` with this signature.
            ::uxide::testing::start(unsafe { __uxide_tests() });
        }
    });
    // `uxide run --hot` compiles the app once as a library that the next versions of it take from what is the same.
    // Naming it is enough.
    let base = std::env::var_os("UXIDE_BASE").map(|_| {
        quote!(
            extern crate uxide_base as _;
        )
    });
    quote! {
        #base
        #platforms

        #[allow(dead_code)]
        #function

        /// What every platform starts.
        #[allow(dead_code)]
        fn __uxide_main() {
            #tracked
            #tested
            ::uxide::set_languages(&[#(#languages),*]);
            #about
            #carry
            #name();
            #start_tests
        }

        #describe

        #whole

        #[cfg(target_os = "ios")]
        #[unsafe(no_mangle)]
        pub extern "C" fn uxide_main() -> *mut ::core::ffi::c_void {
            ::uxide::ios::begin();
            __uxide_main();
            ::uxide::ios::mount_launched()
        }

        // Whether this is an app for one of them only `uxide` knows, not the crate of the app.
        ::uxide::__native_main!(__uxide_main, #window);

        #[cfg(target_os = "android")]
        #[unsafe(no_mangle)]
        pub extern "system" fn JNI_OnLoad(
            vm: *mut ::core::ffi::c_void,
            _reserved: *mut ::core::ffi::c_void,
        ) -> i32 {
            ::uxide::android::on_load(vm, __uxide_main)
        }

        #[cfg(all(target_arch = "wasm32", not(target_os = "wasi")))]
        #[::uxide::web::wasm_bindgen::prelude::wasm_bindgen(
            start,
            wasm_bindgen = ::uxide::web::wasm_bindgen
        )]
        pub fn __uxide_start() {
            if ::uxide::web::is_worker() {
                return;
            }
            ::uxide::web::begin();
            __uxide_main();
            ::uxide::web::mount_launched();
        }
    }
    .into()
}

/// Marks the function that gets the app ready to be started without a screen: by a message of a server, or
/// by what the user says to a call that rings. `main` calls it too:
///
/// ```ignore
/// #[uxide::wake]
/// fn wake() {
///     Notifications::on_wake(arrived);
/// }
///
/// #[uxide::main(ios, android, web)]
/// fn main() {
///     wake();
///     uxide::launch(App);
/// }
/// ```
///
/// On iOS it is all that runs in a small program of its own inside of the app, which contains only what is
/// called from here. So do not name a component in it.
#[proc_macro_attribute]
pub fn wake(_attribute: TokenStream, item: TokenStream) -> TokenStream {
    let function = parse_macro_input!(item as ItemFn);
    let name = &function.sig.ident;
    let (languages, about, ..) = app_config();
    if !matches!(function.sig.output, syn::ReturnType::Default) || !function.sig.inputs.is_empty() {
        let message = "`#[uxide::wake]` goes on a function without arguments: `fn wake() { … }`";
        return syn::Error::new(name.span(), message).into_compile_error().into();
    }
    quote! {
        #function

        #[cfg(target_os = "ios")]
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn uxide_wake(
            message: *const ::core::ffi::c_char,
            context: *mut ::core::ffi::c_void,
            done: extern "C" fn(*mut ::core::ffi::c_void, *const ::core::ffi::c_char),
        ) {
            fn ready() {
                ::uxide::set_languages(&[#(#languages),*]);
                #about
                #name();
            }
            // SAFETY: Swift passes a text that is valid during the call, and a context for `done`.
            unsafe { ::uxide::ios::wake(ready, message, context, done) }
        }
    }
    .into()
}

/// Set by `uxide test` while it builds the app with its tests.
fn testing() -> Option<String> {
    std::env::var("UXIDE_TESTS").ok()
}

/// Makes cargo build again when [`testing`] changes.
fn tested() -> TokenStream2 {
    quote!(
        const _: ::core::option::Option<&str> = ::core::option_env!("UXIDE_TESTS");
    )
}

/// Marks the module with the tests of an app. Each `async fn` in it that takes
/// a `Driver` is a test:
///
/// ```ignore
/// #[uxide::tests]
/// mod tests {
///     use uxide::testing::Driver;
///
///     async fn a_row_opens_its_details(app: Driver) {
///         app.tap("Ada Lovelace").await;
///         app.see("Born in 1815").await;
///     }
/// }
/// ```
///
/// `cargo test` runs them without a screen, `uxide test ios android web` on
/// real views. They start the app like `#[uxide::main]` does, which must be in
/// `lib.rs`. An app has one such module; it needs no `#[cfg(test)]`, and other
/// tests with `#[test]` may stay in it.
#[proc_macro_attribute]
pub fn tests(attribute: TokenStream, item: TokenStream) -> TokenStream {
    let mut module = parse_macro_input!(item as syn::ItemMod);
    let main = if attribute.is_empty() { quote!(crate::__uxide_main) } else { TokenStream2::from(attribute) };
    let Some((_, items)) = &mut module.content else {
        let message = "`#[uxide::tests]` needs the tests in the same file: `mod tests { … }`";
        return syn::Error::new(module.ident.span(), message).into_compile_error().into();
    };
    let is_testing = testing();
    let mut entries = Vec::new();
    for item in items.iter_mut() {
        let syn::Item::Fn(function) = item else { continue };
        if !is_test(function) {
            continue;
        }
        let name = &function.sig.ident;
        let entry = quote! {
            ::uxide::testing::Test {
                name: ::core::stringify!(#name),
                run: |app| ::std::boxed::Box::pin(#name(app)),
            }
        };
        if is_testing.is_none() {
            let documentation = function.attrs.iter().filter(|attribute| attribute.path().is_ident("doc"));
            *item = syn::parse_quote! {
                #(#documentation)*
                #[test]
                fn #name() {
                    #function
                    ::uxide::testing::run_headless(#main, #entry);
                }
            };
        } else {
            entries.push(entry);
        }
    }
    if is_testing.is_none() {
        return quote!(#[cfg(test)] #module).into();
    }
    items.push(syn::parse_quote! {
        #[unsafe(no_mangle)]
        extern "Rust" fn __uxide_tests() -> &'static [::uxide::testing::Test] {
            const TESTS: &[::uxide::testing::Test] = &[#(#entries),*];
            TESTS
        }
    });
    // Without `cargo test` the plain tests in it are dropped.
    quote!(#[allow(dead_code, unused_imports)] #module).into()
}

/// Whether this is `async fn name(app: Driver)`.
fn is_test(function: &ItemFn) -> bool {
    let mut inputs = function.sig.inputs.iter();
    let (Some(syn::FnArg::Typed(input)), None) = (inputs.next(), inputs.next()) else {
        return false;
    };
    let is_driver = |path: &syn::TypePath| path.path.segments.last().is_some_and(|last| last.ident == "Driver");
    function.sig.asyncness.is_some() && matches!(&*input.ty, syn::Type::Path(path) if is_driver(path))
}

#[cfg(test)]
mod tests {
    use super::languages_in;

    /// What is left of code with mistakes, and the first of them.
    fn read(source: &str) -> (String, Option<String>) {
        use syn::parse::Parser;
        super::MISTAKES.take();
        let items = super::parse_items.parse_str(source).unwrap();
        let code = super::nodes(&items).to_string().replace(' ', "");
        (code, super::MISTAKES.take().first().map(ToString::to_string))
    }

    #[test]
    fn half_written_code_keeps_what_an_editor_needs() {
        let (code, mistake) = read(r#"View { gap: 8, pad Text { "a" } }"#);
        assert!(code.contains(".gap(8).pad().child(") && code.contains(r#".text("a")"#), "{code}");
        assert_eq!(mistake.as_deref(), Some("`pad` needs a value: `pad: ...,`"));
        let (code, mistake) = read(r#"Button { on_click: move || { let x = ; go() }, "Go" } Vie"#);
        assert!(code.contains(".on_click(move||{letx=;go()})") && code.contains("into_view(Vie)"), "{code}");
        assert!(mistake.is_some());
    }

    #[test]
    fn languages_are_found_in_the_section_of_the_app() {
        assert_eq!(
            languages_in("[app]\nname = \"A\"\nlanguages = [\n  \"pl\", # Polish\n  'en-GB',\n]\n[web]\n"),
            ["pl", "en-GB"]
        );
        assert_eq!(languages_in("[app]\nname = \"A\"\n[other]\nlanguages = [\"pl\"]\n"), Vec::<String>::new());
        assert_eq!(languages_in("[app]\n# languages = [\"pl\"]\n"), Vec::<String>::new());
    }
}
