//! What stands in `uxpdf!`. The playground reads its code with this file too.

use std::rc::Rc;

use proc_macro2::TokenStream;
use quote::{quote, quote_spanned};
use syn::parse::{Parse, ParseStream};
use syn::spanned::Spanned;
use syn::{Block, Expr, Ident, LitStr, Pat, Token, braced, parenthesized, token};

pub struct Items(pub Vec<Item>);

// There are few of them at a time.
#[allow(clippy::large_enum_variant)]
pub enum Item {
    /// `padding: 24,`
    Prop(Ident, Expr),
    /// `"Total: {total}"`
    Text(LitStr),
    /// `Name { … }`, and for `EachPage` the names of the two numbers.
    Element { name: Ident, numbers: Vec<Pat>, items: Rc<Items> },
    /// `{ expression }`
    Block(Block),
    /// `if … { … } else { … }`, also with `let`
    If { condition: Expr, then: Items, otherwise: Option<Items> },
    /// `match … { … }`
    Match { value: Expr, arms: Vec<(Pat, Option<Expr>, Items)> },
    /// `for … in … { … }`
    For { pattern: Pat, list: Expr, body: Items },
}

fn braced_items(input: ParseStream) -> syn::Result<Items> {
    let content;
    braced!(content in input);
    content.parse()
}

fn parse_if(input: ParseStream) -> syn::Result<Item> {
    input.parse::<Token![if]>()?;
    let condition = input.call(Expr::parse_without_eager_brace)?;
    let then = braced_items(input)?;
    let otherwise = if input.parse::<Option<Token![else]>>()?.is_none() {
        None
    } else if input.peek(Token![if]) {
        Some(Items(vec![parse_if(input)?]))
    } else {
        Some(braced_items(input)?)
    };
    Ok(Item::If { condition, then, otherwise })
}

fn parse_match(input: ParseStream) -> syn::Result<Item> {
    input.parse::<Token![match]>()?;
    let value = input.call(Expr::parse_without_eager_brace)?;
    let content;
    braced!(content in input);
    let mut arms = Vec::new();
    while !content.is_empty() {
        let pattern = Pat::parse_multi_with_leading_vert(&content)?;
        let guard = if content.parse::<Option<Token![if]>>()?.is_some() { Some(content.parse()?) } else { None };
        content.parse::<Token![=>]>()?;
        let body = if content.peek(token::Brace) { braced_items(&content)? } else { Items(vec![content.parse()?]) };
        content.parse::<Option<Token![,]>>()?;
        arms.push((pattern, guard, body));
    }
    Ok(Item::Match { value, arms })
}

impl Parse for Items {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let mut items = Vec::new();
        while !input.is_empty() {
            let item = input.parse()?;
            let is_prop = matches!(item, Item::Prop(..));
            items.push(item);
            // Between elements a comma is optional.
            if input.parse::<Option<Token![,]>>()?.is_none() && is_prop && !input.is_empty() {
                return Err(input.error("expected `,` after the value of the property"));
            }
        }
        Ok(Items(items))
    }
}

impl Parse for Item {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        if input.peek(LitStr) {
            return Ok(Item::Text(input.parse()?));
        } else if input.peek(token::Brace) {
            return Ok(Item::Block(input.parse()?));
        } else if input.peek(Token![if]) {
            return parse_if(input);
        } else if input.peek(Token![match]) {
            return parse_match(input);
        } else if input.parse::<Option<Token![for]>>()?.is_some() {
            let pattern = Pat::parse_multi_with_leading_vert(input)?;
            input.parse::<Token![in]>()?;
            let list = input.call(Expr::parse_without_eager_brace)?;
            return Ok(Item::For { pattern, list, body: braced_items(input)? });
        } else if !input.peek(Ident) {
            return Err(input.error(
                "expected a property (`name: value,`), a text (`\"…\"`), an element (`Name { … }`), an `if`, a \
                 `match`, a `for` or a `{ expression }`",
            ));
        }
        let name: Ident = input.parse()?;
        if input.peek(Token![:]) && !input.peek(Token![::]) {
            input.parse::<Token![:]>()?;
            return Ok(Item::Prop(name, input.parse()?));
        }
        let is_small = name.to_string().starts_with(|first: char| first.is_lowercase());
        if is_small && (input.is_empty() || input.peek(Token![,])) {
            // `Item { day }` is `Item { day: day }`.
            return Ok(Item::Prop(name.clone(), syn::parse_quote!(#name)));
        }
        let mut numbers = Vec::new();
        if input.peek(token::Paren) {
            if name != "EachPage" {
                let message = format!("the properties of `{name}` stand in braces: `{name} {{ … }}`");
                return Err(syn::Error::new(name.span(), message));
            }
            let content;
            parenthesized!(content in input);
            numbers.extend(content.parse_terminated(Pat::parse_single, Token![,])?);
        }
        if !input.peek(token::Brace) {
            let message = if is_small {
                format!("`{name}` needs a value: `{name}: …,`")
            } else {
                format!("expected `{{` after `{name}`: write `{name} {{ … }}`")
            };
            return Err(syn::Error::new(name.span(), message));
        }
        Ok(Item::Element { name, numbers, items: Rc::new(braced_items(input)?) })
    }
}

/// The whole macro: one `PdfView`.
pub fn expand(items: &Items) -> TokenStream {
    if let [Item::Element { name, numbers, items }] = &items.0[..] {
        let element = element(name, numbers, items);
        return quote!(::uxpdf::IntoPdfView::into_view(#element));
    }
    let children = children(&items.0);
    group(&children)
}

fn group(children: &TokenStream) -> TokenStream {
    if children.is_empty() {
        return quote!(::uxpdf::IntoPdfView::into_view(()));
    }
    quote!({
        let mut __parent = ::uxpdf::Group::new();
        #children
        ::uxpdf::IntoPdfView::into_view(__parent)
    })
}

/// Statements that add these to `__parent`.
fn children(items: &[Item]) -> TokenStream {
    items.iter().map(child).collect()
}

fn child(item: &Item) -> TokenStream {
    match item {
        Item::Prop(name, _) => {
            let message = "a property stands directly in an element, like `View { padding: 8 }`, and not in an `if` or \
                           a `for`. The value can have the condition: `padding: if small { 8 } else { 16 }`";
            syn::Error::new(name.span(), message).into_compile_error()
        }
        Item::Text(text) => {
            let text = format(text);
            quote!(__parent = __parent.child(#text);)
        }
        Item::Element { name, numbers, items } => {
            let element = element(name, numbers, items);
            quote_spanned!(name.span()=> __parent = __parent.child(#element);)
        }
        Item::Block(block) => {
            let value = value(block);
            quote_spanned!(block.span()=> __parent = __parent.child(#value);)
        }
        Item::If { condition, then, otherwise } => {
            let then = children(&then.0);
            let otherwise = otherwise.as_ref().map(|items| children(&items.0)).map(|items| quote!(else { #items }));
            quote!(if #condition { #then } #otherwise)
        }
        Item::Match { value, arms } => {
            let arms = arms.iter().map(|(pattern, guard, body)| {
                let guard = guard.as_ref().map(|guard| quote!(if #guard));
                let body = children(&body.0);
                quote!(#pattern #guard => { #body })
            });
            quote!(match #value { #(#arms)* })
        }
        Item::For { pattern, list, body } => {
            let body = children(&body.0);
            quote!(for #pattern in #list { #body })
        }
    }
}

/// An expression in braces, without them if it is only one.
fn value(block: &Block) -> TokenStream {
    match &block.stmts[..] {
        [syn::Stmt::Expr(expression, None)] => quote!(#expression),
        _ => quote!(#block),
    }
}

/// `"{day.name}: {day.total:.2}"`: a text can show fields, which `format!` does
/// not take. They become its arguments.
fn format(text: &LitStr) -> TokenStream {
    let whole = text.value();
    if !whole.contains(['{', '}']) {
        return quote_spanned!(text.span()=> #text);
    }
    let (mut pattern, mut values) = (String::new(), Vec::new());
    let mut rest = whole.as_str();
    while let Some(at) = rest.find('{') {
        pattern += &rest[..=at];
        rest = &rest[at + 1..];
        if let Some(after) = rest.strip_prefix('{') {
            pattern.push('{');
            rest = after;
            continue;
        }
        let end = rest.find(['}', ':']).unwrap_or(rest.len());
        let name = rest[..end].trim();
        if name.contains('.') {
            match text.parse_with_str(name) {
                Ok(field) => {
                    pattern += &values.len().to_string();
                    values.push(field);
                }
                Err(error) => return error.into_compile_error(),
            }
        } else {
            pattern += name;
        }
        rest = &rest[end..];
    }
    pattern += rest;
    let pattern = LitStr::new(&pattern, text.span());
    if !pattern.value().replace("{{", "").contains('{') {
        let plain = pattern.value().replace("{{", "{").replace("}}", "}");
        return quote_spanned!(text.span()=> #plain);
    }
    quote_spanned!(text.span()=> {
        #[allow(clippy::useless_format)]
        let __text = ::std::format!(#pattern #(, #values)*);
        __text
    })
}

trait ParseWith {
    fn parse_with_str(&self, code: &str) -> syn::Result<Expr>;
}

impl ParseWith for LitStr {
    /// Only `a.b.c`, with the place of the text for messages of the compiler.
    fn parse_with_str(&self, code: &str) -> syn::Result<Expr> {
        let is_field =
            |part: &str| !part.is_empty() && part.chars().all(|letter| letter.is_alphanumeric() || letter == '_');
        if !code.split('.').all(is_field) {
            let message =
                format!("a text can show names and fields, not `{code}`: put it into a `let` before `uxpdf!`");
            return Err(syn::Error::new(self.span(), message));
        }
        LitStr::new(code, self.span()).parse()
    }
}

fn element(name: &Ident, numbers: &[Pat], items: &Items) -> TokenStream {
    let is_prop = |item: &&Item| matches!(item, Item::Prop(..));
    let (props, rest): (Vec<&Item>, Vec<&Item>) = items.0.iter().partition(is_prop);
    let props: Vec<(&Ident, &Expr)> = props
        .into_iter()
        .filter_map(|item| if let Item::Prop(name, value) = item { Some((name, value)) } else { None })
        .collect();
    let setters = props.iter().map(|(name, value)| quote_spanned!(name.span()=> .#name(#value)));
    let span = name.span();
    match name.to_string().as_str() {
        "View" | "Row" | "Columns" | "List" | "Table" | "TableHead" | "TableRow" | "Text" | "Heading" | "Span" => {
            let is_text = matches!(name.to_string().as_str(), "Text" | "Heading" | "Span");
            if let Some(other) =
                is_text.then(|| rest.iter().find_map(|item| not_a_text(item, name == "Span"))).flatten()
            {
                let message = "a text holds texts and `Span`s only: put elements beside it, into a `View` or a `Row`";
                return wrong(other, message);
            }
            let children: TokenStream = rest.into_iter().map(child).collect();
            if children.is_empty() {
                return quote_spanned!(span=> ::uxpdf::#name::new()#(#setters)*);
            }
            quote_spanned!(span=> {
                let mut __parent = ::uxpdf::#name::new()#(#setters)*;
                #children
                __parent
            })
        }
        "Image" | "Svg" | "QrCode" | "BarCode" | "BarChart" | "LineChart" | "Rule" | "PageBreak" | "Contents"
        | "TextField" | "CheckBox" => {
            if !rest.is_empty() {
                return wrong(name, &format!("nothing can stand in `{name}`: put it beside it"));
            }
            quote_spanned!(span=> ::uxpdf::#name::new()#(#setters)*)
        }
        "EachPage" => {
            let (page, total) = match numbers {
                [] => (quote!(_), quote!(_)),
                [page] => (quote!(#page), quote!(_)),
                [page, total] => (quote!(#page), quote!(#total)),
                _ => return wrong(name, "there are two numbers: `EachPage(page, total) { … }`"),
            };
            let mut shown = Names::default();
            rest.iter().for_each(|item| shown.collect(item));
            for number in numbers {
                shown.bind(number);
            }
            let copies = shown.outside();
            let children: TokenStream = rest.into_iter().map(child).collect();
            let content = group(&children);
            // The texts get copies, so that the rest of the document can show the
            // same values.
            quote_spanned!(span=> {
                #(#[allow(clippy::clone_on_copy)] let #copies = ::core::clone::Clone::clone(&#copies);)*
                ::uxpdf::EachPage::new(move |#page: usize, #total: usize| #content)#(#setters)*
            })
        }
        _ => {
            if props.is_empty() && rest.is_empty() {
                return quote_spanned!(span=> #name());
            }
            let fields = props.iter().map(|(name, value)| match value {
                Expr::Path(path) if path.path.is_ident(*name) => quote!(#value),
                _ => quote!(#name: #value),
            });
            let children: TokenStream = rest.iter().copied().map(child).collect();
            let children = (!rest.is_empty()).then(|| group(&children)).map(|children| quote!(children: #children));
            let fields = fields.chain(children);
            quote_spanned!(span=> #name(#name { #(#fields),* }))
        }
    }
}

/// The first element in a text that is none.
fn not_a_text(item: &Item, is_span: bool) -> Option<&Ident> {
    match item {
        Item::Element { name, .. } if name != "Span" || is_span => Some(name),
        Item::If { then, otherwise, .. } => {
            then.0.iter().chain(otherwise.iter().flat_map(|items| &items.0)).find_map(|item| not_a_text(item, is_span))
        }
        Item::Match { arms, .. } => {
            arms.iter().flat_map(|(_, _, body)| &body.0).find_map(|item| not_a_text(item, is_span))
        }
        Item::For { body, .. } => body.0.iter().find_map(|item| not_a_text(item, is_span)),
        _ => None,
    }
}

fn wrong(name: &Ident, message: &str) -> TokenStream {
    let error = syn::Error::new(name.span(), message).into_compile_error();
    quote!({ #error; ::uxpdf::Group::new() })
}

/// The names that texts show, and those that come from inside.
#[derive(Default)]
struct Names {
    shown: Vec<Ident>,
    bound: Vec<String>,
}

impl Names {
    fn bind(&mut self, pattern: &impl quote::ToTokens) {
        fn names(tokens: TokenStream, found: &mut Vec<String>) {
            for token in tokens {
                match token {
                    proc_macro2::TokenTree::Ident(name) => found.push(name.to_string()),
                    proc_macro2::TokenTree::Group(group) => names(group.stream(), found),
                    _ => {}
                }
            }
        }
        names(quote!(#pattern), &mut self.bound);
    }

    fn collect(&mut self, item: &Item) {
        match item {
            Item::Prop(..) | Item::Block(_) => {}
            Item::Text(text) => {
                for part in text.value().replace("{{", "").split('{').skip(1) {
                    let name = part.split(['}', ':', '.']).next().unwrap_or_default().trim();
                    // A constant needs no copy.
                    let is_name = name.starts_with(|first: char| first.is_lowercase() || first == '_');
                    if let (true, Ok(name)) = (is_name, syn::parse_str::<Ident>(name)) {
                        self.shown.push(Ident::new(&name.to_string(), text.span()));
                    }
                }
            }
            Item::Element { items, numbers, .. } => {
                numbers.iter().for_each(|number| self.bind(number));
                items.0.iter().for_each(|item| self.collect(item));
            }
            Item::If { condition, then, otherwise } => {
                self.bind_let(condition);
                then.0.iter().chain(otherwise.iter().flat_map(|items| &items.0)).for_each(|item| self.collect(item));
            }
            Item::Match { arms, .. } => {
                for (pattern, _, body) in arms {
                    self.bind(pattern);
                    body.0.iter().for_each(|item| self.collect(item));
                }
            }
            Item::For { pattern, body, .. } => {
                self.bind(pattern);
                body.0.iter().for_each(|item| self.collect(item));
            }
        }
    }

    fn bind_let(&mut self, condition: &Expr) {
        match condition {
            Expr::Let(binding) => self.bind(&binding.pat),
            Expr::Binary(both) => {
                self.bind_let(&both.left);
                self.bind_let(&both.right);
            }
            _ => {}
        }
    }

    fn outside(self) -> Vec<Ident> {
        let mut names: Vec<Ident> = Vec::new();
        for name in self.shown {
            if !self.bound.contains(&name.to_string()) && !names.contains(&name) {
                names.push(name);
            }
        }
        names
    }
}
