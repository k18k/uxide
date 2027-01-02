//! `#[uxide::main(ios, android, web)]`: which platforms an app is for. The compiler compares
//! everything in the app with this list. A command reads it from the source before it compiles
//! anything, so that it says at once when the app is not for a platform.

use std::ops::Range;
use std::path::{Path, PathBuf};

use crate::fmt::{Kind, tokens};
use crate::project::Platform;

/// The list and where it stands.
#[derive(Debug, Clone)]
pub struct Entry {
    pub platforms: Vec<Platform>,
    pub file: PathBuf,
    pub line: usize,
}

/// One `#[uxide::main…]` in a source, without those in texts and comments.
struct Found {
    /// The whole attribute.
    at: Range<usize>,
    /// What stands between its parentheses.
    names: Option<Vec<String>>,
}

fn find(source: &str) -> Vec<Found> {
    let all: Vec<_> = tokens(source).into_iter().filter(|token| token.kind != Kind::Comment).collect();
    let text = |index: usize| all.get(index).map_or("", |token| &source[token.at.clone()]);
    const START: [&str; 6] = ["#", "[", "uxide", ":", ":", "main"];
    let mut found = Vec::new();
    for start in 0..all.len() {
        if !START.iter().enumerate().all(|(offset, wanted)| text(start + offset) == *wanted) {
            continue;
        }
        let after = start + START.len();
        let Some(end) = (after..all.len()).find(|index| text(*index) == "]") else { continue };
        let names = (after..end).filter(|index| all[*index].kind == Kind::Name).map(|index| text(index).to_string());
        let names = (text(after) == "(").then(|| names.collect());
        found.push(Found { at: all[start].at.start..all[end].at.end, names });
    }
    found
}

fn line_of(source: &str, at: usize) -> usize {
    source[..at].matches('\n').count() + 1
}

fn read_list(found: &Found, place: &str) -> Result<Vec<Platform>, String> {
    let names = found.names.as_deref().unwrap_or_default();
    if names.is_empty() {
        return Err(format!(
            "{place}: say which platforms the app is for, such as `#[uxide::main(ios, android, web)]`. There are `gtk`, \
             `mac` and `windows` too"
        ));
    }
    let mut platforms = Vec::new();
    for name in names {
        let platform = Platform::named(name).ok_or_else(|| {
            format!(
                "{place}: `{name}` is not a platform: there are `ios`, `android`, `web`, `gtk`, `mac` and `windows`"
            )
        })?;
        if !platforms.contains(&platform) {
            platforms.push(platform);
        }
    }
    Ok(platforms)
}

/// The Rust files of a crate, its first one first.
fn sources(library: &Path) -> Vec<PathBuf> {
    let mut others: Vec<_> =
        library.parent().map(|folder| crate::util::snapshot(folder).into_keys().collect()).unwrap_or_default();
    others.retain(|file| file != library && file.extension().is_some_and(|ending| ending == "rs"));
    std::iter::once(library.to_path_buf()).chain(others).collect()
}

/// Reads the list of the app whose library begins with this file.
pub fn read(library: &Path, root: &Path) -> Result<Entry, String> {
    for file in sources(library) {
        let Ok(source) = std::fs::read_to_string(&file) else { continue };
        let all = find(&source);
        let Some(first) = all.first() else { continue };
        let line = line_of(&source, first.at.start);
        let place = format!("{}:{line}", file.strip_prefix(root).unwrap_or(&file).display());
        let platforms = read_list(first, &place)?;
        for other in &all[1..] {
            let line = line_of(&source, other.at.start);
            if read_list(other, &place).as_ref() != Ok(&platforms) {
                return Err(format!("{place} and line {line} say something else about the platforms of the app"));
            }
        }
        return Ok(Entry { platforms, file, line });
    }
    Err(format!(
        "there is no `#[uxide::main(ios, android, web)]` in {}: it stands before the function that calls \
         `uxide::launch`, and says which platforms the app is for",
        library.parent().unwrap_or(library).display()
    ))
}

/// The list that `uxide.toml` had until 0.11, and the file without it.
pub fn take_from_config(config: &str) -> Option<(Vec<String>, String)> {
    let table: toml::Table = config.parse().ok()?;
    let app = table.get("app")?;
    let Some(listed) = app.get("platforms").and_then(|list| list.as_array()) else {
        // What an app without the key was for.
        return Some((["ios", "android", "web"].map(str::to_string).to_vec(), config.to_string()));
    };
    let names = listed.iter().filter_map(|name| name.as_str().map(str::to_string)).collect();
    let (mut rest, mut is_in_app, mut is_in_list) = (String::new(), false, false);
    for line in config.split_inclusive('\n') {
        let text = line.trim();
        if !is_in_list && text.starts_with('[') {
            is_in_app = text.starts_with("[app]");
        }
        let begins = is_in_app && text.split(['=', ' ']).next() == Some("platforms");
        if begins || is_in_list {
            is_in_list = !text.split('#').next().unwrap_or_default().trim_end().ends_with(']');
            continue;
        }
        rest.push_str(line);
    }
    Some((names, rest))
}

/// The source with the list in every `#[uxide::main]` that has none. `None` if there is nothing to do.
pub fn with_list(source: &str, names: &[String]) -> Option<String> {
    let bare: Vec<_> = find(source).into_iter().filter(|found| found.names.is_none()).collect();
    let mut changed = source.to_string();
    for found in bare.iter().rev() {
        changed.replace_range(found.at.clone(), &format!("#[uxide::main({})]", names.join(", ")));
    }
    (!bare.is_empty()).then_some(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(source: &str) -> Result<Vec<Platform>, String> {
        let folder = std::env::temp_dir().join(format!("uxide-entry-{:?}", std::thread::current().id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("lib.rs");
        std::fs::write(&file, source).unwrap();
        read(&file, &folder).map(|entry| entry.platforms)
    }

    #[test]
    fn the_list_is_read_from_the_code_and_not_from_comments_or_texts() {
        let source = "// #[uxide::main(web)]\nconst A: &str = \"#[uxide::main(web)]\";\n\
                      #[ uxide::main(\n    ios, // the phone\n    android,\n) ]\nfn main() {}";
        assert_eq!(listed(source), Ok(vec![Platform::Ios, Platform::Android]));
        // Code that does not compile at the moment.
        assert_eq!(listed("fn a( { \n#[uxide::main(gtk)]\nfn main("), Ok(vec![Platform::Gtk]));
    }

    #[test]
    fn a_list_that_cannot_be_read_says_where_it_stands() {
        assert!(listed("\n#[uxide::main]\nfn main() {}").unwrap_err().starts_with("lib.rs:2: say which"));
        assert!(listed("#[uxide::main(linux)]").unwrap_err().contains("`linux` is not a platform"));
        assert!(listed("#[uxide::main(ios)]\n#[uxide::main(web)]").unwrap_err().contains("line 2"));
        assert!(listed("fn main() {}").unwrap_err().starts_with("there is no"));
    }

    #[test]
    fn an_older_app_gets_its_list_where_it_belongs() {
        let config =
            "[app]\nname = \"A\"\nplatforms = [\n    \"ios\",\n    \"gtk\", # a desk\n]\nid = \"a.b\"\n\n[ios]\n";
        let (names, rest) = take_from_config(config).unwrap();
        assert_eq!(rest, "[app]\nname = \"A\"\nid = \"a.b\"\n\n[ios]\n");
        let code = "// #[uxide::main]\n#[uxide::main]\nfn main() {}\n";
        let changed = with_list(code, &names).unwrap();
        assert_eq!(changed, "// #[uxide::main]\n#[uxide::main(ios, gtk)]\nfn main() {}\n");
        assert_eq!(with_list(&changed, &names), None);
        let (usual, same) = take_from_config("[app]\nname = \"A\"\n").unwrap();
        assert_eq!((usual.join(" "), &same[..]), ("ios android web".to_string(), "[app]\nname = \"A\"\n"));
    }
}
