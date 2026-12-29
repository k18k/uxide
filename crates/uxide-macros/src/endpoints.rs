//! `#[endpoints] mod api { … }`: a server that has forgotten an endpoint does not compile.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Attribute, Ident, Item, ItemMod, Signature, Token, Visibility};

/// What is asked of a function with `#[endpoint]` here. `endpoint.rs` reads the rest.
struct Described {
    attributes: Vec<Attribute>,
    visibility: Visibility,
    name: Ident,
}

impl syn::parse::Parse for Described {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Described> {
        let (attributes, visibility) = (input.call(Attribute::parse_outer)?, input.parse()?);
        let signature: Signature = input.parse()?;
        input.parse::<Token![;]>()?;
        Ok(Described { attributes, visibility, name: signature.ident })
    }
}

fn is_endpoint(attribute: &Attribute) -> bool {
    attribute.path().segments.last().is_some_and(|last| last.ident == "endpoint")
}

pub fn expand(mut module: ItemMod) -> syn::Result<TokenStream> {
    let Some((_, items)) = &mut module.content else {
        let message = "write the descriptions here, in braces: `#[endpoints] pub mod api { … }`";
        return Err(syn::Error::new_spanned(&module, message));
    };
    let mut fields = Vec::new();
    for item in items.iter() {
        // A function without a body is nothing that `syn` has a name for.
        let Item::Verbatim(tokens) = item else { continue };
        let Ok(described) = syn::parse2::<Described>(tokens.clone()) else { continue };
        let Described { attributes, visibility, name } = described;
        if !attributes.iter().any(is_endpoint) {
            continue;
        }
        if matches!(visibility, Visibility::Inherited) {
            let message = format!("write `pub fn {name}`: the server and the app are outside of this module");
            return Err(syn::Error::new(name.span(), message));
        }
        let own: Vec<_> = attributes.into_iter().filter(|own| own.path().is_ident("cfg")).collect();
        fields.push((own, name));
    }
    if fields.is_empty() {
        let message = "there is no function with `#[endpoint(…)]` in this module";
        return Err(syn::Error::new_spanned(&module.ident, message));
    }
    let (conditions, names): (Vec<_>, Vec<_>) = fields.into_iter().unzip();
    items.push(Item::Verbatim(quote! {
        /// What answers each endpoint of this module: `name: name::serve_in(…)`. The compiler
        /// names the one that is missing.
        #[allow(dead_code)]
        pub struct Handlers {
            #(#(#conditions)* pub #names: ::uxide::endpoint::Handler<#names>,)*
        }

        #[allow(dead_code)]
        impl Handlers {
            /// The server's side of all of them, to run or to put into a larger one.
            pub fn service(self) -> ::uxide::Service {
                let service = ::uxide::Service::new();
                #(#(#conditions)* let service = service.on(self.#names);)*
                service
            }
        }
    }));
    Ok(quote!(#module))
}
