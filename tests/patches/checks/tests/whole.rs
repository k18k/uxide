//! A whole app as a package, beside the same app compiled.

use uxide::headless::Headless;
use uxide::patches::{Base, Gift, Preview, WHOLE};
use uxide::prelude::*;

fn about() -> Preview {
    Preview {
        name: "Whole".into(),
        id: "com.example.whole".into(),
        version: "1.2.3".into(),
        build: 4,
        assets: "http://192.168.1.2:4000/abc/assets/".into(),
        env: [("GREETING".to_string(), "Hello".to_string())].into(),
        ..Preview::default()
    }
}

fn load() -> Base {
    Base::preview(&checks::whole("whole", ""), about()).expect("it fits")
}

fn mount(base: &Base) -> Headless {
    let base = base.clone();
    Headless::mount(move || base.mount(WHOLE, Gift::default()))
}

/// Everything that tabs, title bars and addresses can show.
fn seen(app: &Headless) -> String {
    let texts: Vec<String> = app
        .texts()
        .into_iter()
        .filter(|text| !["no greeting", "Hello"].contains(&text.as_str()) && !text.contains("Dial"))
        .collect();
    format!(
        "{texts:?} {:?} {:?} {:?} {} sheets, at {}",
        app.title(),
        app.header_actions(),
        app.pushed_titles(),
        app.sheets(),
        app.address(),
    )
}

type Step = (&'static str, fn(&Headless) -> bool);

const STEPS: &[Step] = &[
    ("start", |_| true),
    ("a button in the title bar", |app| app.click("New")),
    ("open an address", |app| app.click("Seven")),
    ("change the title", |app| app.click("One more")),
    ("from there another one", |app| app.click("The next one")),
    ("back", |app| app.back()),
    ("an address in another tab", |app| app.click("To the settings")),
    ("type", |app| app.type_text("Name", "Grace")),
    ("the first tab", |app| app.select_tab("Orders")),
    ("back to its first screen", |app| app.back()),
    ("a screen without an address", |app| app.click("Help")),
    ("back again", |app| app.back()),
    ("a sheet", |app| app.click("A sheet")),
    ("close it", |app| app.click("Close it")),
    ("a link", |app| {
        app.open_link("https://example.com/orders/12");
        true
    }),
    ("a link to the first screen", |app| {
        app.open_link("https://example.com/");
        true
    }),
    ("a link to nowhere", |app| {
        app.open_link("https://example.com/nowhere");
        true
    }),
];

#[test]
fn a_whole_app_from_a_package_does_what_the_compiled_one_does() {
    let run = |app: Headless| -> Vec<(&str, bool, String)> {
        STEPS.iter().map(|(name, step)| (*name, step(&app), seen(&app))).collect()
    };
    // In a thread of its own: the screens of one app close when it ends, which another one in
    // the same thread would hear of.
    let compiled = std::thread::spawn(move || run(Headless::mount(whole::App))).join().expect("it runs");
    let base = load();
    let packaged = run(mount(&base));
    assert_eq!(base.errors(), [""; 0]);
    for (compiled, packaged) in compiled.iter().zip(&packaged) {
        assert!(compiled.1, "the step `{}` did nothing", compiled.0);
        assert_eq!(compiled, packaged);
    }
}

#[test]
fn new_code_keeps_the_signals_the_tab_and_the_screens_with_an_address() {
    let base = load();
    let app = mount(&base);
    assert!(app.click("New"));
    assert!(app.select_tab("Settings"));
    assert!(app.type_text("Name", "Grace"));
    assert!(app.texts().contains(&"The old code".to_string()));
    let new = checks::whole("whole", "changed");
    base.swap(&new).expect("it fits");
    assert!(app.texts().contains(&"The new code".to_string()), "{:?}", app.texts());
    assert_eq!(app.title().as_deref(), Some("Settings of Grace"));

    assert!(app.select_tab("Orders"));
    app.open_link("https://example.com/orders/12");
    assert!(app.click("One more"));
    base.swap(&new).expect("it fits");
    assert_eq!(app.address(), "/orders/12");
    assert_eq!(app.title().as_deref(), Some("Order 12, 2 pieces"));
    assert!(app.back());
    assert_eq!(app.address(), "/");
}

#[test]
fn an_app_in_a_preview_has_the_environment_and_the_assets_of_its_project() {
    let base = load();
    let app = mount(&base);
    assert!(app.select_tab("Settings"));
    assert!(app.texts().contains(&"Hello".to_string()), "{:?}", app.texts());
    // Native code of the project is not in the app that shows it.
    assert!(app.texts().iter().any(|text| text.starts_with("`Dial` has native code of its own")), "{:?}", app.texts());
    assert_eq!(app.natives(), [""; 0]);
    assert_eq!(app.images(), ["http://192.168.1.2:4000/abc/assets/logo.png"]);
}

#[test]
fn a_closed_preview_leaves_nothing_behind() {
    let base = load();
    let is_open = signal(true);
    let shown = base.clone();
    let app = Headless::mount(move || {
        let base = shown.clone();
        ux! { if is_open.get() { { base.mount(WHOLE, Gift::default()) } } else { Text { "Closed" } } }
    });
    app.open_link("https://example.com/orders/12");
    base.close();
    is_open.set(false);
    assert_eq!(app.texts(), ["Closed"]);
    assert_eq!(app.address(), "");
    assert_eq!(base.kept(), 0);
}
