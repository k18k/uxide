//! The counter at the top of the page.

use uxide::prelude::*;

#[component]
pub fn Counter() -> impl IntoView {
    let count = signal(0);
    ux! {
        View {
            padding: 16,
            Text { "Count: {count}" }
            Button {
                on_click: move || count.update(|n| *n += 1),
                "Add"
            }
        }
    }
}
