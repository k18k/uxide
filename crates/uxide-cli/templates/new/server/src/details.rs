use uxide::prelude::*;
use uxide::rpc::{mutation, query};

use crate::api;
use crate::api::books::Book;

#[component]
pub fn Details(id: u32) -> impl IntoView {
    let found = query(move || api::books::one(id));
    ux! {
        ScrollView {
            padding: 24,
            gap: 16,
            match found.get() {
                Load::Loading => { Spinner {} }
                Load::Failed(error) => { Text { color: Color::Danger, "{error}" } }
                Load::Ready(book) => { Facts { book } }
            }
        }
    }
}

#[component]
fn Facts(book: Book) -> impl IntoView {
    let Book { id, title, author, notes } = book;
    let notes = signal(notes);
    let save = mutation(api::books::set_notes);
    ux! {
        View {
            gap: 16,
            Text { font_size: 24, bold: true, "{title}" }
            Text { color: Color::SecondaryText, "by {author}" }
            TextInput { value: notes, placeholder: "Notes", multiline: true }
            Button {
                disabled: save.is_running(),
                on_click: move || save.run((id, notes.get())).then(|result| match result {
                    Ok(_) => invalidate(api::books::one),
                    Err(error) => alert("Not saved", &error),
                }),
                "Save"
            }
        }
    }
}
