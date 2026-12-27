//! What somebody has chosen.

use patch::component;
use uxide::prelude::*;

#[component(patchable = "cart")]
pub fn Cart(count: Signal<u32>) -> impl IntoView {
    ux! {
        Row { gap: 8,
            if count.get() == 0 { "The cart is empty" } else { Text { "In the cart: {count}" } }
            Button { on_click: move || count.set(0), "Empty the cart" }
        }
    }
}
