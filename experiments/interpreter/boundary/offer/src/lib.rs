//! One component of an app, which can be replaced on its own.

use std::rc::Rc;

use uxide::prelude::*;

package::patchable!("Offer" => |props| {
    let (name, count, on_buy) = (props.value::<String>(0), props.signal(1), props.callback(2));
    ux! { Offer { name, count, on_buy } }.into_view()
});

#[component]
pub fn Offer(name: String, count: Signal<u32>, on_buy: Rc<dyn Fn()>) -> impl IntoView {
    let likes = signal(0);
    let title = if cfg!(feature = "patched") { "New: " } else { "" };
    ux! {
        View { padding: 12, gap: 4, background: Color::Surface,
            Text { bold: true, "{title}{name}, {count} pieces" }
            Button { on_click: move || count.update(|count| *count += 1), "One more {name}" }
            Button { on_click: move || likes.update(|likes| *likes += 1), "Like {name} ({likes})" }
            Button { on_click: move || on_buy(), "Buy {name}" }
        }
    }
}
