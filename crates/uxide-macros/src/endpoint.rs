//! `#[endpoint(GET, "/todos/{id}")]`: one description for the app and its server.

use proc_macro2::TokenStream;
use quote::{format_ident, quote, quote_spanned};
use syn::parse::{Parse, ParseStream};
use syn::spanned::Spanned;
use syn::{
    Attribute, FnArg, GenericArgument, Ident, LitStr, Pat, PathArguments, ReturnType, Signature, Token, Type,
    Visibility,
};

pub struct Place {
    method: Ident,
    path: LitStr,
}

impl Parse for Place {
    fn parse(input: ParseStream) -> syn::Result<Place> {
        let method = input.parse().map_err(|error| {
            syn::Error::new(error.span(), "expected a method and an address: `#[endpoint(GET, \"/todos\")]`")
        })?;
        input.parse::<Token![,]>().map_err(|error| {
            syn::Error::new(
                error.span(),
                format!("expected an address after the method: `#[endpoint({method}, \"/todos\")]`"),
            )
        })?;
        let path = input.parse().map_err(|error: syn::Error| {
            syn::Error::new(error.span(), "the address is a text in quotes, like `\"/todos/{id}\"`")
        })?;
        Ok(Place { method, path })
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
                input.error("an endpoint has no body: end it with `;`. The server says what it does with `serve_in`")
            );
        }
        input
            .parse::<Token![;]>()
            .map_err(|error| syn::Error::new(error.span(), "end the description of an endpoint with `;`"))?;
        Ok(Description { attributes, visibility, signature })
    }
}

const METHODS: [&str; 6] = ["GET", "POST", "PUT", "PATCH", "DELETE", "STREAM"];

/// `Post` and `PostError` of `Result<Post, PostError>`.
fn parts_of_result(answer: &Type) -> Option<(&Type, &Type)> {
    let Type::Path(path) = answer else { return None };
    let last = path.path.segments.last().filter(|last| last.ident == "Result")?;
    let PathArguments::AngleBracketed(arguments) = &last.arguments else { return None };
    let mut types = arguments.args.iter().filter_map(|argument| match argument {
        GenericArgument::Type(own) => Some(own),
        _ => None,
    });
    match (types.next(), types.next(), types.next()) {
        (Some(answer), Some(error), None) => Some((answer, error)),
        _ => None,
    }
}

/// Values travel between two programs, so nothing in them can be borrowed.
fn owned(own: &Type) -> syn::Result<()> {
    let instead = match own {
        Type::Reference(reference) => match &*reference.elem {
            Type::Path(path) if path.path.is_ident("str") => "`String`".to_string(),
            Type::Slice(_) => "a `Vec`".to_string(),
            _ => "the type without `&`".to_string(),
        },
        Type::ImplTrait(_) => "the type itself".to_string(),
        _ => return Ok(()),
    };
    Err(syn::Error::new_spanned(own, format!("this travels between the app and the server: write {instead}")))
}

pub fn expand(place: Place, described: Description) -> syn::Result<TokenStream> {
    let Place { method, path } = place;
    let Description { attributes, visibility, signature } = described;
    let given = method.to_string();
    if !METHODS.contains(&given.as_str()) {
        let known = METHODS.iter().find(|own| given.eq_ignore_ascii_case(own));
        let message = match known {
            Some(own) => format!("write the method in capitals: `{own}`"),
            None => format!("expected one of {}", METHODS.join(", ")),
        };
        return Err(syn::Error::new(method.span(), message));
    }
    if signature.asyncness.is_some() || !signature.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(&signature, "an endpoint is a plain `fn` without generics"));
    }
    let address = path.value();
    if !address.starts_with('/') {
        return Err(syn::Error::new(path.span(), "the address starts with `/`"));
    }
    if address.contains(['?', '#']) {
        let message = "the address has no `?`: an argument that is not in it goes there by itself, or into the body";
        return Err(syn::Error::new(path.span(), message));
    }

    let mut names: Vec<Ident> = Vec::new();
    let mut types: Vec<Type> = Vec::new();
    for input in &signature.inputs {
        match input {
            FnArg::Typed(input) => match &*input.pat {
                Pat::Ident(name) => {
                    owned(&input.ty)?;
                    names.push(name.ident.clone());
                    types.push((*input.ty).clone());
                }
                other => return Err(syn::Error::new_spanned(other, "expected a plain name, like `id: u32`")),
            },
            FnArg::Receiver(own) => return Err(syn::Error::new_spanned(own, "an endpoint has no `self`")),
        }
    }
    let mut seen = Vec::new();
    for part in address.split('/').filter(|part| part.contains(['{', '}'])) {
        let name = part.strip_prefix('{').and_then(|part| part.strip_suffix('}'));
        if !name.is_some_and(|name| names.iter().any(|own| own == name)) {
            let message =
                format!("`{part}` is not one of the arguments; write a whole part of the address as `{{name}}`");
            return Err(syn::Error::new(path.span(), message));
        }
        if seen.contains(&part) {
            return Err(syn::Error::new(path.span(), format!("`{part}` is in the address twice")));
        }
        seen.push(part);
    }

    let whole = match &signature.output {
        ReturnType::Default => syn::parse_quote!(()),
        ReturnType::Type(_, answer) => (**answer).clone(),
    };
    let is_stream = method == "STREAM";
    let result = parts_of_result(&whole);
    if is_stream && result.is_some() {
        let message = "a stream has one type of message; the handler says with a `Refusal` why there is no stream";
        return Err(syn::Error::new_spanned(&whole, message));
    }
    let (answer, error) = match result {
        Some((answer, error)) => (answer.clone(), Some(error.clone())),
        None => (whole.clone(), None),
    };
    owned(&answer)?;

    let name = &signature.ident;
    let texts: Vec<String> = names.iter().map(ToString::to_string).collect();
    let values: Vec<Ident> = names.iter().map(|name| format_ident!("__{name}")).collect();
    let about = format!("The server's side of `{method} {address}`.");
    let method = method.to_string();
    let endpoint = quote!(::uxide::endpoint);
    let arguments = quote!(::std::vec![#((#texts, #endpoint::value::<#types>(&#names))),*]);

    // What calling it gives, what a handler returns, and how that becomes an answer.
    let (call, new_call) = match &error {
        _ if is_stream => {
            (quote!(#endpoint::StreamCall<#answer>), quote!(#endpoint::StreamCall::new(#path, #arguments)))
        }
        Some(error) => (
            quote!(#endpoint::Call<#answer, #endpoint::Failed<#error>>),
            quote!(#endpoint::Call::new(#method, #path, #arguments)),
        ),
        None => (quote!(#endpoint::Call<#answer>), quote!(#endpoint::Call::new(#method, #path, #arguments))),
    };
    let (returned, finish) = match &error {
        _ if is_stream => (quote!(#endpoint::Feed<#answer>), quote!(#endpoint::fed)),
        Some(error) => (
            quote!(::core::result::Result<#answer, #error>),
            quote!(|__answer| {
                #endpoint::typed::<#answer, #error>(__answer, |__error: &#error| {
                    #[allow(unused_imports, clippy::needless_borrow)]
                    use #endpoint::{HasNoText as _, HasText as _};
                    (&&#endpoint::Text(__error)).text()
                })
            }),
        ),
        None => (quote!(#answer), quote!(#endpoint::plain::<#answer>)),
    };
    let error = error.map_or_else(|| quote!(::core::convert::Infallible), |error| quote!(#error));
    // An error about the type of the answer belongs where it is written.
    let work = quote_spanned! {whole.span()=>
        ::core::future::Future<Output = ::core::result::Result<#returned, #endpoint::Refusal>>
            + ::core::marker::Send
            + 'static
    };
    let handler = |context: TokenStream| {
        quote! {
            ::core::ops::Fn(#context #(#types),*) -> __Work + ::core::marker::Send + ::core::marker::Sync + 'static
        }
    };
    let (with_context, with_request, alone) =
        (handler(quote!(__Context,)), handler(quote!(::uxide::Request,)), handler(quote!()));
    let taken: String = texts.iter().map(|text| format!(", {text}")).collect();
    let advice = format!(
        "say who may call it: `{name}::serve_in(&public, async |(){taken}| …)`, with `let public = Layer::new();`"
    );
    // A stream is newer than these two.
    let without_layer = (!is_stream).then(|| {
        quote! {
            /// Answers with what `handler` returns, for everybody.
            #[deprecated(since = "0.4.0", note = #advice)]
            pub fn serve<__Handler, __Work>(handler: __Handler) -> #endpoint::Handler<#name>
            where
                __Handler: #alone,
                __Work: #work,
            {
                Self::serve_in(&#endpoint::Layer::new(), move |(), #(#values),*| handler(#(#values),*))
            }

            /// Like `serve`, and the handler gets the whole request first, for
            /// its headers.
            #[deprecated(since = "0.4.0", note = "put what reads the request into a step: `Layer::new().step(require_session)`, and use `serve_in`")]
            pub fn serve_with<__Handler, __Work>(handler: __Handler) -> #endpoint::Handler<#name>
            where
                __Handler: #with_request,
                __Work: #work,
            {
                #endpoint::Handler::new(#method, #path, &#endpoint::Layer::new(), move |(), __given| {
                    #(let #values: #types = __given.read::<#types>(#texts)?;)*
                    ::core::result::Result::Ok(handler(__given.request, #(#values),*))
                }, |__result| (#finish)(__result?))
            }
        }
    });
    Ok(quote! {
        #(#attributes)*
        #[allow(clippy::too_many_arguments)]
        #visibility fn #name(#(#names: #types),*) -> #call {
            #new_call
        }

        #[doc = #about]
        #[allow(non_camel_case_types, dead_code)]
        #visibility struct #name {}

        impl #endpoint::Endpoint for #name {
            type Answer = #answer;
            type Error = #error;
            const METHOD: &'static str = #method;
            const PATH: &'static str = #path;
        }

        #[allow(dead_code, clippy::type_complexity)]
        impl #name {
            pub const METHOD: &'static str = #method;
            pub const PATH: &'static str = #path;

            /// Answers with what `handler` returns, for a `Service`. The handler gets
            /// what `layer` passes on, and then the arguments of the description.
            pub fn serve_in<__Context, __Handler, __Work>(
                layer: &#endpoint::Layer<__Context>,
                handler: __Handler,
            ) -> #endpoint::Handler<#name>
            where
                __Context: ::core::marker::Send + 'static,
                __Handler: #with_context,
                __Work: #work,
            {
                #endpoint::Handler::new(#method, #path, layer, move |__context, __given| {
                    #(let #values: #types = __given.read::<#types>(#texts)?;)*
                    ::core::result::Result::Ok(handler(__context, #(#values),*))
                }, |__result| (#finish)(__result?))
            }

            #without_layer
        }
    })
}
