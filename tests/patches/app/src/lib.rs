//! An app that knows nothing about packages. The tests run it both ways.

use uxide::on_cleanup;
use uxide::prelude::*;

mod drawn;
mod more;
mod phone;
mod shared;
pub use drawn::{Drawn, DrawnApp, Page};
pub use more::More;
pub use phone::Phone;
pub use shared::{Growing, HiddenApp, Orders, SharedApp};

/// A part that comes and goes, with a state of its own.
#[component]
fn Details(count: Signal<i32>) -> impl IntoView {
    let likes = signal(0);
    effect(move || storage::set("likes", &likes.get().to_string()));
    on_cleanup(|| storage::remove("likes"));
    ux! {
        Row { gap: 8, padding: 4,
            Text { text: move || format!("Twice: {}", count.get() * 2) }
            Button { on_click: move || likes.update(|likes| *likes += 1), "Like ({likes})" }
        }
    }
}

#[component(patchable = "app")]
pub fn App() -> impl IntoView {
    let count = signal(storage::get_json::<i32>("count").unwrap_or(0));
    let is_open = signal(false);
    let said = signal(String::from("nothing"));
    effect(move || storage::set_json("count", &count.get()));
    ux! {
        View {
            padding: 16, gap: 8, corner_radius: 12,
            background: move || if count.get() > 2 { Color::Accent.alpha(0.2) } else { Color::Surface },
            Text { font_size: 24, bold: true, "Counter: {count}" }
            Text { color: move || if count.get() > 2 { Color::Danger } else { Color::hex(0x336699) }, "It said {said}" }
            Row { gap: 8,
                Button { on_click: move || count.update(|count| *count += 1), "Add" }
                Button { disabled: move || count.get() == 0, on_click: move || count.set(0), "Reset" }
            }
            if count.get() > 1 { Details { count } } else { "Not enough" }
            for row in 0..count.get() { Text { "Row {row}" } }
            Button {
                on_click: move || Biometrics::unlock("Show more", "Cancel").or(|| false).then(move |ok| is_open.set(ok)),
                "Unlock"
            }
            if is_open { Text { "The secret" } }
            Button {
                on_click: async move || {
                    said.set("wait".into());
                    sleep(500).await;
                    said.set("done".into());
                },
                "Later"
            }
            Button { on_click: move || { count.set(50); panic!("a mistake in the app") }, "Break" }
        }
    }
}
