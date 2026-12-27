//! What was missing at first: drawings, gradients, covers, menus, columns, and what a
//! component asks the app about.

use std::process::Command;

use uxide::canvas::Mark;
use uxide::headless::Headless;
use uxide::prelude::*;
use uxide::{Fill, Node, Shape};

fn package() -> Vec<u8> {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
    let built = Command::new(env!("CARGO"))
        .args(["build", "--release", "-p", "app", "--target", "wasm32-wasip1"])
        .current_dir(folder)
        .status()
        .expect("Cargo is there");
    assert!(built.success());
    std::fs::read(format!("{folder}/target/wasm32-wasip1/release/app.wasm")).expect("Cargo has built it")
}

#[derive(Debug, PartialEq)]
struct Seen {
    texts: Vec<String>,
    buttons: Vec<String>,
    shapes: Vec<String>,
    screens: (Vec<String>, String, usize),
    errors: Vec<String>,
}

/// A gradient as a backend sees it: colors without a place have got one.
fn paint(fill: &Fill) -> String {
    match fill {
        Fill::Gradient(gradient) => format!("{:?} {:?}", gradient.ends(), gradient.stops()),
        Fill::Color(color) => format!("{color:?}"),
    }
}

fn drawn(shape: &Shape) -> String {
    match &shape.mark {
        Mark::Outline { segments, fill, stroke, dash } => {
            let fill = fill.as_ref().map(paint);
            format!("{segments:?} {fill:?} {stroke:?} {dash} {}", shape.opacity)
        }
        label => format!("{label:?} {}", shape.opacity),
    }
}

fn seen(app: &Headless) -> Seen {
    Seen {
        texts: app.texts(),
        buttons: app.buttons(),
        shapes: app.shapes("Chart").iter().map(drawn).collect(),
        screens: (app.pushed_titles(), app.address(), app.sheets()),
        errors: app.errors(),
    }
}

type Step = (&'static str, fn(&Headless) -> bool);

const STEPS: &[Step] = &[
    ("start", |app| app.shapes("Chart").len() == 6),
    ("another bar", |app| app.click("One more bar") && app.shapes("Chart").len() == 7),
    ("a finger on the chart", |app| app.hold("Chart", Some((12.5, 40.0)))),
    ("which leaves", |app| app.hold("Chart", None)),
    ("a module gets the chart", |app| app.click("Flash")),
    ("and answers", |app| app.reply_native("Reader.flash", true)),
    ("locked", |app| app.click("Lock") && app.texts() == ["Locked, flashed true"]),
    ("a sheet over the cover", |app| app.click("Help") && app.texts() == ["Ask Ada"]),
    ("close it", |app| app.click("Good") && app.texts() == ["Locked, flashed true"]),
    ("unlocked", |app| app.click("Unlock") && app.texts().len() > 3),
    ("locked again", |app| app.click("Lock")),
    ("unlocked again", |app| app.click("Unlock")),
    ("another theme", |app| app.click("Teal")),
    ("a route of the native part", |app| app.click("Order 7") && app.address() == "/orders/7"),
    ("back", |app| app.back() && app.address() == "/"),
];

fn run(app: &Headless) -> Vec<Seen> {
    let step = |(name, step): &Step| {
        assert!(step(app), "`{name}` is not possible: {:#?}", seen(app));
        app.advance(0);
        seen(app)
    };
    STEPS.iter().map(step).collect()
}

/// Every background and every number of columns, from the outside in.
fn looks(node: &Node, all: &mut Vec<String>) {
    match node {
        Node::View(view) => {
            all.extend(view.background.as_ref().map(|fill| paint(&fill.current())));
            view.children.iter().for_each(|child| looks(child, all));
        }
        Node::ScrollView(view) => view.children.iter().for_each(|child| looks(child, all)),
        Node::List(list) => all.push(format!("{:?} columns", list.columns.as_ref().map(|columns| columns.current()))),
        Node::Dynamic(dynamic) => {
            dynamic.render().iter().flat_map(|(nodes, _)| nodes).for_each(|child| looks(child, all));
        }
        _ => {}
    }
}

#[test]
fn drawings_covers_and_routes_do_the_same_from_a_package() {
    uxide::set_app("Shop", "com.example.shop", "2.1.0", 7, "");
    uxide::set_languages(&["de", "en"]);
    let compiled = run(&Headless::mount(app::DrawnApp));
    assert!(compiled[0].texts.contains(&"Shop in en".to_string()), "{:?}", compiled[0].texts);
    let base = base::install("app", &package()).unwrap();
    let app = Headless::mount(app::DrawnApp);
    let packaged = run(&app);
    for (((name, _), compiled), packaged) in STEPS.iter().zip(compiled).zip(packaged) {
        assert_eq!(packaged, compiled, "after: {name}");
    }
    assert_eq!((base.closed(), base.errors()), (None, vec![]));
    // Covers and calls leave nothing behind.
    let before = base.kept();
    for _ in 0..10 {
        assert!(app.click("Lock") && app.click("Help") && app.click("Good") && app.click("Unlock"));
    }
    app.advance(0);
    assert_eq!(base.kept(), before);
}

#[test]
fn gradients_and_columns_arrive_as_they_were() {
    let all = || {
        let mut all = Vec::new();
        Headless::mount({
            let node = Box::new(app::Drawn as fn() -> Node);
            move || node()
        });
        looks(&app::Drawn(), &mut all);
        all
    };
    let compiled = all();
    assert_eq!(compiled.len(), 4, "{compiled:?}");
    base::install("app", &package()).unwrap();
    assert_eq!(all(), compiled);
}

/// The menus of a package are calls to the module of the system, as on a phone.
#[test]
fn a_menu_opens_on_its_own_element_and_follows_signals() {
    base::install("app", &package()).unwrap();
    let app = Headless::mount(app::DrawnApp);
    app.advance(0);
    let last = || app.native_calls().last().cloned().unwrap_or_default();
    assert!(last().starts_with("Menus.attach") && last().contains("\"checked\":false"), "{:?}", app.native_calls());
    assert!(!last().contains("\"$element\":0"), "{}", last());
    assert!(app.reply_native("Menus.attach", 0) && app.texts()[0] == "Said: nothing, busy: true", "{:?}", app.texts());
    app.advance(0);
    assert!(last().contains("\"checked\":true"), "{}", last());
    // The second one is disabled now.
    assert!(app.reply_native("Menus.attach", 1) && app.texts()[0] == "Said: nothing, busy: true");
}

#[test]
fn a_theme_of_the_native_part_reaches_the_package() {
    base::install("app", &package()).unwrap();
    let app = Headless::mount(app::DrawnApp);
    set_theme(Theme::new().color(Color::Accent, 0x010203, 0x040506).font("Lora"));
    let found = app.texts().into_iter().find(|text| text.starts_with("Accent")).unwrap();
    assert_eq!(found, "Accent Some(((1, 2, 3), (4, 5, 6))), font Some(\"Lora\")");
}
