//! `#[rpc::query]` and what belongs to it: a procedure is one `async fn`, and an app gets only the
//! call of it. What is for the server goes through `__on_server!`, because the crate of an app does
//! not know the name of the switches for apps.

use proc_macro2::TokenStream;
use quote::{format_ident, quote, quote_spanned};
use syn::ext::IdentExt;
use syn::parse::{Parse, ParseStream};
use syn::spanned::Spanned;
use syn::{
    Attribute, Data, DeriveInput, Error, Expr, FnArg, Ident, Item, ItemFn, Pat, Path, ReturnType, Token, Type, braced,
};

/// Only in a build of the server, and in tests.
fn on_server(tokens: &TokenStream) -> TokenStream {
    quote!(::uxide::__on_server! { #tokens })
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Query,
    Mutation,
    Subscription,
}

/// `max_rules = 5000, max_body = 10 << 20, time_limit = Duration::from_secs(60)`.
#[derive(Default)]
pub struct Limits {
    max_body: Option<Expr>,
    time_limit: Option<Expr>,
    max_rules: Option<Expr>,
}

impl Parse for Limits {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let mut limits = Limits::default();
        while !input.is_empty() {
            let name = input.call(Ident::parse_any)?;
            let place = match name.to_string().as_str() {
                "max_body" => &mut limits.max_body,
                "time_limit" => &mut limits.time_limit,
                "max_rules" => &mut limits.max_rules,
                _ => {
                    let message = "a procedure takes `max_body = 10 << 20`, `time_limit = Duration::from_secs(60)` \
                                   and `max_rules = 5000`";
                    return Err(Error::new(name.span(), message));
                }
            };
            input.parse::<Token![=]>()?;
            *place = Some(input.parse()?);
            if !input.is_empty() {
                input.parse::<Token![,]>()?;
            }
        }
        Ok(limits)
    }
}

/// Whether a type can be on both sides: nothing borrowed, and nothing without a name.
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
    Err(Error::new_spanned(own, format!("this travels between the app and the server: write {instead}")))
}

fn is_about(attribute: &Attribute, names: &[&str]) -> bool {
    names.iter().any(|name| attribute.path().is_ident(name))
}

pub fn procedure(kind: Kind, limits: Limits, function: ItemFn) -> syn::Result<TokenStream> {
    let ItemFn { attrs, vis, sig, block, .. } = function;
    if sig.asyncness.is_none() {
        return Err(Error::new_spanned(sig.fn_token, "a procedure is an `async fn`"));
    }
    if !sig.generics.params.is_empty() {
        return Err(Error::new_spanned(&sig.generics, "a procedure has no generics: app and server need one type"));
    }
    let ReturnType::Type(_, returned) = &sig.output else {
        return Err(Error::new_spanned(
            &sig.ident,
            "a procedure returns an `rpc::Result<…>`: `rpc::Result<()>` for nothing",
        ));
    };

    let mut inputs = sig.inputs.iter();
    let context = match inputs.next() {
        Some(FnArg::Typed(context)) => &*context.ty,
        Some(FnArg::Receiver(own)) => return Err(Error::new_spanned(own, "a procedure has no `self`")),
        None => {
            let message = "the first argument is the context, like `app: App`: it says who may call this";
            return Err(Error::new_spanned(&sig.ident, message));
        }
    };
    if matches!(context, Type::Reference(_) | Type::ImplTrait(_)) {
        return Err(Error::new_spanned(context, "a procedure gets its context as a value, like `app: App`"));
    }
    let (mut names, mut types) = (Vec::new(), Vec::new());
    for input in inputs {
        match input {
            FnArg::Typed(input) => match &*input.pat {
                Pat::Ident(name) if name.by_ref.is_none() && name.subpat.is_none() => {
                    owned(&input.ty)?;
                    names.push(name.ident.clone());
                    types.push((*input.ty).clone());
                }
                other => return Err(Error::new_spanned(other, "expected a plain name, like `id: u32`")),
            },
            FnArg::Receiver(own) => return Err(Error::new_spanned(own, "a procedure has no `self`")),
        }
    }

    let name = &sig.ident;
    let texts: Vec<String> = names.iter().map(|name| name.unraw().to_string()).collect();
    let rpc = quote!(::uxide::rpc);
    let result = quote_spanned!(returned.span()=> <#returned as #rpc::Returned>);
    let (kind, output, finish) = match kind {
        Kind::Query => (quote!(Query), quote!(#result::Output), quote!(plain)),
        Kind::Mutation => (quote!(Mutation), quote!(#result::Output), quote!(plain)),
        Kind::Subscription => {
            let message = quote_spanned!(returned.span()=> <#result::Output as #rpc::Messages>::Message);
            (quote!(Subscription), message, quote!(fed))
        }
    };

    // What says something about the function that the app calls, and what about the body.
    let outside = attrs.iter().filter(|own| is_about(own, &["doc", "cfg", "allow", "expect", "deprecated"]));
    let inside = attrs.iter().filter(|own| !is_about(own, &["doc", "cfg", "deprecated"]));
    let max_body = limits.max_body.map(|most| quote!(limits.max_body = ::core::option::Option::Some(#most);));
    let time_limit = limits.time_limit.map(|time| quote!(limits.time_limit = ::core::option::Option::Some(#time);));
    let max_rules = limits.max_rules.map(|most| quote!(limits.max_rules = ::core::option::Option::Some(#most);));
    let values: Vec<Ident> = (0..names.len()).map(|index| format_ident!("__input_{index}")).collect();
    // At the type of the argument, for the error when a rule in it needs what this procedure has not.
    let asked = types.iter().map(|own| quote_spanned!(own.span()=> #rpc::uxv::made::asked::<#context, #own>();));
    let ask = (!types.is_empty()).then(|| {
        quote! {
            let __root = __given.root();
        }
    });
    let run = (!types.is_empty()).then(|| {
        quote! {
            let mut __rules = #rpc::Rules::new(&*__root, (&&#rpc::Shared(&__context)).shared(), <#name as #rpc::Serve>::limits());
            #(__rules.add(#texts, &#values);)*
            if let ::core::option::Option::Some(wrong) = __rules.run().await? {
                return ::core::result::Result::Ok(wrong);
            }
        }
    });
    let served = on_server(&quote! {
        const _: () = {
            #[allow(dead_code)]
            fn asked() {
                #(#asked)*
            }
        };

        impl #rpc::Serve for #name {
            type Context = #context;

            #[allow(unused_mut)]
            fn limits() -> #rpc::Limits {
                let mut limits = #rpc::Limits::default();
                #max_body
                #time_limit
                #max_rules
                limits
            }

            fn serve(__context: #context, mut __given: #rpc::Given) -> #rpc::Working<'static, #rpc::Finished> {
                #(#inside)*
                #sig #block

                ::std::boxed::Box::pin(async move {
                    #[allow(unused_imports)]
                    use #rpc::{IsNotShared as _, IsShared as _};
                    #ask
                    #(let #values = __given.read::<#types>(#texts);)*
                    let __all = (|| ::core::option::Option::Some((#(#values?,)*)))();
                    let (#(#values,)*) = match __given.end(__all) {
                        ::core::result::Result::Ok(all) => all,
                        ::core::result::Result::Err(wrong) => return ::core::result::Result::Ok(wrong),
                    };
                    #run
                    #rpc::#finish(#name(__context, #(#values),*).await)
                })
            }
        }
    });
    Ok(quote! {
        #(#outside)*
        #[allow(clippy::too_many_arguments)]
        #vis fn #name(#(#names: #types),*) -> #rpc::Call<#name> {
            #rpc::Call::new(::std::vec![#((#texts, #rpc::value::<#types>(&#names))),*])
        }

        #[doc(hidden)]
        #[allow(non_camel_case_types, dead_code)]
        #vis struct #name {}

        impl #rpc::Procedure for #name {
            type Input = (#(#types,)*);
            type Output = #output;
            type Error = #result::Error;
            type Kind = #rpc::kind::#kind;
        }

        #served
    })
}

/// `Session` of `rpc::Result<Session>` or `rpc::Next<Session>`, as it is written. The compiler could
/// say it too, but not in the head of an `impl` in another crate.
fn inside<'a>(own: &'a Type, name: &str) -> Option<&'a Type> {
    let Type::Path(path) = own else { return None };
    let last = path.path.segments.last().filter(|last| last.ident == name)?;
    let syn::PathArguments::AngleBracketed(all) = &last.arguments else { return None };
    all.args.iter().find_map(|argument| match argument {
        syn::GenericArgument::Type(own) => Some(own),
        _ => None,
    })
}

pub fn middleware(function: &ItemFn) -> syn::Result<TokenStream> {
    let sig = &function.sig;
    if sig.asyncness.is_none() {
        return Err(Error::new_spanned(sig.fn_token, "a middleware is an `async fn`"));
    }
    if !sig.generics.params.is_empty() {
        return Err(Error::new_spanned(&sig.generics, "a middleware has no generics: it makes one type of context"));
    }
    let ReturnType::Type(_, returned) = &sig.output else {
        return Err(Error::new_spanned(
            &sig.ident,
            "a middleware returns the context it makes: `rpc::Result<Session>`",
        ));
    };
    let mut inputs = Vec::new();
    for input in &sig.inputs {
        match input {
            FnArg::Typed(input) => inputs.push(&*input.ty),
            FnArg::Receiver(own) => return Err(Error::new_spanned(own, "a middleware has no `self`")),
        }
    }
    let Some((parent, rest)) = inputs.split_first() else {
        let message = "the first argument is the context that this one is made of, like `app: App`";
        return Err(Error::new_spanned(&sig.ident, message));
    };
    if matches!(parent, Type::Reference(_) | Type::ImplTrait(_)) {
        return Err(Error::new_spanned(parent, "a middleware gets its context as a value, like `app: App`"));
    }
    let next = match rest {
        [] | [Type::Reference(_)] => None,
        [Type::Reference(_), next] if inside(next, "Next").is_some() => inside(next, "Next"),
        _ => {
            let message = "after the context a middleware takes `request: &rpc::Request`, and then \
                           `next: rpc::Next<Session>` if it wants to see the answer too";
            return Err(Error::new_spanned(&sig.inputs, message));
        }
    };

    let (name, rpc) = (&sig.ident, quote!(::uxide::rpc));
    let request = (!rest.is_empty()).then(|| quote!(&__request));
    let (made, run) = match next {
        Some(made) => (made, quote!(#rpc::passed(#name(__parent, #request, #rpc::Next::new(__end)).await))),
        None => {
            let message = "write the context that this makes: `rpc::Result<Session>`";
            let made = inside(returned, "Result").ok_or_else(|| Error::new_spanned(returned, message))?;
            (made, quote!(#rpc::made::<#made>(#name(__parent, #request).await, __end).await))
        }
    };
    Ok(on_server(&quote! {
        #function

        impl #rpc::uxv::made::Gives<#made> for #made {}
        impl #rpc::uxv::made::Gives<<#parent as #rpc::Context>::Root> for #made {}

        impl #rpc::Context for #made {
            type Root = <#parent as #rpc::Context>::Root;

            fn pass(
                __root: Self::Root,
                __request: ::std::sync::Arc<#rpc::Request>,
                __end: #rpc::End<Self>,
            ) -> #rpc::Working<'static, #rpc::Response> {
                let __before = __request.clone();
                <#parent as #rpc::Context>::pass(__root, __before, ::std::boxed::Box::new(move |__parent| {
                    ::std::boxed::Box::pin(async move { #run })
                }))
            }
        }
    }))
}

pub fn root(item: &Item) -> syn::Result<TokenStream> {
    let (name, generics) = match item {
        Item::Struct(own) => (&own.ident, &own.generics),
        Item::Enum(own) => (&own.ident, &own.generics),
        other => {
            return Err(Error::new_spanned(
                other,
                "`#[rpc::root]` stands at the struct that every request begins with",
            ));
        }
    };
    if !generics.params.is_empty() {
        return Err(Error::new_spanned(generics, "the root has no generics: there is one for the whole server"));
    }
    let rpc = quote!(::uxide::rpc);
    // At the name, for the error when it has no `Clone`.
    let root = quote_spanned!(name.span()=> type Root = #name;);
    Ok(on_server(&quote! {
        #item

        impl #rpc::uxv::made::Gives<#name> for #name {}

        impl #rpc::Context for #name {
            #root

            fn pass(
                __root: Self::Root,
                _: ::std::sync::Arc<#rpc::Request>,
                __end: #rpc::End<Self>,
            ) -> #rpc::Working<'static, #rpc::Response> {
                __end(__root)
            }
        }
    }))
}

pub fn server(attribute: &TokenStream, item: &TokenStream) -> syn::Result<TokenStream> {
    if !attribute.is_empty() {
        return Err(Error::new_spanned(
            attribute,
            "`#[rpc::server]` takes nothing: what follows is for the server alone",
        ));
    }
    let served = on_server(item);
    let rule = syn::parse2::<ItemFn>(item.clone()).ok().and_then(|function| rule(&function));
    Ok(quote!(#served #rule))
}

/// The type of a reference without a life of its own.
fn referenced(input: &FnArg) -> Option<&Type> {
    let FnArg::Typed(input) = input else { return None };
    match &*input.ty {
        Type::Reference(own) if own.mutability.is_none() && own.lifetime.is_none() => Some(&*own.elem),
        _ => None,
    }
}

fn ends_with(own: &Type, name: &str) -> bool {
    matches!(own, Type::Path(path) if path.path.segments.last().is_some_and(|last| last.ident == name))
}

/// What a rule may answer with, as it is written: `bool`, `Result<()>`, `Result<bool>`.
fn is_verdict(returned: &ReturnType) -> bool {
    let ReturnType::Type(_, own) = returned else { return false };
    let is_unit = |own: &Type| matches!(own, Type::Tuple(tuple) if tuple.elems.is_empty());
    ends_with(own, "bool") || inside(own, "Result").is_some_and(|own| is_unit(own) || ends_with(own, "bool"))
}

/// A type with the name of the function, for `#[uxv(server = name)]`. An app has the type too, since the struct with
/// the rule is in it, but nothing of the function. For a function that cannot be a rule there is none.
fn rule(function: &ItemFn) -> Option<TokenStream> {
    let sig = &function.sig;
    let inputs: Vec<&Type> = sig.inputs.iter().map(referenced).collect::<Option<_>>()?;
    let [value, others @ .., context] = &inputs[..] else { return None };
    let is_rule = sig.asyncness.is_some() && sig.generics.params.is_empty() && is_verdict(&sig.output);
    // Something from the heap of another, like `&str`, is no context.
    if !is_rule || !matches!(context, Type::Path(path) if !path.path.is_ident("str")) {
        return None;
    }
    let (name, vis, rpc) = (&sig.ident, &function.vis, quote!(::uxide::rpc));
    let made = quote!(#rpc::uxv::made);
    let conditions: Vec<&Attribute> = function.attrs.iter().filter(|own| is_about(own, &["cfg"])).collect();
    // How many of them are fields that the rule names, only the struct says.
    let ways = (0..=others.len()).filter_map(|count| {
        let (fields, rest) = others.split_at(count);
        let (whole, place) = match rest {
            [] => (None, false),
            [own] if ends_with(own, "Place") => (None, true),
            [own] => (Some(*own), false),
            [own, place] if ends_with(place, "Place") => (Some(*own), true),
            _ => return None,
        };
        let types: Vec<Ident> = (0..count).map(|at| format_ident!("__F{at}")).collect();
        let hows: Vec<Ident> = (0..count).map(|at| format_ident!("__H{at}")).collect();
        let given: Vec<Ident> = (0..count).map(|at| format_ident!("__field_{at}")).collect();
        let free = whole.is_none().then(|| quote!(__W: 'a,));
        let of = whole.map_or_else(|| quote!(__W), |own| quote!(#own));
        let needs = whole.is_some();
        let take = whole.map(|_| quote!(let __whole = __whole?;));
        let pass = whole.map(|_| quote!(__whole,));
        let place = place.then(|| quote!(&__place,));
        Some(quote! {
            #(#conditions)*
            impl<'a, __V, #free #(#types,)* __H, #(#hows),*>
                #made::ServerRule<'a, __V, (#(&'a #types,)*), #of, (__H, #(#hows,)*)> for #name
            where
                __V: #made::Reach<#value, __H>,
                #(#types: #made::Reach<#fields, #hows>,)*
            {
                const NEEDS_WHOLE: bool = #needs;

                #[allow(unused_variables)]
                fn start(
                    __value: &'a __V,
                    (#(#given,)*): (#(&'a #types,)*),
                    __whole: ::core::option::Option<&'a #of>,
                    __place: #rpc::uxv::Place,
                    __contexts: #made::Contexts<'a>,
                ) -> ::core::option::Option<#made::Work<'a>> {
                    let __value = #made::Reach::<#value, __H>::reach(__value)?;
                    #(let #given = #made::Reach::<#fields, #hows>::reach(#given)?;)*
                    #take
                    let __context: &'a #context = __contexts.find();
                    ::core::option::Option::Some(::std::boxed::Box::pin(async move {
                        #[allow(unused_imports)]
                        use #rpc::{SaysText as _, SaysOwn as _, SaysFailed as _};
                        let __said = #name(__value, #(#given,)* #pass #place __context).await;
                        (&&&#rpc::Said(::core::cell::Cell::new(::core::option::Option::Some(__said)))).verdict()
                    }))
                }
            }
        })
    });
    let served = on_server(&quote! {
        #(#conditions)*
        impl #made::OnServer for #name {
            type Context = #context;
        }

        // The compiler calls a function unused if only a type that nobody makes calls it.
        #(#conditions)*
        const _: #name = #name {};
        #(#ways)*
    });
    Some(quote! {
        #(#conditions)*
        #[doc(hidden)]
        #[allow(non_camel_case_types, dead_code)]
        #vis struct #name {}

        #served

        ::uxide::__in_app! {
            #(#conditions)*
            impl #made::OnServer for #name {
                type Context = ();
            }

            #(#conditions)*
            impl<'a, V, Others, W> #made::ServerRule<'a, V, Others, W, ()> for #name {
                const NEEDS_WHOLE: bool = false;

                fn start(
                    _: &'a V,
                    _: Others,
                    _: ::core::option::Option<&'a W>,
                    _: #rpc::uxv::Place,
                    _: #made::Contexts<'a>,
                ) -> ::core::option::Option<#made::Work<'a>> {
                    ::core::option::Option::None
                }
            }
        }
    })
}

/// A procedure, or a router with more of them.
enum Entry {
    Procedure(Ident),
    Router(Ident, Vec<Entry>),
}

pub struct Router(Vec<Entry>);

fn entries(input: ParseStream) -> syn::Result<Vec<Entry>> {
    let mut found: Vec<Entry> = Vec::new();
    while !input.is_empty() {
        let name = input.call(Ident::parse_any)?;
        if !name.unraw().to_string().is_ascii() {
            return Err(Error::new(name.span(), "this name is a part of an address: write it in ASCII"));
        }
        let is_there = found.iter().any(|(Entry::Procedure(own) | Entry::Router(own, _))| *own == name);
        if is_there {
            return Err(Error::new(name.span(), format!("`{name}` is in this router twice")));
        }
        if input.peek(Token![:]) && !input.peek(Token![::]) {
            input.parse::<Token![:]>()?;
            if !input.peek(syn::token::Brace) {
                return Err(input.error("a router has its procedures in braces: `todos: { list, add }`"));
            }
            let content;
            braced!(content in input);
            found.push(Entry::Router(name, entries(&content)?));
        } else {
            found.push(Entry::Procedure(name));
        }
        if !input.is_empty() {
            if !input.peek(Token![,]) {
                return Err(input.error("expected `,`: a router holds names, like `todos: { list, add }`"));
            }
            input.parse::<Token![,]>()?;
        }
    }
    Ok(found)
}

impl Parse for Router {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        entries(input).map(Router)
    }
}

/// Every procedure with the way to it.
fn collect(entries: &[Entry], way: &[Ident], found: &mut Vec<(Path, String)>) {
    for entry in entries {
        let (Entry::Procedure(name) | Entry::Router(name, _)) = entry;
        let way: Vec<Ident> = way.iter().chain([name]).cloned().collect();
        match entry {
            Entry::Router(_, entries) => collect(entries, &way, found),
            Entry::Procedure(_) => {
                let address = way.iter().map(|part| part.unraw().to_string()).collect::<Vec<_>>().join(".");
                found.push((syn::parse_quote!(#(#way)::*), address));
            }
        }
    }
}

pub fn router(router: &Router) -> syn::Result<TokenStream> {
    let mut found = Vec::new();
    collect(&router.0, &[], &mut found);
    let Some((first, _)) = found.first() else {
        let message = "a router needs a procedure: `rpc::router! { todos: { list, add } }`";
        return Err(Error::new(proc_macro2::Span::call_site(), message));
    };
    let rpc = quote!(::uxide::rpc);
    let mounted = found.iter().map(|(path, address)| {
        quote_spanned!(path.span()=> impl #rpc::Mounted for #path { const NAME: &'static str = #address; })
    });
    let added = found.iter().map(|(path, _)| quote_spanned!(path.span()=> .with::<#path>(&context)));
    let served = on_server(&quote! {
        /// The server's side of every procedure in the router, to run or to test.
        pub fn router(context: #rpc::RootOf<#first>) -> #rpc::Service {
            #rpc::Service::empty() #(#added)*
        }
    });
    Ok(quote!(#(#mounted)* #served))
}

pub fn error(input: &DeriveInput) -> syn::Result<TokenStream> {
    if !input.generics.params.is_empty() {
        return Err(Error::new_spanned(&input.generics, "the error of a procedure has no generics"));
    }
    if matches!(input.data, Data::Union(_)) {
        return Err(Error::new_spanned(&input.ident, "the error of a procedure is an enum or a struct"));
    }
    let (name, rpc) = (&input.ident, quote!(::uxide::rpc));
    Ok(quote! {
        impl #rpc::OwnError for #name {
            fn text(&self) -> ::core::option::Option<::std::string::String> {
                #[allow(unused_imports)]
                use #rpc::{HasNoText as _, HasText as _};
                #[allow(clippy::needless_borrow)]
                (&&#rpc::Text(self)).text()
            }
        }

        impl ::core::convert::From<#name> for #rpc::Error<#name> {
            fn from(error: #name) -> Self {
                #rpc::Error::own(error)
            }
        }
    })
}

pub fn takes_nothing(attribute: &TokenStream, name: &str) -> syn::Result<()> {
    if attribute.is_empty() {
        return Ok(());
    }
    Err(Error::new_spanned(attribute, format!("`#[rpc::{name}]` takes nothing")))
}
