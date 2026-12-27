//! An app in one crate. A patch can replace the offers, and another one the cart. The rest
//! is always the code that was compiled into the app.

use std::rc::Rc;

use patch::component;
use uxide::prelude::*;

mod cart;
mod offer;

pub use cart::Cart;
pub use offer::{Offer, Price};

/// Stands for something that only native code can do. The offers use it from their package.
#[component(native)]
pub fn Stars(name: String, value: Signal<f64>, on_rate: Rc<dyn Fn(f64, String)>) -> impl IntoView {
    let times = signal(0);
    let rate = {
        let name = name.clone();
        move || {
            times.update(|times| *times += 1);
            value.update(|value| *value += 0.5);
            on_rate(value.get_untracked(), name.clone());
        }
    };
    ux! {
        Row {
            Text { "{name} has {value} stars, rated {times} times" }
            Button { on_click: rate, "Rate {name}" }
        }
    }
}

#[cfg(feature = "other-native")]
#[component(native)]
pub fn Map() -> impl IntoView {
    ux! { Text { "A map" } }
}

#[component]
pub fn Shop() -> impl IntoView {
    let (tea, cups) = (signal(1_u32), signal(2_u32));
    let in_cart = signal(0_u32);
    let is_open = signal(true);
    let buy = move || -> Rc<dyn Fn(u32)> { Rc::new(move |count| in_cart.update(|all| *all += count)) };
    let price = |cents| Price {
        cents,
        #[cfg(feature = "other-price")]
        currency: "EUR".into(),
    };
    ux! {
        View {
            Text { text: move || format!("Native: {} and {}, {} bought", tea.get(), cups.get(), in_cart.get()) }
            Button { on_click: move || tea.set(10), "Ten teas" }
            Button { on_click: move || is_open.update(|is_open| *is_open = !*is_open), "Cups" }
            Offer { name: "tea".to_string(), price: price(450), count: tea, on_buy: buy() }
            if is_open { Offer { name: "cups".to_string(), price: price(1200), count: cups, on_buy: buy() } }
            Cart { count: in_cart }
        }
    }
}
