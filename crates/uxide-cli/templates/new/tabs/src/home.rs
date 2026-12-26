use uxide::prelude::*;

use crate::Page;

const ITEMS: u32 = 100;

#[component]
pub fn Home() -> impl IntoView {
    ux! {
        List {
            count: ITEMS as usize,
            row: |index: Signal<usize>| ux! { View { padding: 16, Text { text: move || format!("Item {}", index.get() + 1) } } },
            on_select: |index: usize| go(Page::Item { id: index as u32 + 1 }),
        }
    }
}

#[component]
pub fn Details(id: u32) -> impl IntoView {
    ux! {
        ScrollView {
            padding: 24,
            gap: 16,
            Text { font_size: 24, bold: true, "This is item {id}" }
            Text { color: Color::SecondaryText, "Its address is /items/{id}." }
            Button { on_click: pop, "Back to the list" }
        }
    }
}
