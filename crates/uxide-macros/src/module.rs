//! `#[native_module]`.

use proc_macro2::TokenStream;
use quote::quote;

use crate::targets::{self, InRust};
use syn::parse::{Parse, ParseStream};
use syn::spanned::Spanned;
use syn::{
    Error, FnArg, GenericArgument, Ident, ItemTrait, LitStr, Pat, PathArguments, ReturnType, Token, TraitItem, Type,
};

/// `ios, android = "com.example.Printer", web`
pub struct Platforms {
    ios: Option<Name>,
    android: Option<Name>,
    web: Option<Name>,
    /// The Swift class, as on iOS: the Mac runs the same Swift.
    mac: Option<Name>,
    /// The targets with a half in Rust, and the module with its functions: the file in the folder
    /// `gtk` or `windows` unless given.
    in_rust: Vec<(InRust, Option<syn::Path>)>,
}

/// What the module is called on a platform, if not like the trait.
type Name = Option<String>;

impl Parse for Platforms {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let mut platforms = Platforms { ios: None, android: None, web: None, mac: None, in_rust: Vec::new() };
        while !input.is_empty() {
            let platform: Ident = input.parse()?;
            if let Some(target) = InRust::ALL.into_iter().find(|target| platform == target.name()) {
                // Uxide itself says where its functions are: `gtk = gtk`.
                let path = input.parse::<Option<Token![=]>>()?.map(|_| input.parse()).transpose()?;
                platforms.in_rust.push((target, path));
                if !input.is_empty() {
                    input.parse::<Token![,]>()?;
                }
                continue;
            }
            let name = match input.parse::<Option<Token![=]>>()? {
                Some(_) => Some(input.parse::<LitStr>()?.value()),
                None => None,
            };
            match platform.to_string().as_str() {
                "ios" => platforms.ios = Some(name),
                "android" => platforms.android = Some(name),
                "web" => platforms.web = Some(name),
                "mac" => platforms.mac = Some(name),
                other => {
                    return Err(Error::new(
                        platform.span(),
                        format!("`{other}` is not `ios`, `android`, `web`, `gtk`, `mac` or `windows`"),
                    ));
                }
            }
            if !input.is_empty() {
                input.parse::<Token![,]>()?;
            }
        }
        if platforms.ios.is_none()
            && platforms.android.is_none()
            && platforms.web.is_none()
            && platforms.in_rust.is_empty()
            && platforms.mac.is_none()
        {
            return Err(input.error("list the platforms this module has code for: `#[native_module(ios, android)]`"));
        }
        Ok(platforms)
    }
}

/// `T` of `Name<T, ...>`, if the type has that name.
fn inside<'a>(kind: &'a Type, name: &str) -> Option<&'a Type> {
    let Type::Path(path) = kind else { return None };
    let last = path.path.segments.last().filter(|last| last.ident == name)?;
    let PathArguments::AngleBracketed(arguments) = &last.arguments else { return None };
    arguments.args.iter().find_map(|argument| match argument {
        GenericArgument::Type(kind) => Some(kind),
        _ => None,
    })
}

pub fn expand(platforms: Platforms, module: ItemTrait) -> syn::Result<TokenStream> {
    let name = &module.ident;
    let visibility = &module.vis;
    let docs = module.attrs.iter().filter(|attribute| attribute.path().is_ident("doc"));
    let module_name = name.to_string();
    let (ios, mac) = (platforms.ios.clone().flatten(), platforms.mac.clone().flatten());
    if ios.is_some() && mac.is_some() && ios != mac {
        let message = "the class has one name on both: the Mac runs the Swift for iOS";
        return Err(Error::new(name.span(), message));
    }
    let swift = ios.or(mac).unwrap_or_else(|| module_name.clone());
    let kotlin = platforms.android.clone().flatten().unwrap_or_else(|| format!("modules.{module_name}"));
    let js = platforms.web.clone().flatten().unwrap_or_else(|| module_name.clone());

    let names = [
        platforms.ios.is_some().then_some("ios"),
        platforms.android.is_some().then_some("android"),
        platforms.web.is_some().then_some("web"),
        platforms.mac.is_some().then_some("mac"),
    ];
    let targets = targets::Targets::new(
        names.into_iter().flatten().chain(platforms.in_rust.iter().map(|(target, _)| target.name())).collect(),
    );
    let phones: Vec<&str> = [("ios", &platforms.ios), ("android", &platforms.android)]
        .into_iter()
        .filter_map(|(phone, name)| name.is_some().then_some(phone))
        .collect();
    let here = targets.choose(&quote!(true), &quote!(false));
    let mut functions = Vec::new();
    for item in &module.items {
        let TraitItem::Fn(function) = item else {
            return Err(Error::new(
                item.span(),
                "a native module holds only functions, like `fn unlock(reason: String) -> bool;`",
            ));
        };
        if let Some(body) = &function.default {
            return Err(Error::new(
                body.span(),
                "the body is written in Swift, Kotlin or JavaScript; say what happens without it where you call it, with `.or(...)`",
            ));
        }
        let signature = &function.sig;
        let (function_name, attributes) = (&signature.ident, &function.attrs);
        let mut parameters = Vec::new();
        let mut arguments = Vec::new();
        let mut values = Vec::new();
        for input in &signature.inputs {
            let argument = match input {
                FnArg::Typed(argument) => argument,
                FnArg::Receiver(receiver) => {
                    return Err(Error::new(receiver.span(), "a function of a native module has no `self`"));
                }
            };
            let Pat::Ident(pattern) = &*argument.pat else {
                return Err(Error::new(argument.pat.span(), "an argument must be a plain name, like `reason: String`"));
            };
            let (argument_name, kind) = (&pattern.ident, &argument.ty);
            // A text can be given as `"..."`, as in `ux!`.
            let text = matches!(&**kind, Type::Path(path) if path.path.is_ident("String"));
            parameters.push(if text {
                quote!(#argument_name: impl ::core::convert::Into<::std::string::String>)
            } else {
                quote!(#argument_name: #kind)
            });
            let value = if text {
                quote!(::core::convert::Into::<::std::string::String>::into(#argument_name))
            } else {
                quote!(#argument_name)
            };
            values.push(value.clone());
            let key = argument_name.to_string();
            arguments.push(quote!(.with(#key, &#value)));
        }

        let nothing: Type = syn::parse_quote!(());
        let answer = match &signature.output {
            ReturnType::Default => &nothing,
            ReturnType::Type(_, kind) => &**kind,
        };
        let decode = |kind: &Type| {
            if inside(kind, "Result").is_some() {
                quote!(::uxide::module::decode_result)
            } else {
                quote!(::uxide::module::decode_value)
            }
        };
        let (kind, returns, decode) = match inside(answer, "Events") {
            Some(value) => (quote!(Events), quote!(::uxide::module::Events<#value, #name>), decode(value)),
            None => (quote!(Call), quote!(::uxide::module::Call<#name, #answer>), decode(answer)),
        };
        // Swift, Kotlin and JavaScript write `pickPhoto` where Rust writes `pick_photo`.
        let native_name = camel_case(&function_name.to_string());
        let target = quote! {
            ::uxide::module::Target {
                module: #module_name,
                swift: #swift,
                kotlin: #kotlin,
                js: #js,
                function: #native_name,
                here: ::uxide::module::is_here(#here, &[#(#phones),*]),
            }
        };
        let mut body = quote! {
            ::uxide::module::#kind::new(#target, ::uxide::module::Arguments::default() #(#arguments)*, #decode)
        };
        for (platform, path) in &platforms.in_rust {
            let own = targets::half_name(*platform, &module_name);
            let half = path.as_ref().map_or_else(|| quote!(#own), |path| quote!(#path));
            let names: Vec<_> = (0..values.len()).map(|position| quote::format_ident!("argument_{position}")).collect();
            let direct = quote! {
                #(let #names = #values;)*
                ::uxide::module::#kind::direct(#target, move |reply| #half::#function_name(#(#names,)* reply))
            };
            body = platform.choose(&direct, &body);
        }
        functions.push(quote! {
            #(#attributes)*
            pub fn #function_name(#(#parameters),*) -> #returns {
                #body
            }
        });
    }

    let works = targets.choose(&quote!(impl ::uxide::module::WorksHere for #name {}), &TokenStream::new());
    let mut halves = TokenStream::new();
    for (target, path) in &platforms.in_rust {
        if path.is_none() {
            halves.extend(targets::native_file(*target, &module_name, name.span())?);
        }
    }
    Ok(quote! {
        #(#docs)*
        #visibility struct #name;

        #works
        #halves

        impl #name {
            #(#functions)*
        }
    })
}

fn camel_case(name: &str) -> String {
    let mut camel = String::new();
    let mut raise = false;
    for letter in name.chars() {
        if letter == '_' {
            raise = true;
        } else if raise {
            camel.extend(letter.to_uppercase());
            raise = false;
        } else {
            camel.push(letter);
        }
    }
    camel
}
