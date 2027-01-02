//! Step 13: the screen of step 11 takes a photo.

use uxide::prelude::*;

#[allow(unused_variables)]
#[component]
fn Detail(id: u32) -> impl IntoView {
    let photo = signal(None::<PickedFile>);
    ux! {
        View {
            gap: 12,
            Button {
                on_click: move || {
                    take_photo(move |file| {
                        photo.set(Some(file))
                    })
                },
                "Add a photo"
            }
            if let Some(file) = photo.get() {
                Image {
                    source: file.url.clone(),
                    height: 160,
                    alt: "Photo for this todo",
                }
            }
        }
    }
}

#[component]
pub fn App() -> impl IntoView {
    ux! { Stack { title: "Todo", Detail { id: 1u32 } } }
}

pub fn show() -> impl IntoView {
    ux! { App {} }
}
