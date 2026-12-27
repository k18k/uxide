//! Another component of the same app, in a package of its own.

use uxide::prelude::*;

package::patchable!("Cart" => |props| {
    let count = props.signal(0);
    ux! { Cart { count } }.into_view()
});

#[component]
pub fn Cart(count: Signal<u32>) -> impl IntoView {
    ux! {
        Row { gap: 8,
            if count.get() == 0 { "The cart is empty" } else { Text { "In the cart: {count}" } }
            Button { on_click: move || count.set(0), "Empty the cart" }
        }
    }
}
