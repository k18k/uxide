//! What one part of an app learns, the others know too.

use app::HiddenApp;
use uxide::headless::Headless;
use uxide::prelude::*;

fn package() -> Vec<u8> {
    checks::package("app", "app", "")
}

const SERVER: &str = "https://shop.example.com";

/// Answers both queries, whichever wait.
fn answer(app: &Headless, orders: &str) -> bool {
    let native = app.respond(&format!("{SERVER}/orders/native"), Ok((200, &format!("[\"{orders}\"]"))));
    app.respond(&format!("{SERVER}/orders/patched"), Ok((200, &format!("[\"{orders}\"]")))) && native
}

#[derive(Debug, PartialEq)]
struct Seen {
    texts: Vec<String>,
    buttons: Vec<String>,
    waiting: Vec<String>,
    sent: Vec<String>,
    /// What the system hears, in the order of the last call of each module.
    calls: Vec<String>,
}

fn seen(app: &Headless) -> Seen {
    let sent = |request: &Request| format!("{} {} {:?}", request.method, request.url, request.headers);
    let mut waiting = app.pending_requests();
    waiting.sort();
    let mut all: Vec<String> = app.sent_requests().iter().map(sent).collect();
    all.sort();
    // In a test the native part does not call the module for keys.
    let calls = app.native_calls().into_iter().filter(|call| !call.starts_with("Keys")).collect();
    Seen { texts: app.texts(), buttons: app.buttons(), waiting, sent: all, calls }
}

type Step = (&'static str, fn(&Headless) -> bool);

const STEPS: &[Step] = &[
    ("start", |app| app.pending_requests().len() == 2),
    ("both have their orders", |app| answer(app, "Tea")),
    ("the package signs in", |app| app.click("Patched sign in")),
    ("and reloads both", |app| app.click("Patched reload") && app.pending_requests().len() == 2),
    ("which come", |app| answer(app, "Tea and jam")),
    ("the app signs in as somebody else", |app| app.click("Native sign in")),
    ("and reloads both, too", |app| app.click("Native reload") && app.pending_requests().len() == 2),
    ("which come again", |app| answer(app, "Bread")),
    ("the flags", |app| {
        app.click("Native flags")
            && app.respond(&format!("{SERVER}/flags.json"), Ok((200, r#"{"flags": {"beta": true}}"#)))
            && app.texts().contains(&"Patched beta".to_string())
    }),
    ("the package keeps the screen on", |app| app.click("Patched awake")),
    ("the app as well", |app| app.click("Native awake")),
    ("the package no longer, but the app does", |app| app.click("Patched awake")),
    ("nobody", |app| app.click("Native awake")),
    ("turned", |app| app.click("Patched turn")),
    ("and back", |app| app.click("Patched turn")),
    ("a screen of the app over both", |app| app.click("Native open")),
    ("they hear that it is gone", |app| app.back()),
    ("a sheet of the app", |app| app.click("Native sheet")),
    ("which closes", |app| app.click("Close")),
    ("a screen of the package", |app| app.click("Patched open")),
    ("which closes, too", |app| app.back()),
    ("the camera", |app| app.click("Patched camera")),
    ("everything is forgotten", |app| app.click("Patched sign out")),
];

fn run(app: &Headless) -> Vec<Seen> {
    let step = |(name, step): &Step| {
        assert!(step(app), "`{name}` is not possible: {:#?}", seen(app));
        app.advance(0);
        seen(app)
    };
    STEPS.iter().map(step).collect()
}

#[test]
fn what_one_part_learns_the_others_know() {
    let compiled = run(&Headless::mount(app::SharedApp));
    let returned = "Returned 3, seen Shared > Native details > Shared again";
    let last = compiled.last().unwrap();
    assert!(last.texts.iter().any(|text| text.starts_with(returned)), "{:?}", last.texts);
    // Nothing of the first run may be left.
    let base = std::thread::spawn(|| {
        let base = uxide::patches::install("app", &package()).unwrap();
        let seen = run(&Headless::mount(app::SharedApp));
        assert_eq!((base.closed(), base.errors()), (None, vec![]));
        seen
    });
    for (((name, _), compiled), packaged) in STEPS.iter().zip(compiled).zip(base.join().unwrap()) {
        assert_eq!(packaged, compiled, "after: {name}");
    }
}

#[test]
fn a_shortcut_of_a_package_is_silent_while_the_app_covers_it() {
    uxide::patches::install("app", &package()).unwrap();
    let app = Headless::mount(app::SharedApp);
    let press = |key: &str| {
        let event = serde_json::json!({ "key": key, "ctrl": true, "shift": false, "alt": false, "field": false });
        assert!(app.reply_native("Keys.listen", event));
        app.advance(0);
    };
    let keys = || app.texts().into_iter().find(|text| text.starts_with("Patched keys")).unwrap_or_default();
    press("k");
    assert_eq!(keys(), "Patched keys: K");
    // The listener says that the key is used, so nobody else gets it.
    assert!(app.native_calls().iter().any(|call| call.starts_with("Keys.taken")));
    assert!(app.click("Native sheet"));
    press("k");
    assert!(app.click("Close"));
    press("k");
    assert_eq!(keys(), "Patched keys: KK");
}

/// A package opens with its first component. What the app has done by then counts too.
#[test]
fn what_the_app_wanted_before_a_package_opened_still_counts() {
    #[component]
    fn Early() -> impl IntoView {
        keep_screen_on(signal(true));
        ux! { View { { app::Orders() } } }
    }
    let packages = Box::leak(Box::new([("app", &*package().leak())]));
    uxide::patches::carry(uxide::patches::Carried { packages, made: "1", fits: "", url: "", keys: "" });
    let app = Headless::mount(Early);
    let last = || app.native_calls().into_iter().rfind(|call| call.starts_with("Awake")).unwrap();
    assert!(app.click("Patched awake") && app.click("Patched awake"));
    assert_eq!(last(), r#"Awake.keep({"on":true})"#);
}

#[test]
fn a_new_version_takes_back_what_the_old_one_wanted() {
    let package = package();
    let base = uxide::patches::install("app", &package).unwrap();
    let app = Headless::mount(app::SharedApp);
    let last = |module: &str| app.native_calls().into_iter().rfind(|call| call.starts_with(module)).unwrap();
    assert!(app.click("Patched awake") && app.click("Patched turn") && app.click("Patched sign in"));
    assert_eq!(last("Awake"), r#"Awake.keep({"on":true})"#);
    assert_eq!(last("Turning"), r#"Turning.lock({"orientation":"Landscape"})"#);
    base.swap(&package).unwrap();
    assert_eq!(last("Awake"), r#"Awake.keep({"on":false})"#);
    assert_eq!(last("Turning"), r#"Turning.lock({"orientation":""})"#);
    // The new one knows the user that has signed in before it was there.
    let sent = app.sent_requests();
    let request = sent.iter().rfind(|request| request.url.ends_with("/patched")).unwrap();
    assert_eq!(request.headers, [("Authorization".to_string(), "Bearer from-the-patch".to_string())]);
    // It still hears of screens that it has not opened.
    assert!(app.click("Native open") && app.back());
    app.advance(0);
    assert!(app.texts().iter().any(|text| text.starts_with("Returned 1, ")), "{:?}", app.texts());
}

#[test]
fn what_changes_behind_a_closed_tab_is_there_when_it_opens() {
    let run = || {
        let app = Headless::mount(|| ux! { HiddenApp { grows: true } });
        app.advance(0);
        assert!(app.respond(&format!("{SERVER}/orders/patched"), Ok((200, r#"["Tea"]"#))));
        app.advance(350);
        assert!(app.click("Reload") && app.respond(&format!("{SERVER}/orders/patched"), Ok((200, r#"["Jam"]"#))));
        app.advance(200);
        assert!(app.select_tab("Second"));
        let opened = seen(&app);
        app.advance(300);
        assert!(app.select_tab("First") && app.click("Reload"));
        app.advance(200);
        assert!(app.respond(&format!("{SERVER}/orders/patched"), Ok((200, r#"["Bread"]"#))));
        assert!(app.select_tab("Second") && app.type_text("Field", "mine"));
        (opened, seen(&app), app.errors())
    };
    let compiled = run();
    assert!(compiled.0.texts.contains(&"Patched: Jam".to_string()), "{:?}", compiled.0.texts);
    assert!(compiled.0.texts.contains(&"Row 5 of 6".to_string()), "{:?}", compiled.0.texts);
    let base = uxide::patches::install("app", &package()).unwrap();
    let packaged = run();
    assert_eq!(packaged.0, compiled.0, "when the tab opens");
    assert_eq!(packaged, compiled);
    assert_eq!((base.closed(), base.errors()), (None, vec![]));
}

/// The backend builds what it gets when it wants, and the package goes on meanwhile.
#[test]
fn what_changes_before_the_first_view_is_there_too() {
    uxide::patches::install("app", &package()).unwrap();
    let waiting = signal(false);
    let app = Headless::mount(move || {
        uxide::http::set_base_url(SERVER);
        let field = signal(String::from("now"));
        let node = std::cell::RefCell::new(Some(ux! { View { { app::Growing(app::Growing { field }) } } }));
        ux! { View { if waiting { { node.take().unwrap() } } } }
    });
    app.advance(500);
    waiting.set(true);
    let texts = app.texts();
    for text in ["Count 6", "Row 0 of 6", "Row 2 of 6", "Row 5 of 6", "Plain 5", "Even 6", "typed 6"] {
        assert!(texts.iter().any(|own| own == text), "{text}: {texts:?}");
    }
    app.advance(100);
    let texts = app.texts();
    for text in ["Count 7", "Row 6 of 7", "Row 0 of 7", "Plain 6", "Odd 7", "typed 7"] {
        assert!(texts.iter().any(|own| own == text), "{text}: {texts:?}");
    }
}
