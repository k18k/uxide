//! `#[derive(Route)]`.

use std::collections::HashMap;

use proc_macro2::TokenStream;
use quote::quote;
use syn::spanned::Spanned;
use syn::{Data, DeriveInput, Error, Fields, Ident, LitStr, Type, Variant};

/// One part of an address: fixed text, or the name of a field.
enum Part {
    Text(String),
    Field(String),
}

struct Pattern {
    path: Vec<Part>,
    /// The names in the query and the fields they fill.
    query: Vec<(String, String)>,
}

fn part(text: &str, whole: &LitStr) -> syn::Result<Part> {
    match text.strip_prefix('{').and_then(|rest| rest.strip_suffix('}')) {
        Some(name) => Ok(Part::Field(name.to_string())),
        None if text.contains(['{', '}']) => {
            Err(Error::new(whole.span(), format!("`{text}`: a `{{field}}` must fill a whole part of the address")))
        }
        None => Ok(Part::Text(text.to_string())),
    }
}

fn parse(address: &LitStr) -> syn::Result<Pattern> {
    let text = address.value();
    if !text.starts_with('/') {
        return Err(Error::new(address.span(), "an address starts with `/`"));
    }
    let (path, query) = text.split_once('?').unwrap_or((&text, ""));
    let path =
        path.split('/').filter(|text| !text.is_empty()).map(|text| part(text, address)).collect::<Result<_, _>>()?;
    let query = query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| match pair.split_once('=').map(|(name, value)| (name, part(value, address))) {
            Some((name, Ok(Part::Field(field)))) => Ok((name.to_string(), field)),
            Some((_, Err(error))) => Err(error),
            _ => Err(Error::new(address.span(), format!("`{pair}`: after the `?` write `name={{field}}`"))),
        })
        .collect::<Result<_, _>>()?;
    Ok(Pattern { path, query })
}

fn is_option(kind: &Type) -> bool {
    matches!(kind, Type::Path(path) if path.path.segments.last().is_some_and(|last| last.ident == "Option"))
}

struct Expanded {
    /// Which parts are fields, to try fixed text first.
    order: Vec<bool>,
    read: TokenStream,
    write: TokenStream,
    /// The arm that tells the address as it was written.
    pattern: TokenStream,
}

fn expand(variant: &Variant) -> syn::Result<(Expanded, String, LitStr)> {
    let attribute = variant.attrs.iter().find(|attribute| attribute.path().is_ident("route")).ok_or_else(|| {
        Error::new(variant.span(), format!("`{}` needs an address: `#[route(\"/...\")]`", variant.ident))
    })?;
    let address: LitStr = attribute.parse_args()?;
    let pattern = parse(&address)?;

    let mut fields: HashMap<String, (&Ident, &Type)> = HashMap::new();
    match &variant.fields {
        Fields::Unit => {}
        Fields::Named(named) => {
            for field in &named.named {
                if let Some(name) = &field.ident {
                    fields.insert(name.to_string(), (name, &field.ty));
                }
            }
        }
        Fields::Unnamed(_) => {
            return Err(Error::new(variant.span(), "give the fields names, like `Order { id: u32 }`"));
        }
    }
    let mut take = |name: &str| {
        fields.remove(name).ok_or_else(|| {
            Error::new(address.span(), format!("`{}` has no field `{name}`, or it is used twice", variant.ident))
        })
    };

    let (mut order, mut key) = (Vec::new(), String::new());
    let (mut names, mut wanted, mut reads, mut writes) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (index, part) in pattern.path.iter().enumerate() {
        match part {
            Part::Text(text) => {
                order.push(false);
                key.push_str(&format!("/{text}"));
                wanted.push(quote!(::core::option::Option::Some(#text)));
                writes.push(quote!(.with(::std::string::String::from(#text))));
            }
            Part::Field(field) => {
                let (name, kind) = take(field)?;
                if is_option(kind) {
                    return Err(Error::new(kind.span(), "only a value after the `?` can be left out"));
                }
                order.push(true);
                key.push_str("/{}");
                wanted.push(quote!(::core::option::Option::None));
                reads.push(quote!(#name: address.part(#index)?));
                writes.push(quote!(.with(::core::clone::Clone::clone(#name))));
                names.push(name);
            }
        }
    }
    for (query, field) in &pattern.query {
        let (name, kind) = take(field)?;
        if is_option(kind) {
            reads.push(quote!(#name: address.query(#query)));
            writes.push(quote!(.add_query(#query, #name.as_ref())));
        } else {
            reads.push(quote!(#name: address.query(#query)?));
            writes.push(quote!(.add_query(#query, ::core::option::Option::Some(#name))));
        }
        names.push(name);
    }
    if let Some((name, _)) = fields.values().next() {
        return Err(Error::new(name.span(), format!("`{name}` is not in the address: add `{{{name}}}` to it")));
    }

    let variant = &variant.ident;
    let expanded = Expanded {
        order,
        read: quote! {
            if address.matches(&[#(#wanted),*]) {
                let found = (|| ::core::option::Option::Some(Self::#variant { #(#reads),* }))();
                if found.is_some() {
                    return found;
                }
            }
        },
        pattern: quote!(Self::#variant { .. } => #address),
        write: quote!(Self::#variant { #(#names),* } => ::uxide::router::Address::default() #(#writes)*.to_string()),
    };
    Ok((expanded, key, address))
}

pub fn derive(input: DeriveInput) -> syn::Result<TokenStream> {
    let Data::Enum(data) = &input.data else {
        return Err(Error::new(input.ident.span(), "`Route` is for an enum with one variant for each address"));
    };
    let mut variants = Vec::new();
    let mut seen: HashMap<String, Ident> = HashMap::new();
    for variant in &data.variants {
        let (expanded, key, address) = expand(variant)?;
        if let Some(other) = seen.insert(key, variant.ident.clone()) {
            return Err(Error::new(address.span(), format!("`{other}` already has this address")));
        }
        variants.push(expanded);
    }
    let writes: Vec<_> = variants.iter().map(|variant| variant.write.clone()).collect();
    let patterns: Vec<_> = variants.iter().map(|variant| variant.pattern.clone()).collect();
    // `/orders/new` before `/orders/{id}`.
    variants.sort_by(|a, b| a.order.cmp(&b.order));
    let reads = variants.iter().map(|variant| &variant.read);

    let name = &input.ident;
    Ok(quote! {
        impl ::uxide::Route for #name {
            fn from_address(address: &str) -> ::core::option::Option<Self> {
                let address = ::uxide::router::Address::parse(address);
                #(#reads)*
                ::core::option::Option::None
            }

            fn address(&self) -> ::std::string::String {
                match self { #(#writes),* }
            }

            fn pattern(&self) -> &'static str {
                match self { #(#patterns),* }
            }
        }
    })
}
