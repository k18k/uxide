//! The same app, built into this test and as a package in the interpreter, has to do the
//! same.

use std::process::Command;
use std::sync::OnceLock;

use base::Base;
use uxide::headless::Headless;

fn package() -> &'static [u8] {
    static PACKAGE: OnceLock<Vec<u8>> = OnceLock::new();
    PACKAGE.get_or_init(|| {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
        let built = Command::new(env!("CARGO"))
            .args(["build", "--release", "-p", "app", "--target", "wasm32-wasip1"])
            .current_dir(folder)
            .status()
            .expect("Cargo is there");
        assert!(built.success());
        std::fs::read(format!("{folder}/target/wasm32-wasip1/release/app.wasm")).expect("Cargo has built it")
    })
}

/// Everything a person, or the phone, can notice.
#[derive(Debug, PartialEq)]
struct Seen {
    texts: Vec<String>,
    buttons: Vec<String>,
    reset_is_disabled: Option<bool>,
    /// How often each text was written, and each place was built.
    writes: (Vec<usize>, Vec<usize>),
    calls: Vec<String>,
    stored: [Option<String>; 2],
}

fn seen(app: &Headless) -> Seen {
    // The app as a package stands in one place more: that of the app itself.
    Seen {
        texts: app.texts(),
        buttons: app.buttons(),
        reset_is_disabled: app.is_disabled("Reset"),
        writes: (app.text_writes(), app.region_swaps()),
        calls: app.native_calls(),
        stored: ["count", "likes"].map(|key| app.stored(key)),
    }
}

type Step = (&'static str, fn(&Headless));

const STEPS: [Step; 14] = [
    ("nothing", |_| ()),
    ("add", |app| assert!(app.click("Add"))),
    ("add again, which shows the details", |app| assert!(app.click("Add"))),
    ("like", |app| assert!(app.click("Like (0)"))),
    ("add once more: other colors, the details stay", |app| assert!(app.click("Add"))),
    ("like again", |app| assert!(app.click("Like (1)"))),
    ("unlock", |app| assert!(app.click("Unlock"))),
    ("the module says no", |app| assert!(app.reply_native("Biometrics.unlock", false))),
    ("unlock again", |app| assert!(app.click("Unlock"))),
    ("the module says yes", |app| assert!(app.reply_native("Biometrics.unlock", true))),
    ("start something that takes a while", |app| assert!(app.click("Later"))),
    ("wait, but not long enough", |app| app.advance(499)),
    ("wait", |app| app.advance(1)),
    ("reset, which takes the details away", |app| assert!(app.click("Reset"))),
];

fn as_package() -> (Base, Headless) {
    let base = Base::load(package()).unwrap();
    let mounted = base.clone();
    (base, Headless::mount(move || mounted.view()))
}

#[test]
fn a_package_does_what_the_compiled_app_does() {
    let run = |app: &Headless| {
        STEPS.map(|(name, step)| {
            step(app);
            (name, seen(app))
        })
    };
    let compiled = run(&Headless::mount(app::App));
    let (base, headless) = as_package();
    let interpreted = run(&headless);
    for ((name, compiled), (_, mut interpreted)) in compiled.into_iter().zip(interpreted) {
        assert_eq!(interpreted.writes.1.remove(0), 1, "the app itself is built once");
        assert_eq!(interpreted, compiled, "after: {name}");
    }
    assert_eq!((base.closed(), base.errors()), (None, vec![]));
}

#[test]
fn what_left_the_screen_is_forgotten() {
    let (base, app) = as_package();
    let before = base.kept();
    for _ in 0..20 {
        assert!(app.click("Add") && app.click("Add") && app.click("Reset"));
    }
    assert_eq!(base.kept(), before);
}

#[test]
fn a_panic_closes_the_app_and_what_it_had_saved_is_there_again() {
    let (base, app) = as_package();
    assert!(app.click("Add") && app.click("Add"));
    app.click("Break");
    let message = base.closed().expect("it has closed");
    assert!(message.contains("a mistake in the app") && message.contains("app/src/lib.rs"), "{message}");
    // The effect had saved the count before the panic. The screen never showed it.
    assert_eq!(app.stored("count").as_deref(), Some("50"));
    assert!(app.texts().is_empty());
    assert!(!app.click("Add"));
}

#[test]
fn a_package_that_does_not_fit_is_refused() {
    let wrong = |package: &[u8]| Base::load(package).err().expect("it does not fit");
    assert!(wrong(b"nothing").starts_with("this is no package"));
    // An empty module: valid, but nothing for us.
    assert_eq!(wrong(b"\0asm\x01\0\0\0"), "the package has no memory");
    // The name of a function that this base does not have.
    let mut other = package().to_vec();
    let at = other.windows(7).position(|bytes| bytes == b"changes").unwrap();
    other[at] = b'C';
    assert_eq!(wrong(&other), "the package needs `uxide.Changes`, which this app does not have");
}
