//! `#[component(patchable)]` and `#[component(native)]`: a component that is compiled
//! twice, into the app and into a package that a patch can replace, and one that such a
//! component finds in the app.

use proc_macro2::TokenStream as Tokens;
use quote::{format_ident, quote};
use syn::parse::{Parse, ParseStream};
use syn::{FnArg, GenericArgument, Ident, ItemFn, LitStr, Pat, PathArguments, ReturnType, Token, Type, TypeParamBound};

enum Kind {
    /// In the package of this name.
    Patchable(String),
    /// Always in the native part, also when a component of a package uses it.
    Native,
}

impl Parse for Kind {
    fn parse(input: ParseStream) -> syn::Result<Kind> {
        let word: Ident = input.parse()?;
        match word.to_string().as_str() {
            "native" => Ok(Kind::Native),
            "patchable" if input.peek(Token![=]) => {
                input.parse::<Token![=]>()?;
                Ok(Kind::Patchable(input.parse::<LitStr>()?.value()))
            }
            "patchable" => Ok(Kind::Patchable("main".into())),
            _ => Err(syn::Error::new(word.span(), "expected `patchable`, `patchable = \"name\"` or `native`")),
        }
    }
}

/// How a property crosses the boundary.
enum Way {
    Value(Type),
    Signal(Type),
    /// `Rc<dyn Fn(…)>`, with the types of its arguments.
    Callback(Vec<Type>),
}

fn last_with_one(own: &Type, name: &str) -> Option<GenericArgument> {
    let Type::Path(path) = own else { return None };
    let last = path.path.segments.last().filter(|last| last.ident == name)?;
    let PathArguments::AngleBracketed(arguments) = &last.arguments else { return None };
    arguments.args.first().cloned()
}

fn way(own: &Type) -> syn::Result<Way> {
    if let Some(GenericArgument::Type(inner)) = last_with_one(own, "Signal") {
        return Ok(Way::Signal(inner));
    }
    let Some(GenericArgument::Type(Type::TraitObject(object))) = last_with_one(own, "Rc") else {
        let has_no_way = match own {
            Type::Path(path) => path.path.segments.last().is_some_and(|last| last.ident == "Children"),
            Type::Reference(_) | Type::ImplTrait(_) => true,
            _ => false,
        };
        if has_no_way {
            let message = "this cannot cross into a package: take a value with `#[derive(Uxv)]`, a `Signal` of one, or an \
                           `Rc<dyn Fn(…)>`";
            return Err(syn::Error::new_spanned(own, message));
        }
        return Ok(Way::Value(own.clone()));
    };
    let called = object.bounds.iter().find_map(|bound| match bound {
        TypeParamBound::Trait(bound) => bound.path.segments.last().filter(|last| last.ident == "Fn"),
        _ => None,
    });
    match called.map(|called| &called.arguments) {
        Some(PathArguments::Parenthesized(called)) if matches!(called.output, ReturnType::Default) => {
            Ok(Way::Callback(called.inputs.iter().map(|input| input.ty.clone()).collect()))
        }
        _ => Err(syn::Error::new_spanned(own, "only an `Rc<dyn Fn(…)>` without an answer can cross into a package")),
    }
}

/// What `#[uxide::main]` does with the packages that `uxide` has built, and how `uxide`
/// asks an app on this computer for its components.
pub fn in_main() -> (Tokens, Tokens) {
    let file = std::env::var("UXIDE_PACKAGES").unwrap_or_default();
    // It is not there yet when `uxide check` comes first.
    let carry = std::path::Path::new(&file)
        .is_file()
        .then(|| quote!(::uxide::with_patches! { ::uxide::patches::carry(::core::include!(#file)); }));
    let describe = quote! {
        const _: ::core::option::Option<&str> = ::core::option_env!("UXIDE_PACKAGES");

        ::uxide::with_patches! {
            #[cfg(not(any(target_os = "ios", target_os = "android")))]
            #[unsafe(no_mangle)]
            pub extern "C" fn uxide_describe() {
                ::std::println!("{}", ::uxide::patches::describe(::std::env::args().skip(3)));
            }
        }
    };
    (carry.unwrap_or_default(), describe)
}

/// How an app that is a package as a whole starts, for `uxide run --preview`. Others must not
/// have it: a patch would contain the app.
pub fn whole() -> Tokens {
    let is_whole = std::env::var("UXIDE_PREVIEW").is_ok_and(|value| !value.is_empty());
    let entry = is_whole.then(|| {
        quote! {
            #[cfg(target_os = "wasi")]
            #[unsafe(no_mangle)]
            extern "C" fn uxide_component___app() {
                ::uxide::patches::mount(|_| {
                    __uxide_main();
                    ::uxide::patches::launched()
                });
            }
        }
    });
    quote! {
        const _: ::core::option::Option<&str> = ::core::option_env!("UXIDE_PREVIEW");
        #entry
    }
}

/// Without a word in the brackets it is the usual component.
pub fn component(kind: Tokens, function: ItemFn) -> syn::Result<Tokens> {
    expand(&syn::parse2(kind)?, function)
}

fn expand(kind: &Kind, mut function: ItemFn) -> syn::Result<Tokens> {
    let name = function.sig.ident.clone();
    let (text, name_span) = (name.to_string(), name.span());
    let visibility = function.vis.clone();
    let docs: Vec<_> = function.attrs.iter().filter(|attribute| attribute.path().is_ident("doc")).cloned().collect();

    let (mut names, mut types, mut ways) = (Vec::new(), Vec::new(), Vec::new());
    for input in &function.sig.inputs {
        let FnArg::Typed(argument) = input else {
            return Err(syn::Error::new_spanned(input, "a component cannot take `self`"));
        };
        let Pat::Ident(pattern) = &*argument.pat else {
            return Err(syn::Error::new_spanned(&argument.pat, "a component property must be a plain name"));
        };
        names.push(pattern.ident.clone());
        types.push((*argument.ty).clone());
        ways.push(way(&argument.ty)?);
    }

    // What the author has written, under another name.
    let own = format_ident!("{name}Compiled");
    function.sig.ident = own.clone();
    function.vis = syn::Visibility::Inherited;
    let built = if names.is_empty() { quote!(#own()) } else { quote!(#own(#own { #(#names),* })) };

    let give = names.iter().zip(&ways).map(|(name, way)| match way {
        Way::Value(_) => quote!(.value(&#name)),
        Way::Signal(_) => quote!(.signal(#name)),
        Way::Callback(arguments) => {
            let given: Vec<Ident> = (0..arguments.len()).map(|at| format_ident!("__given_{at}")).collect();
            quote!(.given(move |__bytes| {
                let (#(#given,)*): (#(#arguments,)*) = ::uxide::patches::known(&__bytes);
                #name(#(#given),*)
            }))
        }
    });
    let give = quote!(::uxide::patches::Gift::default()#(#give)*);
    let take = names.iter().zip(&ways).enumerate().map(|(at, (name, way))| match way {
        Way::Value(own) => quote!(let #name = __given.value::<#own>(#at);),
        Way::Signal(own) => quote!(let #name = __given.signal::<#own>(#at);),
        Way::Callback(arguments) => {
            let given: Vec<Ident> = (0..arguments.len()).map(|at| format_ident!("__given_{at}")).collect();
            quote! {
                let #name: ::std::rc::Rc<dyn Fn(#(#arguments),*)> = {
                    let __call = __given.invoke(#at);
                    ::std::rc::Rc::new(move |#(#given: #arguments),*| __call(::uxide::patches::write(&(#(#given,)*))))
                };
            }
        }
    });
    let take = quote!(#(#take)*);
    let shapes = names.iter().zip(&ways).map(|(name, way)| {
        let name = name.to_string();
        match way {
            Way::Value(own) => quote!(::std::format!("{}: {}", #name, ::uxide::patches::shape_of::<#own>())),
            Way::Signal(own) => quote!(::std::format!("{}: Signal of {}", #name, ::uxide::patches::shape_of::<#own>())),
            Way::Callback(arguments) => {
                quote!(::std::format!("{}: Fn with {}", #name, ::uxide::patches::shape_of::<(#(#arguments,)*)>()))
            }
        }
    });
    let shape = quote!(|| {
        let __parts: ::std::vec::Vec<::std::string::String> = ::std::vec![#(#shapes),*];
        __parts.join(" | ")
    });

    let (properties, arguments) = if names.is_empty() {
        (Tokens::new(), Tokens::new())
    } else {
        let properties = quote! {
            #(#docs)*
            #[allow(non_camel_case_types)]
            #visibility struct #name { #(pub #names: #types),* }
        };
        (properties, quote!(#name { #(#names),* }: #name))
    };
    let stub = |body: Tokens| {
        quote! {
            #[allow(non_snake_case)]
            #visibility fn #name(#arguments) -> ::uxide::Node { #body }
        }
    };
    let direct = quote!(::uxide::IntoView::into_view(#built));

    // One crate can have several packages. The command builds each with its name.
    let (group, is_here) = match kind {
        Kind::Native => (None, false),
        Kind::Patchable(group) => {
            let wanted = std::env::var("UXIDE_PACKAGE").ok();
            (Some(group.clone()), wanted.is_none_or(|wanted| wanted == *group))
        }
    };
    let exported = |kind: &str| format_ident!("uxide_{kind}_{text}");
    let (mount, needs, has) = (exported("component"), exported("needs"), exported("shape"));
    let in_package = if is_here {
        let stub = stub(direct.clone());
        quote! {
            #stub
            #[unsafe(no_mangle)]
            #[allow(non_snake_case)]
            extern "C" fn #mount() {
                ::uxide::patches::mount(|__given| { #take #direct });
            }
            #[unsafe(no_mangle)]
            #[allow(non_snake_case)]
            extern "C" fn #has() { ::uxide::patches::tell_shape(&(#shape)()); }
        }
    } else {
        let stub = stub(quote!(#give.node(#text)));
        quote! {
            #stub
            #[unsafe(no_mangle)]
            #[allow(non_snake_case)]
            extern "C" fn #needs() { ::uxide::patches::tell_shape(&(#shape)()); }
        }
    };
    let in_base = match &group {
        // From the package, if the app has one.
        Some(group) => stub(quote! {
            match ::uxide::patches::package(#group) {
                ::core::option::Option::Some(__package) => __package.mount(#text, #give),
                ::core::option::Option::None => #direct,
            }
        }),
        None => stub(direct.clone()),
    };
    let called = if names.is_empty() { quote!(#name()) } else { quote!(#name(#name { #(#names),* })) };
    let group = group
        .map_or_else(|| quote!(::core::option::Option::None), |group| quote!(::core::option::Option::Some(#group)));
    // A native one may use what only a phone has. A patchable one of another package stays,
    // so that the compiler checks it and does not call its imports unused.
    let own_code = match kind {
        Kind::Native => quote!(#[cfg(not(target_os = "wasi"))]),
        Kind::Patchable(_) => Tokens::new(),
    };
    let compiled = stub(direct);
    // Every package tells the names of all, for the command to find.
    let listed = match kind {
        Kind::Native => Tokens::new(),
        Kind::Patchable(name) => {
            let line = format!("{name}\n");
            let line = syn::LitByteStr::new(line.as_bytes(), name_span);
            let length = line.value().len();
            quote! {
                #[cfg(target_os = "wasi")]
                const _: () = {
                    #[used]
                    #[unsafe(link_section = "uxide_packages")]
                    static NAME: [u8; #length] = *#line;
                };
            }
        }
    };
    Ok(quote! {
        #properties

        #own_code
        #[::uxide::component(compiled)]
        #[allow(dead_code)]
        #function

        // Makes Cargo compile it again for a package with another name.
        const _: ::core::option::Option<&str> = ::core::option_env!("UXIDE_PACKAGE");
        #listed

        ::uxide::patched! {
            package { #in_package }
            app {
                #in_base

                const _: () = {
                    static ENTRY: ::uxide::patches::Entry = ::uxide::patches::Entry::new(
                        #text, #group, #shape, |__given| { #take ::uxide::IntoView::into_view(#called) },
                    );
                    extern "C" fn register() { ENTRY.register(); }
                    // Runs before `main`, so that the app knows its components when it loads a
                    // package.
                    #[used]
                    #[cfg_attr(target_vendor = "apple", unsafe(link_section = "__DATA,__mod_init_func"))]
                    #[cfg_attr(any(target_os = "android", target_os = "linux"), unsafe(link_section = ".init_array"))]
                    #[cfg_attr(windows, unsafe(link_section = ".CRT$XCU"))]
                    static START: extern "C" fn() = register;
                };
            }
            alone { #compiled }
        }
    })
}
