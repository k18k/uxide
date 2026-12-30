//! What a component or a module is for.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::parse::Parser;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::{Error, FnArg, Ident, ItemFn, Meta, Pat, Signature, Token};

/// In the order that `__on_target!` expects.
const ALL: [&str; 6] = ["ios", "android", "web", "gtk", "mac", "windows"];

/// The targets whose native code is Rust, in a folder with the name of the target.
#[derive(Clone, Copy, PartialEq)]
pub enum InRust {
    Gtk,
    Windows,
}

impl InRust {
    pub const ALL: [InRust; 2] = [InRust::Gtk, InRust::Windows];

    /// The name of the target and of the folder.
    pub fn name(self) -> &'static str {
        match self {
            InRust::Gtk => "gtk",
            InRust::Windows => "windows",
        }
    }

    fn system(self) -> &'static str {
        match self {
            InRust::Gtk => "Linux",
            InRust::Windows => "Windows",
        }
    }

    /// Takes the first code in an app for this target and the second one everywhere else.
    pub fn choose(self, here: &TokenStream, others: &TokenStream) -> TokenStream {
        let choice = format_ident!("__on_{}", self.name());
        quote!(::uxide::#choice! { { #here } { #others } })
    }
}

/// Targets in the order of [`ALL`].
pub struct Targets(Vec<&'static str>);

fn known(name: &Ident) -> syn::Result<&'static str> {
    ALL.into_iter().find(|own| name == own).ok_or_else(|| {
        Error::new(
            name.span(),
            format!("`{name}` is not a target: there are `ios`, `android`, `web`, `gtk`, `mac` and `windows`"),
        )
    })
}

impl Targets {
    pub fn new(names: Vec<&'static str>) -> Targets {
        Targets(ALL.into_iter().filter(|name| names.contains(name)).collect())
    }

    /// Reads `ios, android` or `not(web)`. `None` if the attribute of a component is about
    /// something else.
    pub fn of(attribute: &TokenStream) -> syn::Result<Option<Targets>> {
        const OTHERS: [&str; 3] = ["patchable", "native", "compiled"];
        let Ok(listed) = Punctuated::<Meta, Token![,]>::parse_terminated.parse2(attribute.clone()) else {
            return Ok(None);
        };
        if listed.is_empty() || listed.iter().any(|meta| OTHERS.iter().any(|other| meta.path().is_ident(other))) {
            return Ok(None);
        }
        if let (1, Some(Meta::List(list))) = (listed.len(), listed.first())
            && list.path.is_ident("not")
        {
            let left_out = list.parse_args_with(Punctuated::<Ident, Token![,]>::parse_terminated)?;
            let left_out = left_out.iter().map(known).collect::<syn::Result<Vec<_>>>()?;
            return Ok(Some(Targets(ALL.into_iter().filter(|name| !left_out.contains(name)).collect())));
        }
        let name = |meta: &Meta| match meta {
            Meta::Path(path) => path.get_ident().ok_or_else(|| Error::new(path.span(), "not a target")).and_then(known),
            meta => Err(Error::new(meta.span(), "write the targets like `ios, android`, or `not(web)`")),
        };
        Ok(Some(Targets::new(listed.iter().map(name).collect::<syn::Result<_>>()?)))
    }

    /// Takes the first code for these targets and the second one for the others.
    pub fn choose(&self, here: &TokenStream, others: &TokenStream) -> TokenStream {
        let names = self.0.iter().map(|name| format_ident!("{name}"));
        quote!(::uxide::__on_target! { [#(#names)*] { #here } { #others } })
    }

    /// A component for these targets. On another one it has its name and its properties, and what it
    /// returns is no view. Its body is left out there.
    pub fn component(&self, item: TokenStream) -> syn::Result<TokenStream> {
        let (function, native) = match syn::parse2::<ItemFn>(item.clone()) {
            Ok(function) => (function, None),
            Err(error) => {
                let Ok(syn::TraitItem::Fn(described)) = syn::parse2(without_visibility(item.clone())) else {
                    return Err(error);
                };
                let targets: Vec<_> =
                    InRust::ALL.into_iter().filter(|target| self.0.contains(&target.name())).collect();
                if targets.is_empty() || targets.len() < self.0.len() {
                    let message = "a component without a body has native code in the folders `gtk` and `windows`, so it \
                                   is for them alone: `#[component(gtk)]` or `#[component(gtk, windows)]`";
                    return Err(Error::new(described.sig.span(), message));
                }
                (native_component(&targets, &item, &described.sig)?, Some((targets, described.sig)))
            }
        };
        let here = quote!(#[::uxide::component] #function);
        let others = stand_in(&function)?;
        let chosen = self.choose(&here, &others);
        let Some((targets, described)) = native else { return Ok(chosen) };
        let (name, at) = (described.ident.to_string(), described.ident.span());
        let halves =
            targets.into_iter().map(|target| native_file(target, &name, at)).collect::<syn::Result<Vec<_>>>()?;
        Ok(quote!(#chosen #(#halves)*))
    }
}

/// `pub fn name(…) -> …;` as the function of a trait, which has no `pub`.
fn without_visibility(item: TokenStream) -> TokenStream {
    let read = |input: syn::parse::ParseStream| {
        let attributes = input.call(syn::Attribute::parse_outer)?;
        input.parse::<syn::Visibility>()?;
        let rest: TokenStream = input.parse()?;
        Ok(quote!(#(#attributes)* #rest))
    };
    read.parse2(item.clone()).unwrap_or(item)
}

fn visibility_of(item: &TokenStream) -> syn::Visibility {
    let read = |input: syn::parse::ParseStream| {
        input.call(syn::Attribute::parse_outer)?;
        let visibility = input.parse()?;
        input.parse::<TokenStream>()?;
        Ok(visibility)
    };
    read.parse2(item.clone()).unwrap_or(syn::Visibility::Inherited)
}

/// `GtkRating` or `Printer` as the name of a file: `gtk_rating`.
fn file_name(name: &str) -> String {
    let mut file = String::new();
    for (index, letter) in name.chars().enumerate() {
        if letter.is_uppercase() && index > 0 {
            file.push('_');
        }
        file.extend(letter.to_lowercase());
    }
    file
}

/// The name of the module that the file becomes.
pub fn half_name(target: InRust, name: &str) -> Ident {
    format_ident!("__{}_in_{}", file_name(name), target.name())
}

/// The file with the native half for a target, which only an app for it contains.
pub fn native_file(target: InRust, name: &str, at: proc_macro2::Span) -> syn::Result<TokenStream> {
    let folder = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default();
    let path = std::path::Path::new(&folder).join(target.name()).join(format!("{}.rs", file_name(name)));
    if !path.is_file() {
        let (system, folder) = (target.system(), target.name());
        return Err(Error::new(at, format!("the code for {system} belongs into {folder}/{}.rs", file_name(name))));
    }
    let (path, half) = (path.display().to_string(), half_name(target, name));
    Ok(target.choose(&quote!(#[path = #path] mod #half;), &TokenStream::new()))
}

/// A component whose view comes from the folders of these targets.
fn native_component(targets: &[InRust], item: &TokenStream, described: &Signature) -> syn::Result<ItemFn> {
    let (visibility, name, inputs, output) =
        (visibility_of(item), &described.ident, &described.inputs, &described.output);
    let text = name.to_string();
    let mut names = Vec::new();
    for input in inputs {
        match input {
            FnArg::Typed(argument) => match &*argument.pat {
                Pat::Ident(pattern) => names.push(pattern.ident.clone()),
                other => return Err(Error::new(other.span(), "a component property must be a plain name")),
            },
            FnArg::Receiver(receiver) => return Err(Error::new(receiver.span(), "a component cannot take `self`")),
        }
    }
    let attributes = syn::parse2::<syn::TraitItemFn>(without_visibility(item.clone()))?.attrs;
    let nothing = quote!({ #(let _ = #names;)* ::uxide::Native::new(#text) });
    let body = targets.iter().fold(nothing, |others, target| {
        let half = half_name(*target, &text);
        target.choose(&quote!(::uxide::Native::new(#text).widget(move || #half::widget(#(#names),*))), &others)
    });
    syn::parse2(quote! {
        #(#attributes)*
        #visibility fn #name(#inputs) #output {
            #body
        }
    })
}

/// What stands for a component on a target that it is not for.
fn stand_in(function: &ItemFn) -> syn::Result<TokenStream> {
    let (visibility, name) = (&function.vis, &function.sig.ident);
    let not_here = quote!(::uxide::targets::NotForThisTarget);
    if function.sig.inputs.is_empty() {
        let marker = format_ident!("{name}Component");
        return Ok(quote! {
            #[doc(hidden)]
            #[allow(dead_code)]
            #visibility enum #marker {}

            #[allow(non_snake_case, dead_code)]
            #visibility fn #name() -> #not_here<#marker> {
                #not_here::new()
            }
        });
    }
    let (mut names, mut types) = (Vec::new(), Vec::new());
    for input in &function.sig.inputs {
        if let FnArg::Typed(argument) = input
            && let Pat::Ident(pattern) = &*argument.pat
        {
            names.push(&pattern.ident);
            types.push(&argument.ty);
        }
    }
    Ok(quote! {
        #[allow(non_camel_case_types, dead_code)]
        #visibility struct #name {
            #(pub #names: #types),*
        }

        #[allow(non_snake_case, dead_code)]
        #visibility fn #name(_: #name) -> #not_here<#name> {
            #not_here::new()
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targets_are_listed_or_left_out() {
        let read = |text: &str| Targets::of(&text.parse().unwrap()).map(|found| found.map(|found| found.0));
        assert_eq!(read("gtk, ios").unwrap(), Some(vec!["ios", "gtk"]));
        assert_eq!(read("not(web, ios)").unwrap(), Some(vec!["android", "gtk", "mac", "windows"]));
        assert_eq!(read("patchable").unwrap(), None);
        assert_eq!(read("").unwrap(), None);
        assert!(read("linux").unwrap_err().to_string().contains("`linux` is not a target"));
        assert_eq!(file_name("GtkRating"), "gtk_rating");
    }
}
