//! What the shop sells.

use std::rc::Rc;

use patch::component;
use serde::{Deserialize, Serialize};
use uxide::prelude::*;

use crate::Stars;

#[derive(Clone, Serialize, Deserialize)]
pub struct Price {
    pub cents: u32,
    #[cfg(feature = "other-price")]
    pub currency: String,
}

#[component(patchable = "offer")]
pub fn Offer(name: String, price: Price, count: Signal<u32>, on_buy: Rc<dyn Fn(u32)>) -> impl IntoView {
    let likes = signal(0);
    let stars = signal(3.0);
    let said = signal(String::from("Not rated"));
    let shows_stars = signal(true);
    let title = if cfg!(feature = "patched") { "New: " } else { "" };
    let cost = f64::from(price.cents) / 100.0;
    // Before the app has heard of the stars.
    stars.set(4.0);
    let on_rate: Rc<dyn Fn(f64, String)> = Rc::new(move |stars, name| said.set(format!("Thanks for {stars}, {name}")));
    let rated = name.clone();
    ux! {
        View { padding: 12, gap: 4, background: Color::Surface,
            Text { bold: true, "{title}{name}, {count} pieces for {cost} each" }
            Button { on_click: move || count.update(|count| *count += 1), "One more {name}" }
            Button { on_click: move || likes.update(|likes| *likes += 1), "Like {name} ({likes})" }
            Button { on_click: move || on_buy(count.get_untracked()), "Buy {name}" }
            Button { on_click: move || stars.set(1.0), "One star for {name}" }
            Button { on_click: move || shows_stars.update(|shows| *shows = !*shows), "Stars of {name}" }
            Text { "{said}, {stars} here" }
            if shows_stars { Stars { name: rated.clone(), value: stars, on_rate: on_rate.clone() } }
        }
    }
}
