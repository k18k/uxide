//! Which version runs, and what happens when one fails. Each start of the app is a thread of
//! its own, so that nothing is left of the one before but the files.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

use uxide::headless::Headless;
use uxide::patches::{self, Carried};

const URL: &str = "https://patches.example.com";
const FITS: &str = "0123abcd";

/// A version of the offers, built once for all tests.
fn offers(features: &'static str) -> &'static [u8] {
    type Built = std::sync::Mutex<Vec<(&'static str, &'static [u8])>>;
    static BUILT: OnceLock<Built> = OnceLock::new();
    let mut built = BUILT.get_or_init(Default::default).lock().unwrap();
    if let Some((_, known)) = built.iter().find(|(name, _)| *name == features) {
        return known;
    }
    let bytes: &'static [u8] = checks::package("shop", "offer", features).leak();
    built.push((features, bytes));
    bytes
}

fn folder() -> PathBuf {
    static LAST: AtomicU32 = AtomicU32::new(0);
    let name = format!("uxide-keeper-{}-{}", std::process::id(), LAST.fetch_add(1, Ordering::Relaxed));
    let folder = std::env::temp_dir().join(name);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

/// Starts the app that was built at 100, and lets a test use it.
fn start<R: Send + 'static>(folder: &Path, url: &'static str, run: impl FnOnce(&Headless) -> R + Send + 'static) -> R {
    let carried: &'static [(&str, &[u8])] = Box::leak(Box::new([("offer", offers(""))]));
    let folder = folder.to_path_buf();
    let app = move || {
        patches::keep_in(folder);
        uxide::set_app("Shop", "com.example.shop", "1.0.0", 1, "");
        patches::carry(Carried { packages: carried, made: "100", fits: FITS, url, keys: "daily\nspare\n" });
        uxide::launch(shop::Shop);
        let app = Headless::mount(uxide::take_launched().unwrap());
        run(&app)
    };
    std::thread::spawn(app).join().unwrap()
}

fn has(app: &Headless, text: &str) -> bool {
    app.texts().iter().any(|own| own == text)
}

const OLD: &str = "tea, 1 pieces for 4.5 each";
const NEW: &str = "New: tea, 1 pieces for 4.5 each";

/// Puts patches on the device, as if they had been loaded.
fn put(folder: &Path, patches: &[(u64, &[u8])]) {
    let entry = |(made, bytes): &(u64, &[u8])| {
        let file = format!("offer-{made}.wasm");
        std::fs::write(folder.join(&file), bytes).unwrap();
        serde_json::json!({ "made": made, "file": file })
    };
    let notes = serde_json::json!({ "patches": patches.iter().map(entry).collect::<Vec<_>>() });
    std::fs::write(folder.join("offer.json"), notes.to_string()).unwrap();
}

fn notes(folder: &Path) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(folder.join("offer.json")).unwrap()).unwrap()
}

#[test]
fn the_newest_version_runs() {
    let folder = folder();
    assert!(start(&folder, "", |app| has(app, OLD)), "what the app was built with");
    put(&folder, &[(150, offers("breaks")), (200, offers("patched"))]);
    assert!(start(&folder, "", |app| has(app, NEW)));
    // The app is newer: somebody has got the next version from the store.
    put(&folder, &[(50, offers("patched"))]);
    assert!(start(&folder, "", |app| has(app, OLD)));
}

#[test]
fn a_patch_that_fails_at_its_start_gives_its_place_to_the_one_before() {
    let folder = folder();
    put(&folder, &[(150, offers("patched")), (200, offers("breaks"))]);
    let went_on = start(&folder, "", |app| {
        app.advance(0);
        let is_there = has(app, NEW) && app.click("One more tea") && has(app, "New: tea, 2 pieces for 4.5 each");
        app.advance(6000);
        (is_there, has(app, "The cart is empty"), app.errors())
    });
    assert_eq!(went_on, (true, true, vec![]), "the user goes on in the same start, and sees no error");
    assert_eq!(notes(&folder)["bad"], serde_json::json!([200]));
    // It never comes back.
    assert!(start(&folder, "", |app| has(app, NEW)));
}

#[test]
fn without_a_good_patch_the_app_has_what_it_was_built_with() {
    let folder = folder();
    let damaged: &[u8] = &offers("patched")[..5000];
    put(&folder, &[(150, damaged), (200, offers("breaks")), (300, offers("other-price"))]);
    assert!(start(&folder, "", |app| {
        app.advance(0);
        has(app, OLD) && app.click("Buy tea") && has(app, "In the cart: 1") && app.errors().is_empty()
    }));
    assert_eq!(notes(&folder)["bad"], serde_json::json!([300, 200, 150]));
    // Nor does anything else on the device stop it.
    std::fs::write(folder.join("offer.json"), "{ half").unwrap();
    assert!(start(&folder, "", |app| has(app, OLD)));
    put(&folder, &[(400, offers("patched"))]);
    std::fs::write(folder.join("offer-400.wasm"), b"").unwrap();
    assert!(start(&folder, "", |app| has(app, OLD)));
}

#[test]
fn a_patch_that_ends_the_app_before_it_has_worked_gets_one_more_try() {
    let folder = folder();
    put(&folder, &[(200, offers("patched"))]);
    // The process ends, whatever the reason: nobody can write down that it did.
    assert!(start(&folder, "", |app| has(app, NEW)));
    assert!(start(&folder, "", |app| has(app, NEW)));
    assert!(start(&folder, "", |app| has(app, OLD)), "twice is enough");
    assert!(start(&folder, "", |app| has(app, OLD)));
}

#[test]
fn a_patch_has_worked_after_a_while_or_when_the_user_leaves() {
    let folder = folder();
    put(&folder, &[(200, offers("patched"))]);
    for _ in 0..3 {
        start(&folder, "", |app| app.advance(6000));
    }
    assert!(start(&folder, "", |app| has(app, NEW)));
    let folder = self::folder();
    put(&folder, &[(200, offers("patched"))]);
    for _ in 0..3 {
        start(&folder, "", |app| app.set_active(false));
    }
    assert!(start(&folder, "", |app| has(app, NEW)));
}

#[test]
fn a_patch_that_has_worked_ends_the_app_like_any_mistake_and_not_for_ever() {
    let folder = folder();
    put(&folder, &[(200, offers("breaks-later"))]);
    let buy = |app: &Headless| {
        app.advance(6000);
        app.click("Buy tea");
        app.advance(0);
        (app.errors().iter().any(|error| error.contains("nobody can buy")), has(app, OLD))
    };
    for time in 0..3 {
        assert_eq!(start(&folder, "", buy), (true, false), "crash {time}");
    }
    assert_eq!(start(&folder, "", buy), (false, true), "what the app was built with is back");
}

/// What the server has: a note and the file that it names.
struct Offered {
    note: String,
    file: &'static [u8],
}

fn note(app: &str, made: u64, file: Option<&str>) -> String {
    let patch = serde_json::json!({ "app": app, "package": "offer", "fits": FITS, "made": made, "file": file, "sha256": "ABCD" });
    serde_json::json!({ "patch": patch.to_string(), "signatures": ["seal"] }).to_string()
}

/// Goes through what a phone does: asks, checks the seal, loads, checks the file.
fn load(app: &Headless, offered: &Offered, is_ours: bool, hash: &str) -> bool {
    app.advance(1000);
    let place = format!("{URL}/headless/offer/{FITS}.json");
    assert!(app.respond(&place, Ok((200, &offered.note))), "{:?}", app.pending_requests());
    let asked = app.native_calls().last().cloned().unwrap_or_default();
    assert!(asked.starts_with("Seals.fit") && asked.contains(r#""keys":["daily","spare"]"#), "{asked}");
    assert!(app.reply_native("Seals.fit", is_ours));
    // First it looks at the package that the app was built with.
    app.reply_native("Seals.hash", "other");
    if app.pending_requests().is_empty() {
        return false;
    }
    let answer = uxide::Response { status: 200, body: offered.file.to_vec(), headers: Vec::new() };
    assert!(app.respond_with(&format!("{URL}/headless/offer/new.wasm"), answer));
    assert!(app.reply_native("Seals.hash", hash));
    patches::patch_ready()
}

#[test]
fn a_patch_from_the_author_runs_after_the_next_start_or_at_once() {
    let folder = folder();
    let ready = start(&folder, URL, |app| {
        let offered = Offered { note: note("com.example.shop", 200, Some("new.wasm")), file: offers("patched") };
        let ready = load(app, &offered, true, "abcd");
        // Nobody is disturbed.
        (
            ready,
            has(app, OLD),
            app.sent_requests().iter().all(|request| request.headers.iter().all(|(name, _)| name != "Authorization")),
        )
    });
    assert_eq!(ready, (true, true, true));
    assert!(start(&folder, URL, |app| has(app, NEW)));

    let at_once = start(&self::folder(), URL, |app| {
        assert!(app.click("One more tea"));
        let offered = Offered { note: note("com.example.shop", 200, Some("new.wasm")), file: offers("patched") };
        assert!(load(app, &offered, true, "abcd"));
        // The button is in the old version of the package.
        assert!(app.click("Load the new version"));
        app.advance(0);
        (has(app, "New: tea, 2 pieces for 4.5 each"), patches::patch_ready())
    });
    assert_eq!(at_once, (true, false), "what the native part has given is still there");
}

#[test]
fn nothing_else_is_taken() {
    let folder = folder();
    let shop = "com.example.shop";
    let cases: [(&str, String, &'static [u8], bool, &str); 6] = [
        (
            "not signed by the author",
            start(&folder, "", move |_| note(shop, 200, Some("new.wasm"))),
            offers("patched"),
            false,
            "abcd",
        ),
        (
            "for another app",
            start(&folder, "", |_| note("com.example.other", 200, Some("new.wasm"))),
            offers("patched"),
            true,
            "abcd",
        ),
        (
            "older than the app",
            start(&folder, "", move |_| note(shop, 100, Some("new.wasm"))),
            offers("patched"),
            true,
            "abcd",
        ),
        (
            "a file somewhere else",
            start(&folder, "", move |_| note(shop, 200, Some("../new.wasm"))),
            offers("patched"),
            true,
            "abcd",
        ),
        (
            "changed on the way",
            start(&folder, "", move |_| note(shop, 200, Some("new.wasm"))),
            offers("patched"),
            true,
            "ffff",
        ),
        ("no package", start(&folder, "", move |_| note(shop, 200, Some("new.wasm"))), b"<html>", true, "abcd"),
    ];
    for (name, note, file, is_ours, hash) in cases {
        let taken = start(&folder, URL, move |app| load(app, &Offered { note, file }, is_ours, hash));
        assert!(!taken, "{name}");
        assert!(start(&folder, "", |app| has(app, OLD)), "{name}");
    }
}

#[test]
fn the_author_can_take_patches_back() {
    let folder = folder();
    put(&folder, &[(150, offers("patched")), (200, offers("patched"))]);
    let taken = start(&folder, URL, |app| {
        assert!(has(app, NEW));
        load(app, &Offered { note: note("com.example.shop", 300, None), file: b"" }, true, "")
    });
    // There is no file to load, and it is ready all the same.
    assert!(!taken);
    assert!(start(&folder, URL, |app| has(app, OLD)));
    // The note of before does not bring it back.
    start(&folder, URL, |app| {
        load(app, &Offered { note: note("com.example.shop", 200, Some("new.wasm")), file: b"" }, true, "")
    });
    assert!(start(&folder, URL, |app| has(app, OLD)));
}

#[test]
fn a_package_that_the_app_has_is_not_loaded_again() {
    let folder = folder();
    let shop = "com.example.shop";
    let offered = |made| Offered { note: note(shop, made, Some("new.wasm")), file: offers("patched") };
    // What the note names is what the app was built with.
    let hear = move |app: &Headless, made, hash: &str| {
        app.advance(1000);
        let place = format!("{URL}/headless/offer/{FITS}.json");
        assert!(app.respond(&place, Ok((200, &offered(made).note))));
        assert!(app.reply_native("Seals.fit", true));
        app.reply_native("Seals.hash", hash);
        (app.pending_requests().len(), patches::patch_ready())
    };
    assert_eq!(start(&folder, URL, move |app| hear(app, 200, "abcd")), (0, false));
    assert_eq!(notes(&folder)["patches"][0]["made"], 200);
    assert!(start(&folder, "", |app| has(app, OLD)));

    // A patch that is loaded, and one with a new date and the same content.
    let folder = self::folder();
    assert!(start(&folder, URL, move |app| load(app, &offered(200), true, "abcd")));
    assert_eq!(start(&folder, URL, move |app| hear(app, 300, "")), (0, false));
    let files = |folder: &Path| -> Vec<_> {
        notes(folder)["patches"].as_array().unwrap().iter().map(|patch| patch["file"].clone()).collect()
    };
    assert_eq!(files(&folder), ["offer-200.wasm", "offer-200.wasm"]);
    assert!(start(&folder, "", |app| has(app, NEW)));
    // The file stays for as long as one of them needs it.
    for made in [400, 500, 600] {
        assert_eq!(start(&folder, URL, move |app| hear(app, made, "")), (0, false));
    }
    assert!(folder.join("offer-200.wasm").is_file());
    assert!(start(&folder, "", |app| has(app, NEW)));
}
