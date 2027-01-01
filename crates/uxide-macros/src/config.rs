//! What the macros need of `uxide.toml`: single values, also those of the
//! variant that is being built. The command reads the file properly and says
//! what is wrong with it; here the rest is passed over.

use std::collections::BTreeMap;

use proc_macro2::TokenStream;
use quote::quote;
use syn::LitStr;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Text(String),
    /// A number or `true`, as it is written.
    Plain(String),
}

impl Value {
    pub fn text(&self) -> &str {
        match self {
            Value::Text(text) | Value::Plain(text) => text,
        }
    }
}

/// The values by their whole name, like `variant.staging.values.server`.
pub struct Config {
    values: BTreeMap<String, Value>,
    variant: Option<String>,
}

/// The variant that `uxide --variant` builds.
pub fn variant() -> Option<String> {
    std::env::var("UXIDE_VARIANT").ok().filter(|name| !name.is_empty())
}

/// Makes cargo build again when another variant is wanted.
pub fn tracked() -> TokenStream {
    quote!(
        const _: ::core::option::Option<&str> = ::core::option_env!("UXIDE_VARIANT");
        const _: ::core::option::Option<&str> = ::core::option_env!("UXIDE_LOCAL");
    )
}

/// `uxide.toml` in this folder, and the one of this computer beside it.
pub fn sources(folder: &std::path::Path) -> Option<(String, String)> {
    let source = std::fs::read_to_string(folder.join("uxide.toml")).ok()?;
    Some((source, std::fs::read_to_string(folder.join("uxide.local.toml")).unwrap_or_default()))
}

impl Config {
    /// What stands in `local` counts as if it stood in `source`.
    pub fn read(source: &str, local: &str, variant: Option<String>) -> Config {
        let mut values = BTreeMap::new();
        for source in [source, local] {
            Self::collect(source, &mut values);
        }
        Config { values, variant }
    }

    fn collect(source: &str, values: &mut BTreeMap<String, Value>) {
        let mut section = String::new();
        let mut rest = source;
        while !rest.is_empty() {
            rest = rest.trim_start();
            if let Some(name) = rest.strip_prefix('[') {
                let end = name.find('\n').unwrap_or(name.len());
                let name_only = name[..end].split(']').next().unwrap_or_default().trim_start_matches('[');
                section = format!("{}.", key(name_only));
                rest = &name[end..];
            } else if rest.starts_with('#') {
                rest = &rest[rest.find('\n').unwrap_or(rest.len())..];
            } else {
                rest = entry(rest, &section, values);
                rest = &rest[rest.find('\n').unwrap_or(rest.len())..];
            }
        }
    }

    /// A value of a section, the variant's own first. A variant writes what
    /// belongs to `[app]` directly under its name.
    pub fn get(&self, section: &str, name: &str) -> Option<&Value> {
        let own = self.variant.as_ref().and_then(|variant| {
            let short = (section == "app").then(|| self.values.get(&format!("variant.{variant}.{name}"))).flatten();
            short.or_else(|| self.values.get(&format!("variant.{variant}.{section}.{name}")))
        });
        // The id of a variant is for every platform, unless it has others too.
        let hidden = name == "id" && section != "app" && self.own_id();
        own.or_else(|| self.values.get(&format!("{section}.{name}")).filter(|_| !hidden))
    }

    fn own_id(&self) -> bool {
        self.variant.as_ref().is_some_and(|variant| self.values.contains_key(&format!("variant.{variant}.id")))
    }
}

/// A name without the spaces and quotes it may have.
fn key(name: &str) -> String {
    name.split('.').map(|part| part.trim().trim_matches(['"', '\''])).collect::<Vec<_>>().join(".")
}

/// Reads `name = value` and returns what follows it.
fn entry<'a>(source: &'a str, section: &str, values: &mut BTreeMap<String, Value>) -> &'a str {
    let Some((name, rest)) = source.split_once('=') else { return "" };
    let name = format!("{section}{}", key(name));
    let rest = rest.trim_start_matches([' ', '\t']);
    for quote in ["\"\"\"", "'''"] {
        if let Some(long) = rest.strip_prefix(quote) {
            // Too long for anything a macro wants.
            return long.split_once(quote).map_or("", |(_, rest)| rest);
        }
    }
    match rest.chars().next() {
        Some(quote @ ('"' | '\'')) => {
            let (text, rest) = string(&rest[1..], quote);
            values.insert(name, Value::Text(text));
            rest
        }
        Some('{') => {
            let mut rest = rest[1..].trim_start();
            while !rest.is_empty() && !rest.starts_with('}') {
                rest = entry(rest, &format!("{name}."), values).trim_start().trim_start_matches(',').trim_start();
            }
            rest.strip_prefix('}').unwrap_or(rest)
        }
        Some('[') => list(&rest[1..]),
        _ => {
            let end = rest.find(['\n', ',', '}', '#']).unwrap_or(rest.len());
            values.insert(name, Value::Plain(rest[..end].trim().to_string()));
            &rest[end..]
        }
    }
}

/// The text up to its quote, and what follows.
fn string(source: &str, quote: char) -> (String, &str) {
    let mut text = String::new();
    let mut letters = source.char_indices();
    while let Some((at, letter)) = letters.next() {
        match letter {
            '\\' if quote == '"' => match letters.next() {
                Some((_, 'n')) => text.push('\n'),
                Some((_, 't')) => text.push('\t'),
                Some((_, 'u')) => {
                    let code: String = letters.by_ref().take(4).map(|(_, digit)| digit).collect();
                    text.extend(u32::from_str_radix(&code, 16).ok().and_then(char::from_u32));
                }
                Some((_, other)) => text.push(other),
                None => {}
            },
            letter if letter == quote => return (text, &source[at + 1..]),
            letter => text.push(letter),
        }
    }
    (text, "")
}

/// Passes over a list, which may hold others.
fn list(source: &str) -> &str {
    let mut rest = source;
    let mut open = 1;
    while let Some(letter) = rest.chars().next() {
        rest = &rest[letter.len_utf8()..];
        match letter {
            '"' | '\'' => rest = string(rest, letter).1,
            '#' => rest = &rest[rest.find('\n').unwrap_or(rest.len())..],
            '[' => open += 1,
            ']' => open -= 1,
            _ => {}
        }
        if open == 0 {
            return rest;
        }
    }
    ""
}

/// `app_value!("server")`
pub fn expand(name: &LitStr, config: &Config) -> syn::Result<TokenStream> {
    let wanted = name.value();
    let fail = |message: String| Err(syn::Error::new(name.span(), message));
    match config.get("values", &wanted) {
        Some(Value::Text(text)) => Ok(quote!(#text)),
        Some(Value::Plain(plain)) => match plain.replace('_', "").parse::<TokenStream>() {
            Ok(value) => Ok(value),
            Err(_) => fail(format!("`{wanted}` in uxide.toml is not a text, a number or `true`")),
        },
        None => {
            let mut others = config.values.keys().filter_map(|key| {
                let (variant, own) = key.strip_prefix("variant.")?.split_once(".values.")?;
                (own == wanted).then_some(variant)
            });
            fail(match others.next() {
                Some(variant) => {
                    format!("only the variant `{variant}` has `{wanted}`: add it under [values] in uxide.toml too")
                }
                None => format!("there is no `{wanted}` under [values] in uxide.toml"),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCE: &str = r##"
[app] # the app
name = "It's # 1" # the name
"id" = 'com.example.shop'
languages = ["en", # the usual one
  "pl"]
build = 12 # grows

[android]
id = "com.example.shop.old"
manifest = """
name = "no"
"""

[values]
server = "https://example.com"
retries = 3

[variant.staging]
id = "com.example.shop.staging"
values = { server = "https://staging.example.com", debug = true }

[variant.dev.values]
server = "http://localhost:8008"
"##;

    fn read(variant: &str) -> Config {
        Config::read(SOURCE, "", (!variant.is_empty()).then(|| variant.to_string()))
    }

    fn text(config: &Config, section: &str, name: &str) -> String {
        config.get(section, name).map(|value| value.text().to_string()).unwrap_or_default()
    }

    #[test]
    fn values_are_found_in_their_section() {
        let config = read("");
        assert_eq!(text(&config, "app", "name"), "It's # 1");
        assert_eq!(text(&config, "app", "id"), "com.example.shop");
        assert_eq!(text(&config, "app", "build"), "12");
        assert_eq!(text(&config, "android", "id"), "com.example.shop.old");
        assert_eq!(text(&config, "values", "server"), "https://example.com");
        assert_eq!(config.get("values", "debug"), None);
    }

    #[test]
    fn a_variant_has_its_own_values_and_the_usual_ones() {
        let staging = read("staging");
        assert_eq!(text(&staging, "app", "id"), "com.example.shop.staging");
        assert_eq!(text(&staging, "app", "name"), "It's # 1");
        assert_eq!(staging.get("android", "id"), None);
        assert_eq!(text(&staging, "values", "server"), "https://staging.example.com");
        assert_eq!(staging.get("values", "debug"), Some(&Value::Plain("true".into())));
        assert_eq!(staging.get("values", "retries"), Some(&Value::Plain("3".into())));
        assert_eq!(text(&read("dev"), "values", "server"), "http://localhost:8008");
    }

    #[test]
    fn a_local_file_changes_the_usual_values_and_not_those_of_a_variant() {
        let read = |variant: Option<&str>| {
            Config::read(SOURCE, "[values]\nserver = \"http://10.0.0.2\"", variant.map(str::to_string))
        };
        assert_eq!(text(&read(None), "values", "server"), "http://10.0.0.2");
        assert_eq!(read(None).get("values", "retries"), Some(&Value::Plain("3".into())));
        assert_eq!(text(&read(Some("staging")), "values", "server"), "https://staging.example.com");
    }

    #[test]
    fn a_value_that_is_missing_stops_the_compiler() {
        let ask = |name: &str| {
            let name = LitStr::new(name, proc_macro2::Span::call_site());
            expand(&name, &read("")).map(|code| code.to_string()).map_err(|error| error.to_string())
        };
        assert_eq!(ask("retries").unwrap(), "3");
        assert!(ask("debug").unwrap_err().contains("only the variant `staging`"));
        assert!(ask("servr").unwrap_err().contains("there is no `servr`"));
    }
}
