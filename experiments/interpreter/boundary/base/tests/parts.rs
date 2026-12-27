//! A native app in which two components are patchable, each in a package of its own.

use std::process::Command;
use std::sync::Mutex;

use base::{Base, Props};
use uxide::headless::Headless;
use uxide::prelude::*;

fn package(name: &str, features: &str) -> Vec<u8> {
    // Both versions are built to the same path.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap();
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
    let built = Command::new(env!("CARGO"))
        .args(["build", "--release", "-p", name, "--features", features, "--target", "wasm32-wasip1"])
        .current_dir(folder)
        .status()
        .expect("Cargo is there");
    assert!(built.success());
    std::fs::read(format!("{folder}/target/wasm32-wasip1/release/{name}.wasm")).expect("Cargo has built it")
}

/// Compiled into the app, and never changed by a patch.
#[component]
fn Shop(offer: Base, cart: Base) -> impl IntoView {
    let (tea, cups) = (signal(1_u32), signal(2_u32));
    let in_cart = signal(0_u32);
    let is_open = signal(true);
    let buy = move |count: Signal<u32>| move || in_cart.update(|all| *all += count.get_untracked());
    let place = move |name: &'static str, count: Signal<u32>| {
        offer.mount("Offer", Props::default().value(&name).signal(count).callback(buy(count)))
    };
    ux! {
        View {
            Text { text: move || format!("Native: {} and {}, {} bought", tea.get(), cups.get(), in_cart.get()) }
            Button { on_click: move || tea.set(10), "Ten teas" }
            Button { on_click: move || is_open.update(|is_open| *is_open = !*is_open), "Cups" }
            { place("tea", tea) }
            if is_open { { place("cups", cups) } }
            { cart.mount("Cart", Props::default().signal(in_cart)) }
        }
    }
}

fn shop(offer: &[u8], cart: &[u8]) -> (Base, Base, Headless) {
    let (offer, cart) = (Base::load(offer).unwrap(), Base::load(cart).unwrap());
    let (first, second) = (offer.clone(), cart.clone());
    let app = Headless::mount(move || ux! { Shop { offer: first, cart: second } });
    (offer, cart, app)
}

fn has(app: &Headless, text: &str) -> bool {
    app.texts().iter().any(|own| own == text)
}

#[test]
fn native_code_and_two_packages_share_signals_and_closures() {
    let (offer, _, app) = shop(&package("offer", ""), &package("cart", ""));
    assert!(has(&app, "tea, 1 pieces") && has(&app, "cups, 2 pieces") && has(&app, "The cart is empty"));
    // A package changes a signal of the native code, and the other way round.
    assert!(app.click("One more tea"));
    assert!(has(&app, "tea, 2 pieces") && has(&app, "Native: 2 and 2, 0 bought"), "{:?}", app.texts());
    assert!(app.click("Ten teas") && has(&app, "tea, 10 pieces"));
    // A closure of the native code, called by one package, changes what the other shows.
    assert!(app.click("Buy tea") && has(&app, "In the cart: 10") && has(&app, "Native: 10 and 2, 10 bought"));
    assert!(app.click("Empty the cart") && has(&app, "Native: 10 and 2, 0 bought"));
    // The same component twice, each with its own state.
    assert!(app.click("Like tea (0)") && app.click("Like tea (1)") && app.click("Like cups (0)"));
    assert!(app.buttons().contains(&"Like tea (2)".into()) && app.buttons().contains(&"Like cups (1)".into()));
    // One goes away and comes back; nothing of it is left behind.
    let before = offer.kept();
    for _ in 0..20 {
        assert!(app.click("Cups") && !has(&app, "cups, 2 pieces") && app.click("Cups") && has(&app, "cups, 2 pieces"));
    }
    assert_eq!(offer.kept(), before);
}

#[test]
fn a_patch_replaces_one_component_and_nothing_else() {
    let (_, _, app) = shop(&package("offer", "patched"), &package("cart", ""));
    assert!(has(&app, "New: tea, 1 pieces") && has(&app, "The cart is empty"));
    assert!(app.click("Buy cups") && has(&app, "In the cart: 2"));
}

#[test]
fn a_component_changes_while_the_app_runs() {
    let (offer, _, app) = shop(&package("offer", ""), &package("cart", ""));
    assert!(app.click("One more tea") && app.click("Buy tea") && app.click("Like tea (0)"));
    assert!(offer.swap(b"nothing").is_err());
    assert!(has(&app, "tea, 2 pieces") && app.buttons().contains(&"Like tea (1)".into()));
    offer.swap(&package("offer", "patched")).unwrap();
    // The rest of the app has not noticed, and what it had given is still there.
    assert!(has(&app, "New: tea, 2 pieces") && has(&app, "New: cups, 2 pieces") && has(&app, "In the cart: 2"));
    // The component's own state is not.
    assert!(app.buttons().contains(&"Like tea (0)".into()));
    assert!(app.click("One more tea") && has(&app, "Native: 3 and 2, 2 bought") && app.click("Buy cups"));
    assert!(has(&app, "In the cart: 4"));
}
