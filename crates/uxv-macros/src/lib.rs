#![doc = include_str!("../README.md")]

use proc_macro::{Delimiter, Group, Ident, Literal, Punct, Spacing, Span, TokenStream, TokenTree};

mod input;
mod make;

/// What is wrong, and where to show it.
struct Problem(Span, String);

type Result<T> = std::result::Result<T, Problem>;

/// Reads, writes and checks a struct or an enum. See [uxv](https://docs.rs/uxv).
#[proc_macro_derive(Uxv, attributes(uxv))]
pub fn derive(tokens: TokenStream) -> TokenStream {
    input::read(tokens).and_then(make::all).unwrap_or_else(|Problem(span, text)| {
        // `::core::compile_error! { "…" }`, where the mistake is.
        let punct = |char, spacing| TokenTree::Punct(Punct::new(char, spacing));
        let mut body = TokenTree::Literal(Literal::string(&text));
        body.set_span(span);
        let mut tokens = vec![
            punct(':', Spacing::Joint),
            punct(':', Spacing::Alone),
            TokenTree::Ident(Ident::new("core", span)),
            punct(':', Spacing::Joint),
            punct(':', Spacing::Alone),
            TokenTree::Ident(Ident::new("compile_error", span)),
            punct('!', Spacing::Alone),
            TokenTree::Group(Group::new(Delimiter::Brace, body.into())),
        ];
        tokens.iter_mut().for_each(|token| token.set_span(span));
        tokens.into_iter().collect()
    })
}
