//! Compares the reference pages of the documentation with the code, so that
//! they cannot fall behind it. The keys of `uxide.toml` are compared in the crate
//! of the command, which knows them.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(path: impl AsRef<Path>) -> String {
    let path = root().join(path);
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// The Rust files of a folder and of those in it, without their tests.
fn sources(folder: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut waiting = vec![root().join(folder)];
    while let Some(path) = waiting.pop() {
        if path.is_dir() {
            waiting.extend(std::fs::read_dir(&path).unwrap().map(|entry| entry.unwrap().path()));
        } else if path.extension().is_some_and(|extension| extension == "rs")
            && !path.ends_with("pages.rs")
            && !path.ends_with("rpc/tests.rs")
        {
            let code = read(&path);
            let code = code.split("#[cfg(test)]\nmod ").next().unwrap_or_default().to_string();
            found.push((path.strip_prefix(root()).unwrap().display().to_string(), code));
        }
    }
    found.sort();
    found
}

// ---------------------------------------------------------------------------
// reference/quick.md
// ---------------------------------------------------------------------------

/// The parts of a page by their headings.
fn sections(page: &str) -> BTreeMap<&str, &str> {
    let page = page.strip_prefix("# ").unwrap_or(page);
    let parts = page.split("\n## ").flat_map(|part| part.split("\n### "));
    parts.filter_map(|part| part.split_once('\n')).collect()
}

/// The names in the first column of the tables, with what the last one says.
fn rows(section: &str) -> BTreeMap<&str, bool> {
    let lines = section.lines().filter(|line| line.starts_with("| `"));
    let mut found = BTreeMap::new();
    for line in lines {
        let cells: Vec<&str> = line.trim_matches('|').split(" | ").map(str::trim).collect();
        let follows = cells.last().is_some_and(|cell| cell.starts_with("yes"));
        found.extend(cells[0].split('`').skip(1).step_by(2).map(|name| (name, follows)));
    }
    found
}

/// The properties that a block of code adds to an element, and whether each can
/// follow signals: then it has a second function for `ux!`, `color_with`.
fn properties(file: &str, start: &str) -> BTreeMap<String, bool> {
    let code = read(file);
    let (_, block) = code.split_once(start).unwrap_or_else(|| panic!("{file} has no {start}"));
    let block = block.split("\n}\n").next().unwrap_or_default();
    let mut found = BTreeMap::new();
    for part in block.split("pub fn ").skip(1) {
        let name: String = part.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
        let head = part.split('{').next().unwrap_or_default();
        if head.contains("self") && !head.contains("&self") && name != "child" {
            found.insert(name, false);
        }
    }
    // `frame_number!(width, width_with)` makes both functions.
    for line in block.lines().filter(|line| line.trim().ends_with("_with")) {
        found.insert(line.trim().trim_end_matches("_with").to_string(), false);
        found.insert(line.trim().to_string(), false);
    }
    let twins: Vec<String> = found.keys().filter(|name| name.ends_with("_with")).cloned().collect();
    for twin in twins {
        found.remove(&twin);
        found.insert(twin.trim_end_matches("_with").to_string(), true);
    }
    found
}

#[test]
fn the_quick_reference_has_every_property_of_every_element() {
    const VIEW: &str = "crates/uxide/src/view.rs";
    const CONTROLS: &str = "modules/controls/mod.rs";
    const CONTAINERS: &str = "View, Row, ScrollView, Layers";
    const CHOICES: &str = "Select, Segments, RadioGroup";
    let blocks = [
        ("Every visible element", VIEW, "macro_rules! frame_methods"),
        (CONTAINERS, VIEW, "macro_rules! container"),
        (CONTAINERS, VIEW, "impl Row {"),
        (CONTAINERS, VIEW, "macro_rules! refresh_methods"),
        ("Text", VIEW, "impl Text {"),
        ("Button", VIEW, "impl Button {"),
        ("TextInput", VIEW, "impl TextInput {"),
        ("Image", VIEW, "impl Image {"),
        ("Switch", VIEW, "impl Switch {"),
        ("Spinner", VIEW, "impl Spinner {"),
        ("Icon", VIEW, "impl Icon {"),
        ("Canvas", VIEW, "impl Canvas {"),
        ("List", VIEW, "impl List {"),
        ("List", VIEW, "macro_rules! refresh_methods"),
        ("Tabs", VIEW, "impl Tabs {"),
        ("Tab", VIEW, "impl Tab {"),
        ("Stack", VIEW, "impl Stack {"),
        ("Native", VIEW, "impl Native {"),
        ("Slider", CONTROLS, "impl Slider {"),
        ("Slider", CONTROLS, "macro_rules! disabled"),
        (CHOICES, CONTROLS, "macro_rules! choice_element"),
        (CHOICES, CONTROLS, "macro_rules! disabled"),
        (CHOICES, CONTROLS, "    Select, \"Select\""),
        ("Checkbox", CONTROLS, "impl Checkbox {"),
        ("Checkbox", CONTROLS, "macro_rules! disabled"),
        ("IconButton", "crates/uxide/src/icon_button.rs", "impl IconButton {"),
        ("Split", "crates/uxide/src/split.rs", "impl Split {"),
        ("Form", "crates/uxide/src/forms.rs", "impl<T: Data + 'static, A: 'static> Form<T, A> {"),
        ("Field", "crates/uxide/src/forms.rs", "impl<T: Data + 'static> Field<T> {"),
        ("ProgressBar", CONTROLS, "impl ProgressBar {"),
        ("Lottie", "modules/lottie/mod.rs", "impl Lottie {"),
        ("Video", "modules/media/mod.rs", "impl Video {"),
        ("VideoFrames", "modules/video/mod.rs", "impl VideoFrames {"),
        ("WebView", "modules/web_view/mod.rs", "impl WebView {"),
    ];
    let mut expected: BTreeMap<&str, BTreeMap<String, bool>> = BTreeMap::new();
    for (heading, file, start) in blocks {
        expected.entry(heading).or_default().extend(properties(file, start));
    }

    let page = read("docs/src/reference/quick.md");
    let sections = sections(&page);
    for (heading, expected) in &expected {
        let section = sections.get(heading).unwrap_or_else(|| panic!("quick.md has no part \"{heading}\""));
        let shown: BTreeMap<String, bool> =
            rows(section).into_iter().map(|(name, follows)| (name.to_string(), follows)).collect();
        assert_eq!(&shown, expected, "\"{heading}\" in quick.md, with whether each property can follow signals");
    }

    // The macro knows which elements there are.
    let macros = read("crates/uxide-macros/src/lib.rs");
    let (_, names) = macros.split_once("const BUILT_IN").unwrap();
    for name in names.split("];").next().unwrap().split('"').skip(1).step_by(2) {
        assert!(expected.keys().any(|heading| heading.split(", ").any(|known| known == name)), "no part for `{name}`");
    }
}

#[test]
fn the_quick_reference_has_every_name_of_the_prelude() {
    let page = read("docs/src/reference/quick.md");
    let code = read("crates/uxide/src/lib.rs");
    let (_, prelude) = code.split_once("pub mod prelude {").unwrap();
    let (_, names) = prelude.split_once("pub use crate::{").unwrap();
    let is_shown = |name: &str| {
        // As code, or as the name of an element in a heading.
        page.split(['`', '[', '(']).any(|part| {
            part.strip_prefix(name).is_some_and(|rest| !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_'))
        }) || sections(&page).keys().any(|heading| heading.split(", ").any(|known| known == name))
    };
    let names = names.split("};").next().unwrap().split(',').map(str::trim).filter(|name| !name.is_empty());
    let missing: Vec<&str> = names.filter(|name| !is_shown(name)).collect();
    assert!(missing.is_empty(), "not in quick.md: {missing:?}");
}

#[test]
fn the_quick_reference_has_every_value_of_the_enums() {
    let page = read("docs/src/reference/quick.md");
    let values = sections(&page)["Values"];
    let code: String = ["crates/uxide/src", "modules"].into_iter().flat_map(sources).map(|(_, code)| code).collect();
    for line in values.lines().filter(|line| line.starts_with("| `")) {
        let name = line.split('`').nth(1).unwrap();
        // `Gradient` is made by functions.
        let Some((_, variants)) = code.split_once(&format!("pub enum {name}")).filter(|_| name != "Gradient") else {
            continue;
        };
        let variants = variants.split("\n}").next().unwrap().lines().filter_map(|line| line.strip_prefix("    "));
        for variant in variants.filter(|line| line.starts_with(|c: char| c.is_uppercase())) {
            let variant = variant.split(['(', ',']).next().unwrap();
            // Made by `.alpha(…)`, never written.
            if variant != "Translucent" {
                assert!(line.contains(&format!("`{variant}")), "quick.md does not name `{name}::{variant}`");
            }
        }
    }
}

#[test]
fn the_quick_reference_has_every_command_and_option() {
    let page = read("docs/src/reference/quick.md");
    let code = read("crates/uxide-cli/src/main.rs");
    let (_, usage) = code.split_once("const USAGE").unwrap();
    let usage = usage.split("\";\n").next().unwrap();
    for option in usage.split(|c: char| !(c.is_alphanumeric() || c == '-')).filter(|word| word.starts_with("--")) {
        assert!(page.contains(option), "quick.md does not name `{option}`");
    }
    // A command stands two spaces from the edge.
    let commands = usage.lines().filter_map(|line| line.strip_prefix("  "));
    for line in commands.filter(|line| line.starts_with(|c: char| c.is_ascii_lowercase())) {
        let command = line.split(' ').next().unwrap();
        assert!(page.contains(&format!("`uxide {command}")), "quick.md does not name `uxide {command}`");
    }
}

// ---------------------------------------------------------------------------
// reference/errors.md
// ---------------------------------------------------------------------------

/// A text in the code, and what stands before it.
struct Literal {
    text: String,
    before: String,
}

/// The texts in quotes, without those in comments.
fn literals(code: &str) -> Vec<Literal> {
    let mut found = Vec::new();
    let mut at = 0;
    let mut start = 0;
    while let Some(rest) = code.get(at..) {
        let Some(first) = rest.chars().next() else { break };
        if rest.starts_with("//") {
            at += rest.find('\n').unwrap_or(rest.len());
        } else if rest.starts_with("'\"'") || rest.starts_with("'\\") {
            // The letter `"` begins no text.
            at += 2 + rest[2..].find('\'').map_or(0, |end| end + 1);
        } else if rest.starts_with("r#") && rest.trim_start_matches(['r', '#']).starts_with('"') {
            let marks = rest[1..].chars().take_while(|c| *c == '#').count();
            let (open, close) = (marks + 2, format!("\"{}", "#".repeat(marks)));
            at += open + rest[open..].find(&close).unwrap_or(0) + close.len();
        } else if first == '"' {
            let (text, length) = unescape(&rest[1..]);
            found.push(Literal { text, before: code[start..at].split_whitespace().collect::<Vec<_>>().join(" ") });
            at += length + 2;
            start = at;
        } else {
            at += first.len_utf8();
        }
    }
    found
}

/// The text up to the closing quote, and its length in the code.
fn unescape(code: &str) -> (String, usize) {
    let mut text = String::new();
    let mut letters = code.char_indices();
    while let Some((at, letter)) = letters.next() {
        match letter {
            '"' => return (text, at),
            '\\' => match letters.next() {
                // The line goes on in the next one, without the space before it.
                Some((at, '\n')) => {
                    let space = code[at + 1..].len() - code[at + 1..].trim_start().len();
                    letters.by_ref().take(space).for_each(|_| {});
                }
                Some((_, 'n')) => text.push('\n'),
                Some((_, other)) => text.push(other),
                None => break,
            },
            _ => text.push(letter),
        }
    }
    (text, code.len())
}

/// A message as the page writes it: `…` for each part that varies.
fn shown(text: &str, is_format: bool) -> String {
    if !is_format {
        return text.to_string();
    }
    let mut result = String::new();
    let mut letters = text.chars().peekable();
    while let Some(letter) = letters.next() {
        match letter {
            // Two of them stand for one.
            '{' | '}' if letters.next_if_eq(&letter).is_some() => result.push(letter),
            '{' => {
                letters.by_ref().take_while(|letter| *letter != '}').for_each(drop);
                if !result.ends_with('…') {
                    result.push('…');
                }
            }
            _ => result.push(letter),
        }
    }
    result
}

/// Whether the page has a message. One of several lines has each of them.
fn has(page: &str, message: &str) -> bool {
    message.lines().map(|line| line.trim_matches(['…', '.', ' '])).all(|line| page.contains(line))
}

/// What the page lacks of the texts that `is_message` picks by what stands before them.
fn missing(folder: &str, is_message: impl Fn(&str) -> bool) -> Vec<String> {
    let page = read("docs/src/reference/errors.md");
    let mut missing = Vec::new();
    for (file, code) in sources(folder) {
        for Literal { text, before } in literals(&code) {
            let formats = ["format!(", "panic!(", "message = ", "label = ", "note = "];
            let is_format =
                formats.iter().any(|format| before.ends_with(format)) && !before.ends_with("deprecated(note = ");
            let message = shown(&text, is_format);
            if text.split_whitespace().count() >= 3 && is_message(&before) && !has(&page, &message) {
                missing.push(format!("{file}: {message}"));
            }
        }
    }
    missing
}

#[test]
fn the_page_of_errors_has_every_message_of_the_macros() {
    // Whatever is a sentence there is a message, but for these.
    let missing = missing("crates/uxide-macros/src", |before| {
        !before.ends_with("unreachable!(")
            && !before.ends_with("let doc = format!(")
            && !before.ends_with("let about = format!(")
            // How a patch describes the properties of a component.
            && !before.ends_with("quote!(::std::format!(")
    });
    assert!(missing.is_empty(), "not in errors.md:\n{}", missing.join("\n"));
}

#[test]
fn the_page_of_errors_has_every_message_of_the_framework() {
    let is_message = |before: &str| {
        let before = before.trim_end_matches("format!(").trim_end_matches('&');
        let starts =
            ["message = ", "label = ", "note = ", "must_use = ", "panic!(", "show_error(", "missing(", "fail(at, "];
        starts.iter().any(|start| before.ends_with(start))
    };
    let mut missing: Vec<String> =
        ["crates/uxide/src", "modules"].into_iter().flat_map(|folder| missing(folder, is_message)).collect();
    missing.dedup();
    assert!(missing.is_empty(), "not in errors.md:\n{}", missing.join("\n"));
}

#[test]
fn the_page_of_errors_has_every_message_of_the_command() {
    let is_message = |before: &str| {
        let before = before.trim_end_matches("format!(").trim_end_matches(['{', ' ']);
        let starts = ["Err(", "ok_or(", "ok_or_else(||", "map_err(|error|", "map_err(|_|"];
        starts.iter().any(|start| before.ends_with(start))
    };
    let missing = missing("crates/uxide-cli/src", is_message);
    assert!(missing.is_empty(), "not in errors.md:\n{}", missing.join("\n"));
}
