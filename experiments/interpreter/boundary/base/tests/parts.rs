//! A native app in which two components are patchable, each in a package of its own.

use std::process::Command;
use std::sync::Mutex;

use uxide::headless::Headless;

fn package(name: &str, features: &str) -> Vec<u8> {
    // All are built to the same path.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|broken| broken.into_inner());
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
    let built = Command::new(env!("CARGO"))
        .args(["build", "--release", "-p", "shop", "--features", features, "--target", "wasm32-wasip1"])
        .env("UXIDE_PACKAGE", name)
        .current_dir(folder)
        .status()
        .expect("Cargo is there");
    assert!(built.success());
    std::fs::read(format!("{folder}/target/wasm32-wasip1/release/shop.wasm")).expect("Cargo has built it")
}

fn has(app: &Headless, text: &str) -> bool {
    app.texts().iter().any(|own| own == text)
}

fn refused(name: &str, package: &[u8]) -> String {
    base::install(name, package).err().expect("it does not fit")
}

const STEPS: [&str; 14] = [
    "One more tea",
    "Ten teas",
    "Buy tea",
    "Rate tea",
    "Rate tea",
    "One star for tea",
    "Rate cups",
    "Like cups (0)",
    "Cups",
    "Cups",
    "Stars of tea",
    "One star for tea",
    "Stars of tea",
    "Empty the cart",
];

#[test]
fn an_app_does_the_same_with_and_without_its_packages() {
    let run = || {
        let app = Headless::mount(shop::Shop);
        let mut seen = vec![(app.texts(), app.buttons())];
        for step in STEPS {
            assert!(app.click(step), "{step}: {:?}", app.buttons());
            app.advance(0);
            seen.push((app.texts(), app.buttons()));
        }
        assert_eq!(app.errors(), Vec::<String>::new());
        seen
    };
    let compiled = run();
    let offer = base::install("offer", &package("offer", "")).unwrap();
    let cart = base::install("cart", &package("cart", "")).unwrap();
    assert_eq!((offer.components(), cart.components()), (vec!["Offer".to_string()], vec!["Cart".to_string()]));
    let packaged = run();
    assert!(offer.memory() > 0 && offer.closed().is_none() && cart.closed().is_none());
    for (at, (packaged, compiled)) in packaged.iter().zip(&compiled).enumerate() {
        assert_eq!(packaged, compiled, "after: {:?}", at.checked_sub(1).map(|at| STEPS[at]));
    }
}

#[test]
fn a_component_of_the_app_works_inside_of_one_from_a_package() {
    let offer = base::install("offer", &package("offer", "")).unwrap();
    let app = Headless::mount(shop::Shop);
    // It has the value from when it was shown, and not from when it was made.
    assert!(has(&app, "tea has 4 stars, rated 0 times"), "{:?}", app.texts());
    // It changes a signal of the package and calls a closure there, with two arguments.
    assert!(app.click("Rate tea") && has(&app, "tea has 4.5 stars, rated 1 times"));
    assert!(has(&app, "Thanks for 4.5, tea, 4.5 here"), "{:?}", app.texts());
    assert!(app.click("One star for tea") && has(&app, "tea has 1 stars, rated 1 times"));
    assert!(has(&app, "Not rated, 4 here"), "the other offer has signals of its own");
    // It goes away and comes back; nothing of it is left behind.
    let before = offer.kept();
    for _ in 0..20 {
        assert!(app.click("Stars of tea") && !has(&app, "tea has 1 stars, rated 1 times"));
        assert!(app.click("Stars of tea") && has(&app, "tea has 1 stars, rated 0 times"));
        assert!(app.click("Cups") && app.click("Cups"));
    }
    assert_eq!(offer.kept(), before);
}

#[test]
fn a_patch_replaces_one_component_and_nothing_else() {
    base::install("offer", &package("offer", "patched")).unwrap();
    let app = Headless::mount(shop::Shop);
    assert!(has(&app, "New: tea, 1 pieces for 4.5 each") && has(&app, "The cart is empty"), "{:?}", app.texts());
    assert!(app.click("Buy cups") && has(&app, "In the cart: 2"));
}

#[test]
fn a_component_changes_while_the_app_runs() {
    let offer = base::install("offer", &package("offer", "")).unwrap();
    let app = Headless::mount(shop::Shop);
    assert!(app.click("One more tea") && app.click("Buy tea") && app.click("Like tea (0)") && app.click("Rate tea"));
    assert!(offer.swap(b"nothing").is_err() && offer.swap(&package("offer", "other-price")).is_err());
    assert!(has(&app, "tea, 2 pieces for 4.5 each") && app.buttons().contains(&"Like tea (1)".into()));
    offer.swap(&package("offer", "patched")).unwrap();
    // The rest of the app has not noticed, and what it had given is still there.
    assert!(has(&app, "New: tea, 2 pieces for 4.5 each") && has(&app, "In the cart: 2"));
    // The component's own state is not.
    assert!(app.buttons().contains(&"Like tea (0)".into()) && has(&app, "tea has 4 stars, rated 0 times"));
    assert!(app.click("One more tea") && has(&app, "Native: 3 and 2, 2 bought") && app.click("Buy cups"));
    assert!(has(&app, "In the cart: 4") && app.click("Rate tea") && has(&app, "tea has 4.5 stars, rated 1 times"));
}

#[test]
fn a_package_that_does_not_fit_is_refused_and_the_app_goes_on() {
    let field = refused("offer", &package("offer", "other-price"));
    assert!(
        field.contains("`Offer` has other properties")
            && field.contains("Price { cents: u32 }")
            && field.contains("Price { cents: u32, currency: String }"),
        "{field}"
    );
    let native = refused("offer", &package("offer", "other-native"));
    assert_eq!(native, "the package uses `Map`, which this app does not have");
    assert_eq!(refused("offer", &package("cart", "")), "the package has no `Offer`");
    assert!(refused("offer", b"nothing").starts_with("this is no package"));
    let app = Headless::mount(shop::Shop);
    assert!(has(&app, "tea, 1 pieces for 4.5 each") && app.click("Buy tea") && has(&app, "In the cart: 1"));
}
