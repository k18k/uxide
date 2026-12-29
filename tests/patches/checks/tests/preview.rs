//! The app of `uxide preview install`, with a real package from a computer that the test plays.

use uxide::Response;
use uxide::headless::Headless;
use uxide_preview::App;

const PLACE: &str = "http://192.168.1.2:4747/0123456789abcdef/";

fn about(version: usize) -> String {
    serde_json::json!({
        "version": version,
        "uxide": "0.0.0",
        "app": { "name": "Whole", "id": "com.example.whole", "version": "1.0.0", "build": 1,
            "assets": format!("{PLACE}assets/"), "env": { "GREETING": "Hello" } },
    })
    .to_string()
}

fn give(app: &Headless, version: usize, package: &[u8]) {
    assert!(app.respond(&format!("{PLACE}app.json"), Ok((200, &about(version)))), "{:?}", app.pending_requests());
    let url = format!("{PLACE}app.wasm?{version}");
    assert!(app.respond_with(&url, Response::new(200).with_body(package)), "{:?}", app.pending_requests());
}

#[test]
fn a_scanned_app_opens_loads_new_code_and_can_be_left() {
    let app = Headless::mount(App);
    assert_eq!(app.title().as_deref(), Some("Uxide Preview"));
    app.click("Scan the code");
    app.reply_native("Scanner.scanOnly", serde_json::json!({ "text": PLACE, "kind": "qr" }));
    give(&app, 1, &checks::whole("whole", ""));
    assert_eq!(app.title().as_deref(), Some("All orders"), "{:?}", app.dialogs());
    assert!(app.select_tab("Settings"));
    assert!(app.type_text("Name", "Grace"));
    assert!(app.texts().contains(&"The old code".to_string()));

    assert!(app.respond(&format!("{PLACE}changed?after=1"), Ok((200, "2"))), "{:?}", app.pending_requests());
    give(&app, 2, &checks::whole("whole", "changed"));
    assert!(app.texts().contains(&"The new code".to_string()), "{:?}", app.texts());
    assert_eq!(app.title().as_deref(), Some("Settings of Grace"));

    // The computer sleeps for a while.
    assert!(app.respond(&format!("{PLACE}changed?after=2"), Err("No connection")));
    app.advance(2_000);
    assert!(app.pending_requests().contains(&format!("{PLACE}changed?after=2")), "{:?}", app.pending_requests());

    app.reply_native("Handle.show", serde_json::json!(null));
    assert!(app.answer_dialog(true), "it asks first");
    assert_eq!(app.title().as_deref(), Some("Uxide Preview"));
    assert!(app.texts().contains(&"Whole".to_string()), "it is in the list: {:?}", app.texts());
    app.respond(&format!("{PLACE}changed?after=2"), Ok((200, "3")));
    assert_eq!(app.pending_requests(), [""; 0], "nobody asks for an app that is closed");
}

#[test]
fn what_cannot_open_says_why() {
    let app = Headless::mount(App);
    app.type_text("Or type the address", "example");
    app.submit("Or type the address");
    assert!(app.texts().iter().any(|text| text.starts_with("This is not the code of an app")), "{:?}", app.texts());
    let open = || {
        app.type_text("Or type the address", PLACE);
        app.submit("Or type the address");
    };
    open();
    app.respond(&format!("{PLACE}app.json"), Err("No route"));
    assert!(app.dialogs()[0].contains("Could not reach your computer"), "{:?}", app.dialogs());
    app.answer_dialog(true);
    open();
    app.respond(&format!("{PLACE}app.json"), Ok((503, "")));
    assert!(app.dialogs().iter().any(|dialog| dialog.contains("has not been built yet")), "{:?}", app.dialogs());
    app.answer_dialog(true);
    open();
    // A package of another protocol says its number and nothing else.
    let other = b"\0asm\x01\0\0\0\x01\x05\x01\x60\0\x01\x7f\x03\x02\x01\0\x05\x03\x01\0\x01\x07\x1b\x02\
        \x06memory\x02\0\x0euxide_boundary\0\0\x0a\x07\x01\x05\0\x41\xe7\0\x0b";
    give(&app, 1, other);
    assert!(app.dialogs().iter().any(|dialog| dialog.contains("was built with Uxide 0.0.0")), "{:?}", app.dialogs());
}
