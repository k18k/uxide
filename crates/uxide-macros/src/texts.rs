//! `t!`: texts in several languages, checked while the app is compiled.

use std::collections::BTreeMap;
use std::path::Path;

use proc_macro2::{Ident, Span, TokenStream};
use quote::{format_ident, quote};
use syn::parse::{Parse, ParseStream};
use syn::{Expr, LitStr, Token};

/// `t!("cart.items", count: items.get(), name: name)`
pub struct Call {
    pub key: LitStr,
    pub values: Vec<(Ident, Expr)>,
}

impl Parse for Call {
    fn parse(input: ParseStream) -> syn::Result<Call> {
        let key = input.parse()?;
        let mut values = Vec::new();
        while input.parse::<Option<Token![,]>>()?.is_some() && !input.is_empty() {
            let name: Ident = input.parse()?;
            // `name` alone is `name: name`.
            let value =
                if input.parse::<Option<Token![:]>>()?.is_some() { input.parse()? } else { syn::parse_quote!(#name) };
            values.push((name, value));
        }
        if !input.is_empty() {
            return Err(input.error("expected `name: value`, like `t!(\"cart.items\", count: 3)`"));
        }
        Ok(Call { key, values })
    }
}

impl Call {
    /// The variables that the values begin with, for a closure that needs its
    /// own copies.
    pub fn variables(&self) -> Vec<Ident> {
        fn first(value: &Expr) -> Option<Ident> {
            match value {
                Expr::Path(path) => path.path.get_ident().cloned(),
                Expr::MethodCall(call) => first(&call.receiver),
                Expr::Field(field) => first(&field.base),
                Expr::Reference(reference) => first(&reference.expr),
                Expr::Paren(paren) => first(&paren.expr),
                Expr::Unary(unary) => first(&unary.expr),
                _ => None,
            }
        }
        let mut found: Vec<Ident> = Vec::new();
        for variable in self.values.iter().filter_map(|(_, value)| first(value)) {
            if !found.contains(&variable) {
                found.push(variable);
            }
        }
        found
    }
}

/// The forms of a plural in the order of the enum `Plural`.
const FORMS: [&str; 6] = ["zero", "one", "two", "few", "many", "other"];

/// The forms that whole numbers have in a language, after the rules of Unicode.
/// `uxide::Plural::of` tells them apart.
fn forms(language: &str) -> &'static [&'static str] {
    match language.split(['-', '_']).next().unwrap_or(language) {
        "ar" => &FORMS,
        "be" | "pl" | "ru" | "uk" => &["one", "few", "many"],
        "bs" | "cs" | "hr" | "lt" | "ro" | "sk" | "sr" => &["one", "few", "other"],
        "he" => &["one", "two", "other"],
        "id" | "ja" | "ko" | "ms" | "th" | "vi" | "zh" => &["other"],
        "lv" => &["zero", "one", "other"],
        "sl" => &["one", "two", "few", "other"],
        _ => &["one", "other"],
    }
}

type Texts = BTreeMap<String, String>;

/// Reads the part of TOML that texts need: sections, and keys with a text.
fn read(source: &str) -> Result<Texts, String> {
    let mut texts = Texts::new();
    let mut section = String::new();
    for (number, line) in source.lines().enumerate() {
        let line = line.trim();
        let wrong = |problem: &str| Err(format!("line {}: {problem}", number + 1));
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[') {
            let Some((name, _)) = name.split_once(']') else { return wrong("a section ends with `]`") };
            section = format!("{}.", name.trim());
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { return wrong("expected `key = \"text\"`") };
        let key = format!("{section}{}", key.trim().replace(['"', ' '], ""));
        let value = value.trim();
        if value.starts_with("\"\"\"") || value.starts_with("'''") {
            return wrong("write a text on one line, with `\\n` for a new one");
        }
        let text = match value.chars().next() {
            Some('\'') => value[1..].split_once('\'').map(|(text, _)| text.to_string()),
            Some('"') => quoted(&value[1..]),
            _ => return wrong("a text stands in quotes; plural forms are keys of their own, like `items.one`"),
        };
        let Some(text) = text else { return wrong("the text does not end") };
        if texts.insert(key.clone(), text).is_some() {
            return wrong(&format!("`{key}` is there twice"));
        }
    }
    Ok(texts)
}

/// The text up to the closing quote.
fn quoted(rest: &str) -> Option<String> {
    let mut text = String::new();
    let mut letters = rest.chars();
    loop {
        match letters.next()? {
            '"' => return Some(text),
            '\\' => match letters.next()? {
                'n' => text.push('\n'),
                't' => text.push('\t'),
                'u' => {
                    let code: String = letters.by_ref().take(4).collect();
                    text.push(u32::from_str_radix(&code, 16).ok().and_then(char::from_u32)?);
                }
                other => text.push(other),
            },
            letter => text.push(letter),
        }
    }
}

/// The names in `{…}` of a text.
fn names(text: &str) -> Vec<String> {
    let text = text.replace("{{", "").replace("}}", "");
    let parts =
        text.split('{').skip(1).map(|part| part.split(['}', ':']).next().unwrap_or_default().trim().to_string());
    parts.collect()
}

/// A message in one language: one text, or one for each plural form.
enum Message<'a> {
    Plain(&'a str),
    Plural(Vec<(&'static str, &'a str)>),
}

impl<'a> Message<'a> {
    fn find(texts: &'a Texts, key: &str) -> Option<Message<'a>> {
        if let Some(text) = texts.get(key) {
            return Some(Message::Plain(text));
        }
        let form = |form: &&'static str| texts.get(&format!("{key}.{form}")).map(|text| (*form, text.as_str()));
        let found: Vec<_> = FORMS.iter().filter_map(form).collect();
        (!found.is_empty()).then_some(Message::Plural(found))
    }

    fn texts(&self) -> Vec<&'a str> {
        match self {
            Message::Plain(text) => vec![text],
            Message::Plural(forms) => forms.iter().map(|(_, text)| *text).collect(),
        }
    }
}

/// How different two keys are, for a hint.
fn distance(one: &str, other: &str) -> usize {
    let other: Vec<char> = other.chars().collect();
    let mut row: Vec<usize> = (0..=other.len()).collect();
    for (line, letter) in one.chars().enumerate() {
        let mut before = row[0];
        row[0] = line + 1;
        for (column, own) in other.iter().enumerate() {
            let changed = before + usize::from(*own != letter);
            before = row[column + 1];
            row[column + 1] = changed.min(before + 1).min(row[column] + 1);
        }
    }
    row[other.len()]
}

pub fn expand(call: &Call, folder: &Path, languages: &[String]) -> syn::Result<TokenStream> {
    let key = call.key.value();
    let fail = |message: String| Err(syn::Error::new(call.key.span(), message));
    if languages.is_empty() {
        return fail("`t!` needs to know the languages: add `languages = [\"en\"]` under [app] in uxide.toml".into());
    }
    let mut files = Vec::new();
    for language in languages {
        let path = folder.join("texts").join(format!("{language}.toml"));
        let Ok(source) = std::fs::read_to_string(&path) else {
            return fail(format!("there is no texts/{language}.toml with the texts for `{language}`"));
        };
        match read(&source) {
            Ok(texts) => files.push((language, path.to_string_lossy().into_owned(), texts)),
            Err(problem) => return fail(format!("texts/{language}.toml, {problem}")),
        }
    }

    let mut arms = Vec::new();
    let mut used: Vec<String> = Vec::new();
    for (position, (language, _, texts)) in files.iter().enumerate() {
        let Some(message) = Message::find(texts, &key) else {
            let close = |known: &&String| distance(known, &key) <= 1 + key.len() / 5;
            let hint = texts.keys().filter(close).min_by_key(|known| distance(known, &key));
            let hint = hint.map(|hint| format!(". Did you mean `{hint}`?")).unwrap_or_default();
            return fail(format!("texts/{language}.toml has no `{key}`{hint}"));
        };
        for name in message.texts().into_iter().flat_map(names) {
            if !call.values.iter().any(|(own, _)| *own == name) {
                return fail(format!("the text in texts/{language}.toml needs `{name}`: `t!(\"{key}\", {name}: …)`"));
            }
            used.push(name);
        }
        let write = |text: &str| {
            let mut given: Vec<String> = names(text);
            given.sort();
            given.dedup();
            let given = given.iter().map(|name| Ident::new(name, Span::call_site()));
            let values = given.clone().map(|name| format_ident!("__{name}"));
            quote!(::std::format!(#text, #(#given = #values),*))
        };
        let value = match &message {
            Message::Plain(text) => write(text),
            Message::Plural(found) => {
                if !call.values.iter().any(|(name, _)| name == "count") {
                    return fail(format!("`{key}` has plural forms, so it needs a number: `t!(\"{key}\", count: …)`"));
                }
                used.push("count".into());
                let missing: Vec<_> =
                    forms(language).iter().filter(|form| !found.iter().any(|(own, _)| own == *form)).collect();
                if !missing.is_empty() {
                    let missing =
                        missing.iter().map(|form| format!("`{key}.{form}`")).collect::<Vec<_>>().join(" and ");
                    return fail(format!("texts/{language}.toml needs {missing} too"));
                }
                // Forms that whole numbers do not have are for the rest.
                let last = found.last().map(|(_, text)| write(text));
                let found = found.iter().map(|(form, text)| {
                    let mut name = (*form).to_string();
                    name[..1].make_ascii_uppercase();
                    let (form, text) = (Ident::new(&name, Span::call_site()), write(text));
                    quote!(::uxide::Plural::#form => #text)
                });
                quote! {
                    #[allow(unreachable_patterns)]
                    match ::uxide::Plural::of(#language, *__count) {
                        #(#found,)*
                        _ => #last,
                    }
                }
            }
        };
        let position = if position + 1 == files.len() { quote!(_) } else { quote!(#position) };
        arms.push(quote!(#position => { #value }));
    }
    if let Some((name, _)) = call.values.iter().find(|(name, _)| !used.contains(&name.to_string())) {
        return Err(syn::Error::new(name.span(), format!("no text of `{key}` has `{{{name}}}`")));
    }
    let paths = files.iter().map(|(_, path, _)| path);
    let names = call.values.iter().map(|(name, _)| format_ident!("__{name}"));
    let values = call.values.iter().map(|(_, value)| value);
    Ok(quote! {{
        // The app is built again when a text changes.
        #(const _: &[u8] = ::core::include_bytes!(#paths);)*
        #(let #names = &#values;)*
        match ::uxide::chosen_language(&[#(#languages),*]) {
            #(#arms)*
        }
    }})
}

/// For `ux!`: the arguments of `t!` inside an element.
pub fn parse(tokens: TokenStream) -> syn::Result<Call> {
    syn::parse2(tokens)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(files: &[(&str, &str)], call: &str) -> Result<String, String> {
        let folder =
            std::env::temp_dir().join(format!("uxide-texts-{}-{}", std::process::id(), call.len() * 31 + files.len()));
        std::fs::create_dir_all(folder.join("texts")).unwrap();
        for (language, source) in files {
            std::fs::write(folder.join(format!("texts/{language}.toml")), source).unwrap();
        }
        let languages: Vec<String> = files.iter().map(|(language, _)| language.to_string()).collect();
        let call = syn::parse_str(call).unwrap();
        let result =
            expand(&call, &folder, &languages).map(|tokens| tokens.to_string()).map_err(|error| error.to_string());
        std::fs::remove_dir_all(folder).unwrap();
        result
    }

    #[test]
    fn a_forgotten_translation_stops_the_build() {
        let english =
            "hello = \"Hello, {name}!\"\n[cart]\nitems.one = \"{count} item\" # one\nitems.other = \"{count} items\"";
        let polish = "hello = 'Cześć, {name}!'";
        assert!(message(&[("en", english), ("pl", polish)], r#""hello", name: "Ada""#).unwrap().contains("Cześć"));
        let forgotten = message(&[("en", english), ("pl", polish)], r#""cart.items", count: 3"#).unwrap_err();
        assert_eq!(forgotten, "texts/pl.toml has no `cart.items`");
        assert!(message(&[("en", english)], r#""helo", name: 1"#).unwrap_err().contains("Did you mean `hello`?"));
        assert!(message(&[("en", english)], r#""hello""#).unwrap_err().contains("needs `name`"));
        assert!(message(&[("en", english)], r#""hello", name: 1, age: 2"#).unwrap_err().contains("has `{age}`"));
        assert!(message(&[("en", english)], r#""cart.items""#).unwrap_err().contains("needs `count`"));
    }

    #[test]
    fn each_language_needs_its_own_plural_forms() {
        let two = "items.one = \"{count} faktura\"\nitems.few = \"{count} faktury\"";
        assert_eq!(
            message(&[("pl", two)], r#""items", count: 3"#).unwrap_err(),
            "texts/pl.toml needs `items.many` too"
        );
        let all = format!("{two}\nitems.many = \"{{count}} faktur\"");
        assert!(message(&[("pl", &all)], r#""items", count: 3"#).is_ok());
    }

    #[test]
    fn a_file_with_a_mistake_names_the_line() {
        assert_eq!(read("a = \"x\"\nb = 3").unwrap_err().split(':').next(), Some("line 2"));
        assert_eq!(read(r#"a = "say \"hi\"\n" # note"#).unwrap()["a"], "say \"hi\"\n");
        assert!(read("a = \"x").is_err() && read("a = \"x\"\na = \"y\"").is_err());
    }
}
