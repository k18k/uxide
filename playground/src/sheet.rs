//! The cheat sheet beside the code, made from the quick reference of the
//! documentation. Tests of Uxide compare that page with the code.

const QUICK: &str = include_str!("../../docs/src/reference/quick.md");
const DOCS: &str = "https://docs.uxide.dev/";

/// An example of each element. Each compiles where it is put in, without a line
/// anywhere else.
pub const SNIPPETS: &[(&str, &str)] = &[
    (
        "View",
        r#"View {
    padding: 16,
    background: Color::Surface,
    corner_radius: 12,
    Text { "In a box" }
}"#,
    ),
    (
        "Row",
        r#"Row {
    gap: 12,
    align: Align::Center,
    Text { grow: 1, "Left" }
    Text { "Right" }
}"#,
    ),
    (
        "ScrollView",
        r#"ScrollView {
    height: 160,
    gap: 8,
    for number in 1..=20 { Text { "Line {number}" } }
}"#,
    ),
    (
        "Layers",
        r#"Layers {
    View { height: 80, background: Color::Accent, corner_radius: 12 }
    Text { color: Color::OnAccent, "On top" }
}"#,
    ),
    ("Text", r#"Text { font_size: 20, bold: true, color: Color::Accent, "Hello" }"#),
    ("Button", r#"Button { on_click: || alert("Hello", "You pressed it."), "Press me" }"#),
    ("IconButton", r#"IconButton { icon: icons::HEART, label: "Like", on_click: || {} }"#),
    (
        "Split",
        r#"Split {
    height: 120,
    size: signal(140.0),
    View { Text { "Drag the line" } }
    View { Text { "The rest" } }
}"#,
    ),
    ("TextInput", r#"TextInput { value: signal(String::new()), placeholder: "Your name" }"#),
    ("Switch", r#"Switch { value: signal(true), label: "Wi-Fi" }"#),
    ("Checkbox", r#"Checkbox { value: signal(false), "I agree" }"#),
    ("Slider", r#"Slider { value: signal(50.0), min: 0, max: 100, step: 5, label: "Volume" }"#),
    ("Select", r#"Select { value: signal("M"), options: [("S", "Small"), ("M", "Medium")], label: "Size" }"#),
    ("Segments", r#"Segments { value: signal("Day"), options: [("Day", "Day"), ("Week", "Week")], label: "Show" }"#),
    ("RadioGroup", r#"RadioGroup { value: signal(1), options: [(1, "One"), (2, "Two")], label: "How many" }"#),
    ("ProgressBar", r#"ProgressBar { value: 0.6, label: "Loading" }"#),
    ("Spinner", r#"Spinner {}"#),
    (
        "Image",
        r#"Image {
    source: "https://docs.uxide.dev/images/uxide-logo-color-on-light.svg",
    height: 60,
    alt: "The logo of Uxide",
}"#,
    ),
    ("Icon", r#"Icon { path: icons::HEART, size: 32, color: Color::Danger, label: "Liked" }"#),
    (
        "Canvas",
        r#"Canvas {
    height: 120,
    label: "Two shapes",
    shapes: |size: Size| vec![
        Shape::bar(0.0, 60.0, 40.0, size.height - 60.0),
        Shape::dot(size.width / 2.0, 60.0, 24.0, Color::Accent),
    ],
}"#,
    ),
    (
        "List",
        r#"List {
    height: 240,
    count: 100,
    row: |index: Signal<usize>| ux! { Text { "Row {index}" } },
}"#,
    ),
    (
        "Tabs",
        r#"Tabs {
    Tab { title: "Home", icon: icons::HOME, Text { "Home" } }
    Tab { title: "Search", icon: icons::SEARCH, Text { "Search" } }
}"#,
    ),
    ("Tab", r#"Tab { title: "Settings", icon: icons::SETTINGS, badge: "2", Text { "Settings" } }"#),
    (
        "Stack",
        r#"Stack {
    title: "Notes",
    action: (icons::PLUS, "New", || alert("New", "A new note")),
    View { padding: 24, Text { "The first screen" } }
}"#,
    ),
    (
        "Video",
        r#"Video {
    source: "https://interactive-examples.mdn.mozilla.net/media/cc0-videos/flower.mp4",
    controls: true,
    height: 200,
}"#,
    ),
    ("Lottie", r#"Lottie { source: "https://example.com/done.json", repeat: true, height: 160 }"#),
    ("VideoFrames", r#"VideoFrames { feed: uxide::video::VideoFeed::new(), height: 160 }"#),
    ("WebView", r#"WebView { html: "<h1>A web page</h1>", height: 160 }"#),
];

/// They hold whole screens, so they do not go between other elements.
const AT_THE_ROOT: &[&str] = &["Tabs", "Tab", "Stack"];
/// Made with methods or from a struct, which a click cannot write.
const WITH_METHODS: &[&str] = &["Native", "Form", "Field"];

/// An app with everything that a click puts in.
pub fn all_snippets() -> String {
    let inside = |root: bool| {
        let chosen = SNIPPETS.iter().filter(move |(name, _)| *name != "Tab" && AT_THE_ROOT.contains(name) == root);
        chosen.map(|(_, code)| *code).collect::<Vec<_>>()
    };
    let tab = SNIPPETS.iter().find(|(name, _)| *name == "Tab").map_or("", |(_, code)| code);
    let screens: String = inside(true)
        .iter()
        .enumerate()
        .map(|(number, code)| {
            format!("#[component]\nfn Root{number}() -> impl IntoView {{\n    ux! {{ {code} }}\n}}\n\n")
        })
        .collect();
    format!(
        "use uxide::prelude::*;\n\n{screens}#[component]\nfn Alone() -> impl IntoView {{\n    ux! {{ Tabs {{ {tab} }} }}\n}}\n\n\
         #[component]\nfn App() -> impl IntoView {{\n    ux! {{\n        ScrollView {{\n{}\n        }}\n    }}\n}}\n\n\
         #[uxide::main(web)]\nfn main() {{\n    let _ = (Root0, Root1, Alone);\n    uxide::launch(App);\n}}\n",
        inside(false).join("\n")
    )
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// What a click on a code writes, if it does.
enum Click<'a> {
    Nothing,
    Property,
    /// A value of this type.
    Value(&'a str),
}

fn code(text: &str, click: &Click) -> String {
    let shown = escape(text);
    let plain = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_');
    match click {
        Click::Property if plain => {
            format!(
                "<button data-property=\"{shown}\" title=\"Write it into the element at the cursor\">{shown}</button>"
            )
        }
        Click::Value(of) if plain && text.starts_with(|first: char| first.is_ascii_uppercase()) => {
            format!("<button data-value=\"{of}::{shown}\" title=\"Write it at the cursor\">{shown}</button>")
        }
        _ => format!("<code>{shown}</code>"),
    }
}

/// The little of Markdown that a line of the page uses: code, bold and links.
fn line(text: &str, click: &Click) -> String {
    let mut html = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(['`', '*', '[']) {
        html += &escape(&rest[..at]);
        rest = &rest[at..];
        let part = |open: &str, close: &str| rest.strip_prefix(open)?.split_once(close);
        if let Some((inside, after)) = part("`", "`") {
            html += &code(inside, click);
            rest = after;
        } else if let Some((inside, after)) = part("**", "**") {
            html += &format!("<b>{}</b>", line(inside, click));
            rest = after;
        } else if let Some((name, (to, after))) =
            part("[", "](").and_then(|(name, after)| Some((name, after.split_once(')')?)))
        {
            html += &format!(
                "<a href=\"{}\" target=\"_blank\" rel=\"noopener\">{}</a>",
                address(to),
                line(name, &Click::Nothing)
            );
            rest = after;
        } else {
            html += &escape(&rest[..1]);
            rest = &rest[1..];
        }
    }
    html + &escape(rest)
}

/// The published page for a link between files of the documentation.
fn address(to: &str) -> String {
    let (page, part) = to.split_once('#').map_or((to, String::new()), |(page, part)| (page, format!("#{part}")));
    let page = page.replace(".md", ".html");
    match page.strip_prefix("../") {
        _ if page.starts_with("https://") => format!("{page}{part}"),
        Some(page) => format!("{DOCS}{page}{part}"),
        None => format!("{DOCS}reference/{page}{part}"),
    }
}

/// The cells of a row. A bar inside a cell is written \`\\|\`.
fn cells(row: &str) -> Vec<String> {
    let inside = row.trim().trim_start_matches('|');
    let inside = inside.strip_suffix('|').unwrap_or(inside);
    inside.replace("\\|", "\u{1}").split('|').map(|cell| cell.trim().replace('\u{1}', "|")).collect()
}

fn snippets(title: &str) -> String {
    let named = |(name, _): &&(&str, &str)| title.split(", ").any(|one| one == *name);
    let html = SNIPPETS.iter().filter(named).map(|(name, code)| {
        let insert = if AT_THE_ROOT.contains(name) {
            "<small>Goes to the root of the app.</small>".to_string()
        } else {
            format!("<button data-element=\"{name}\" aria-label=\"Insert {name}\">Insert</button>")
        };
        format!("<div class=\"snippet\"><pre class=\"rust\">{}</pre>{insert}</div>", escape(code))
    });
    html.collect()
}

/// The panel's content: a heading for each part of the page, and what opens for
/// each section in it.
pub fn html() -> String {
    let mut html = String::new();
    let mut title = "";
    let (mut table, mut list, mut section) = (false, false, false);
    let mut elements = false;
    let page = QUICK.split_once("\n## ").map_or("", |(_, rest)| rest);
    let page = page.split_once("\n## Commands").map_or(page, |(page, _)| page);
    let page = format!("## {page}\n");
    let mut lines = page.lines().peekable();
    while let Some(text) = lines.next() {
        if table && !text.starts_with('|') {
            html += "</table>";
            table = false;
        }
        if list && !text.starts_with("- ") {
            html += "</ul>";
            list = false;
        }
        if let Some(name) = text.strip_prefix("## ") {
            html += if section { "</details>" } else { "" };
            section = false;
            elements = name.starts_with("Elements");
            title = name;
            html += &format!("<h2>{}</h2>", line(name, &Click::Nothing));
            // What stands before the first section of a part, or without any.
            let own = [("Elements and properties", "How to read the tables"), ("Values", "Colors, sizes and others")];
            if let Some((_, summary)) = own.iter().find(|(part, _)| *part == name) {
                html += &format!("<details><summary>{summary}</summary>");
                section = true;
            }
        } else if let Some(name) = text.strip_prefix("### ") {
            html += if section { "</details>" } else { "" };
            section = true;
            title = name;
            html += &format!("<details><summary>{}</summary>", line(name, &Click::Nothing));
            html += &snippets(name);
        } else if text.starts_with('|') {
            let row = cells(text);
            if !table {
                table = true;
                // The line under the head only draws it.
                lines.next();
                let head: String = row.iter().map(|cell| format!("<th>{}</th>", line(cell, &Click::Nothing))).collect();
                let kind = if row.last().is_some_and(|last| last == "Follows") { " class=\"properties\"" } else { "" };
                html += &format!("<table{kind}><tr>{head}</tr>");
                continue;
            }
            let of = row[0].trim_matches('`').to_string();
            let cell = |(number, cell): (usize, &String)| {
                let click = match (number, elements, title) {
                    (0, true, title) if !WITH_METHODS.contains(&title) && !row[1].contains("only as a method") => {
                        Click::Property
                    }
                    (1, false, "Values") => Click::Value(&of),
                    _ => Click::Nothing,
                };
                format!("<td>{}</td>", line(cell, &click))
            };
            html += &format!("<tr>{}</tr>", row.iter().enumerate().map(cell).collect::<String>());
        } else if let Some(item) = text.strip_prefix("- ") {
            html += if list { "" } else { "<ul>" };
            list = true;
            html += &format!("<li>{}</li>", line(item, &Click::Nothing));
        } else if !text.trim().is_empty() {
            html += &format!("<p>{}</p>", line(text, &Click::Nothing));
        }
    }
    html + if section { "</details>" } else { "" }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_element_of_the_quick_reference_has_an_example_to_insert() {
        let elements = QUICK.split("\n## ").find(|part| part.starts_with("Elements and properties")).unwrap();
        let names = elements.lines().filter_map(|line| line.strip_prefix("### ")).flat_map(|line| line.split(", "));
        let names: Vec<_> =
            names.filter(|name| *name != "Every visible element" && !WITH_METHODS.contains(name)).collect();
        assert!(names.len() > 20);
        for name in &names {
            assert!(SNIPPETS.iter().any(|(it, _)| it == name), "add an example of `{name}` to SNIPPETS");
        }
        for (name, code) in SNIPPETS {
            assert!(names.contains(name) && code.starts_with(&format!("{name} {{")), "{name}");
        }
    }

    #[test]
    fn the_sheet_is_whole_html_with_all_parts() {
        let html = html();
        for tag in ["details", "table", "ul", "tr", "td", "button", "code"] {
            let (open, close) = (html.matches(&format!("<{tag}")).count(), html.matches(&format!("</{tag}>")).count());
            assert!(open > 0 && open == close, "{tag}: {open} and {close}");
        }
        assert!(html.contains("<h2>Functions</h2>") && !html.contains("uxide.toml"));
        assert!(!html.contains(".md\"") && !html.contains(".md#"), "a link leads to a file instead of a page");
    }

    #[test]
    fn a_property_and_a_value_can_be_clicked() {
        let html = html();
        assert!(html.contains("data-property=\"corner_radius\""));
        assert!(html.contains("data-value=\"Color::Accent\""));
        assert!(html.contains("<code>|drag: Drag| …</code>"), "a bar in a cell is not the end of it");
        assert!(!html.contains("data-property=\"swift\"") && !html.contains("data-property=\"header\""));
    }
}
