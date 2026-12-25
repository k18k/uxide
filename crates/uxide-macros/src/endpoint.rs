//! `#[endpoint(GET, "/todos/{id}")]`: one description for the app and its server.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::parse::{Parse, ParseStream};
use syn::{Attribute, FnArg, Ident, LitStr, Pat, ReturnType, Signature, Token, Type, Visibility};

pub struct Place {
    method: Ident,
    path: LitStr,
}

impl Parse for Place {
    fn parse(input: ParseStream) -> syn::Result<Place> {
        let method = input.parse().map_err(|error| {
            syn::Error::new(error.span(), "expected a method and an address: `#[endpoint(GET, \"/todos\")]`")
        })?;
        input.parse::<Token![,]>()?;
        Ok(Place { method, path: input.parse()? })
    }
}

/// `pub fn todo(id: u32) -> Todo;`
pub struct Description {
    attributes: Vec<Attribute>,
    visibility: Visibility,
    signature: Signature,
}

impl Parse for Description {
    fn parse(input: ParseStream) -> syn::Result<Description> {
        let attributes = input.call(Attribute::parse_outer)?;
        let (visibility, signature) = (input.parse()?, input.parse()?);
        if input.peek(syn::token::Brace) {
            return Err(
                input.error("an endpoint has no body: end it with `;`. The server says what it does with `serve`")
            );
        }
        input.parse::<Token![;]>()?;
        Ok(Description { attributes, visibility, signature })
    }
}

pub fn expand(place: Place, described: Description) -> syn::Result<TokenStream> {
    let Place { method, path } = place;
    let Description { attributes, visibility, signature } = described;
    let methods = ["GET", "POST", "PUT", "PATCH", "DELETE"];
    if !methods.contains(&method.to_string().as_str()) {
        return Err(syn::Error::new(method.span(), format!("expected one of {}", methods.join(", "))));
    }
    if signature.asyncness.is_some() || !signature.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(&signature, "an endpoint is a plain `fn` without generics"));
    }
    let address = path.value();
    if !address.starts_with('/') {
        return Err(syn::Error::new(path.span(), "the address starts with `/`"));
    }

    let mut names: Vec<Ident> = Vec::new();
    let mut types: Vec<Type> = Vec::new();
    for input in &signature.inputs {
        match input {
            FnArg::Typed(input) => match &*input.pat {
                Pat::Ident(name) => {
                    names.push(name.ident.clone());
                    types.push((*input.ty).clone());
                }
                other => return Err(syn::Error::new_spanned(other, "expected a plain name, like `id: u32`")),
            },
            FnArg::Receiver(own) => return Err(syn::Error::new_spanned(own, "an endpoint has no `self`")),
        }
    }
    for part in address.split('/').filter(|part| part.contains(['{', '}'])) {
        let name = part.strip_prefix('{').and_then(|part| part.strip_suffix('}'));
        if !name.is_some_and(|name| names.iter().any(|own| own == name)) {
            let message =
                format!("`{part}` is not one of the arguments; write a whole part of the address as `{{name}}`");
            return Err(syn::Error::new(path.span(), message));
        }
    }

    let answer = match &signature.output {
        ReturnType::Default => quote!(()),
        ReturnType::Type(_, answer) => quote!(#answer),
    };
    let name = &signature.ident;
    let method = method.to_string();
    let texts: Vec<String> = names.iter().map(ToString::to_string).collect();
    let values: Vec<Ident> = names.iter().map(|name| format_ident!("__{name}")).collect();
    let about = format!("The server's side of `{method} {address}`.");
    Ok(quote! {
        #(#attributes)*
        #[allow(clippy::too_many_arguments)]
        #visibility fn #name(#(#names: #types),*) -> ::uxide::endpoint::Call<#answer> {
            ::uxide::endpoint::Call::new(#method, #path, ::std::vec![#((#texts, ::uxide::endpoint::value(&#names))),*])
        }

        #[doc = #about]
        #[allow(non_camel_case_types, dead_code)]
        #visibility struct #name {}

        #[allow(dead_code, clippy::type_complexity)]
        impl #name {
            pub const METHOD: &'static str = #method;
            pub const PATH: &'static str = #path;

            /// Answers with what `handler` returns, for a `Service`.
            pub fn serve<__Handler, __Work>(handler: __Handler) -> ::uxide::endpoint::Handler
            where
                __Handler: ::core::ops::Fn(#(#types),*) -> __Work + ::core::marker::Send + ::core::marker::Sync + 'static,
                __Work: ::core::future::Future<Output = ::core::result::Result<#answer, ::uxide::endpoint::Refusal>>
                    + ::core::marker::Send
                    + 'static,
            {
                Self::serve_with(move |_, #(#values),*| handler(#(#values),*))
            }

            /// Like `serve`, and the handler gets the whole request first, for
            /// its headers.
            pub fn serve_with<__Handler, __Work>(handler: __Handler) -> ::uxide::endpoint::Handler
            where
                __Handler: ::core::ops::Fn(::uxide::Request, #(#types),*) -> __Work
                    + ::core::marker::Send
                    + ::core::marker::Sync
                    + 'static,
                __Work: ::core::future::Future<Output = ::core::result::Result<#answer, ::uxide::endpoint::Refusal>>
                    + ::core::marker::Send
                    + 'static,
            {
                ::uxide::endpoint::Handler::new(#method, #path, move |__given| {
                    #(let #values: #types = __given.read(#texts)?;)*
                    ::core::result::Result::Ok(handler(__given.request, #(#values),*))
                })
            }
        }
    })
}
