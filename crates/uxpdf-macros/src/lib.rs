//! The macros of [uxpdf](https://crates.io/crates/uxpdf), which exports them.

mod elements;

use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::{Expr, FnArg, Ident, ItemFn, Lit, Pat, Path, ReturnType, Token, Type, parse_macro_input};

/// Describes a part of a document: elements with properties (`name: value,`),
/// texts (`"{name}"`), components, `if`, `match`, `for`, and Rust in braces.
///
/// ```ignore
/// uxpdf! {
///     Text { font_size: 24, bold: true, "Report for {month}" }
///     for day in &days {
///         Row { justify: Justify::SpaceBetween, "{day.name}" "{day.total}" }
///     }
/// }
/// ```
#[proc_macro]
pub fn uxpdf(input: TokenStream) -> TokenStream {
    let items = parse_macro_input!(input as elements::Items);
    elements::expand(&items).into()
}

/// Makes a function an element of `uxpdf!`. Its parameters become the properties,
/// and one called `children` takes what is nested in it.
///
/// ```ignore
/// #[component]
/// fn Item(name: &str, price: f64) -> impl IntoPdfView {
///     uxpdf! { Row { justify: Justify::SpaceBetween, "{name}" "{price:.2}" } }
/// }
///
/// uxpdf! { Item { name: "Coffee", price: 3.5 } }
/// ```
#[proc_macro_attribute]
pub fn component(_: TokenStream, item: TokenStream) -> TokenStream {
    let function = parse_macro_input!(item as ItemFn);
    expand_component(function).unwrap_or_else(syn::Error::into_compile_error).into()
}

/// Makes a function a document: it returns a `Pdf`. `name` is the name of the file
/// and of the document in a command or a module. The other options are the methods
/// of `Pdf`, and their values can use the input.
///
/// ```ignore
/// #[pdf(name = monthly_report, size = PageSize::A5, title = format!("Report {}", input.month))]
/// fn MonthlyReport(input: Json<Input>) {
///     uxpdf! { Text { "{input.month}" } }
/// }
/// ```
#[proc_macro_attribute]
pub fn pdf(options: TokenStream, item: TokenStream) -> TokenStream {
    let options = parse_macro_input!(options with Punctuated::<Setting, Token![,]>::parse_terminated);
    let function = parse_macro_input!(item as ItemFn);
    expand_pdf(options, function).unwrap_or_else(syn::Error::into_compile_error).into()
}

/// Writes the `main` of a project whose documents become a command, or a
/// WebAssembly module: `uxpdf::generators!(MonthlyReport, Invoice);`
#[proc_macro]
pub fn generators(input: TokenStream) -> TokenStream {
    let paths = parse_macro_input!(input with Punctuated::<Path, Token![,]>::parse_terminated);
    if paths.is_empty() {
        let message = "name the functions with `#[pdf]`: `generators!(MonthlyReport)`";
        return syn::Error::new(proc_macro2::Span::call_site(), message).into_compile_error().into();
    }
    let paths: Vec<Path> = paths.into_iter().collect();
    let labels = paths.iter().enumerate().map(|(index, path)| {
        let label = format_ident!("LABEL_{index}");
        quote! {
            #[used]
            #[unsafe(link_section = "uxpdf")]
            static #label: [u8; #path::NAME.len() + 1] = ::uxpdf::wasm::label(#path::NAME);
        }
    });
    quote! {
        fn __uxpdf_generators() -> ::std::vec::Vec<::uxpdf::Generator> {
            ::std::vec![#(::uxpdf::Generator::new(#paths::NAME, #paths)),*]
        }

        #[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
        fn main() -> ::std::process::ExitCode {
            ::uxpdf::run(&__uxpdf_generators())
        }

        #[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
        fn main() {}

        // What the JavaScript file calls, and the names for it, which
        // `uxpdf build wasm` reads out of the module.
        #[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
        const _: () = {
            #(#labels)*

            #[unsafe(no_mangle)]
            extern "C" fn uxpdf_room(length: usize) -> *mut u8 {
                ::uxpdf::wasm::room(length)
            }
            #[unsafe(no_mangle)]
            unsafe extern "C" fn uxpdf_seed(bytes: *mut u8, length: usize) {
                // SAFETY: the same as below.
                unsafe { ::uxpdf::wasm::seed(bytes, length) }
            }
            #[unsafe(no_mangle)]
            unsafe extern "C" fn uxpdf_make(index: usize, input: *mut u8, length: usize) -> u32 {
                // SAFETY: the JavaScript file passes what `uxpdf_room` gave, once.
                unsafe { ::uxpdf::wasm::make(&__uxpdf_generators()[index], input, length) }
            }
            #[unsafe(no_mangle)]
            extern "C" fn uxpdf_answer() -> *const u8 {
                ::uxpdf::wasm::answer()
            }
            #[unsafe(no_mangle)]
            extern "C" fn uxpdf_length() -> usize {
                ::uxpdf::wasm::length()
            }
            #[unsafe(no_mangle)]
            extern "C" fn uxpdf_done() {
                ::uxpdf::wasm::done()
            }
        };
    }
    .into()
}

/// `margin = 40`
struct Setting {
    name: Ident,
    value: Expr,
}

impl Parse for Setting {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let name = input.parse()?;
        input.parse::<Token![=]>()?;
        Ok(Setting { name, value: input.parse()? })
    }
}

/// `MonthlyReport` becomes `monthly_report`.
fn snake(name: &str) -> String {
    let mut snake = String::new();
    for letter in name.chars() {
        if letter.is_uppercase() && !snake.is_empty() && !snake.ends_with('_') {
            snake.push('_');
        }
        snake.extend(letter.to_lowercase());
    }
    snake
}

fn document_name(value: &Expr) -> syn::Result<String> {
    let name = match value {
        Expr::Path(path) => path.path.get_ident().map(Ident::to_string),
        Expr::Lit(literal) => match &literal.lit {
            Lit::Str(text) => Some(text.value()),
            _ => None,
        },
        _ => None,
    };
    let is_letter = |letter: char| letter.is_ascii_alphanumeric() || matches!(letter, '_' | '-');
    name.filter(|name| name.starts_with(|first: char| first.is_ascii_alphabetic()) && name.chars().all(is_letter))
        .ok_or_else(|| {
            let message = "the name of a document has letters, digits, `_` and `-`, with a letter first: \
                           `name = monthly_report`";
            syn::Error::new(value.span(), message)
        })
}

/// `fn Order(order: Order)`: what the macro adds under the name of the function
/// would hide the type.
fn check_names(function: &ItemFn) -> syn::Result<()> {
    let name = &function.sig.ident;
    for input in &function.sig.inputs {
        match input {
            FnArg::Receiver(receiver) => return Err(syn::Error::new(receiver.span(), "this cannot take `self`")),
            FnArg::Typed(argument) => {
                if matches!(&*argument.ty, Type::Path(path) if path.path.is_ident(name)) {
                    let message =
                        format!("the function `{name}` has the name of a type it takes: call it `{name}View`");
                    return Err(syn::Error::new(argument.ty.span(), message));
                }
            }
        }
    }
    Ok(())
}

fn expand_pdf(options: Punctuated<Setting, Token![,]>, function: ItemFn) -> syn::Result<TokenStream2> {
    check_names(&function)?;
    let ItemFn { attrs, vis, sig, block, .. } = function;
    if !sig.generics.params.is_empty() || sig.asyncness.is_some() {
        return Err(syn::Error::new(sig.span(), "a document cannot be generic or `async`"));
    }
    if sig.inputs.len() > 1 {
        let message = "a document takes one input, such as `input: Json<Input>`: put everything into its type";
        return Err(syn::Error::new(sig.inputs[1].span(), message));
    }
    let mut name = snake(&sig.ident.to_string());
    let (mut methods, mut values) = (Vec::new(), Vec::new());
    // The others change what these begin with.
    let mut options: Vec<Setting> = options.into_iter().collect();
    options.sort_by_key(|option| match option.name.to_string().as_str() {
        "theme" => 0,
        "size" => 1,
        "margin" => 2,
        _ => 3,
    });
    for Setting { name: option, value } in options {
        if option == "name" {
            name = document_name(&value)?;
        } else {
            methods.push(option);
            values.push(value);
        }
    }
    let locals: Vec<Ident> = (0..values.len()).map(|index| format_ident!("__option_{index}")).collect();
    let (ident, inputs) = (&sig.ident, &sig.inputs);
    Ok(quote! {
        #(#attrs)*
        #[allow(non_snake_case)]
        #vis fn #ident(#inputs) -> ::uxpdf::Pdf {
            // First, since the content may take the input apart.
            #(let #locals = #values;)*
            #[allow(clippy::redundant_closure_call)]
            let __view = (move || #block)();
            ::uxpdf::Pdf::new(#ident::NAME, __view)#(.#methods(#locals))*
        }

        #[doc(hidden)]
        #[allow(non_camel_case_types, dead_code)]
        #vis struct #ident {}

        impl #ident {
            #[doc(hidden)]
            #[allow(dead_code)]
            pub const NAME: &'static str = #name;
        }
    })
}

/// Gives every reference without a lifetime this one: a `struct` needs it.
fn name_lifetimes(ty: &mut Type, lifetime: &syn::Lifetime, found: &mut bool) {
    match ty {
        Type::Reference(reference) => {
            if reference.lifetime.is_none() {
                reference.lifetime = Some(lifetime.clone());
                *found = true;
            }
            name_lifetimes(&mut reference.elem, lifetime, found);
        }
        Type::Slice(slice) => name_lifetimes(&mut slice.elem, lifetime, found),
        Type::Array(array) => name_lifetimes(&mut array.elem, lifetime, found),
        Type::Tuple(tuple) => tuple.elems.iter_mut().for_each(|ty| name_lifetimes(ty, lifetime, found)),
        Type::Path(path) => {
            for segment in &mut path.path.segments {
                if let syn::PathArguments::AngleBracketed(arguments) = &mut segment.arguments {
                    for argument in &mut arguments.args {
                        if let syn::GenericArgument::Type(ty) = argument {
                            name_lifetimes(ty, lifetime, found);
                        }
                    }
                }
            }
        }
        _ => {}
    }
}

fn expand_component(mut function: ItemFn) -> syn::Result<TokenStream2> {
    check_names(&function)?;
    if matches!(function.sig.output, ReturnType::Default) {
        function.sig.output = syn::parse_quote!(-> impl ::uxpdf::IntoPdfView);
    }
    if function.sig.inputs.is_empty() {
        return Ok(quote!(#[allow(non_snake_case)] #function));
    }
    let lifetime: syn::Lifetime = syn::parse_quote!('uxpdf);
    let mut has_lifetime = false;
    let (mut names, mut patterns, mut types, mut docs) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for input in &function.sig.inputs {
        let FnArg::Typed(argument) = input else { continue };
        let Pat::Ident(pattern) = &*argument.pat else {
            let message = "a property must be a plain name, like `title: &str`";
            return Err(syn::Error::new(argument.pat.span(), message));
        };
        if let Type::ImplTrait(ty) = &*argument.ty {
            let message = "a property cannot be `impl …`: write `fn Name<T: Trait>(value: T)`";
            return Err(syn::Error::new(ty.span(), message));
        }
        let mut ty = (*argument.ty).clone();
        name_lifetimes(&mut ty, &lifetime, &mut has_lifetime);
        let (name, changes) = (&pattern.ident, &pattern.mutability);
        patterns.push(quote!(#changes #name));
        names.push(name.clone());
        types.push(ty);
        docs.push(argument.attrs.clone());
    }
    if has_lifetime {
        function.sig.generics.params.insert(0, syn::parse_quote!(#lifetime));
    }
    let (visibility, name, generics) = (&function.vis, function.sig.ident.clone(), function.sig.generics.clone());
    let (_, short, bounds) = generics.split_for_impl();
    function.sig.inputs = syn::parse_quote!(#name { #(#patterns),* }: #name #short);
    let about = format!("The properties of [`{name}`].");
    let visibility = visibility.clone();
    Ok(quote! {
        #[doc = #about]
        #[allow(non_camel_case_types)]
        #visibility struct #name #generics #bounds {
            #(#(#docs)* pub #names: #types),*
        }

        #[allow(non_snake_case)]
        #function
    })
}
