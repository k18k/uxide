use uxide::prelude::*;

use crate::api::{Book, book, set_notes};

#[component]
pub fn Details(id: u32) -> impl IntoView {
    let found = query_endpoint(move || book(id));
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
    ux! {
        View {
            gap: 16,
            Text { font_size: 24, bold: true, "{title}" }
            Text { color: Color::SecondaryText, "by {author}" }
            TextInput { value: notes, placeholder: "Notes", multiline: true }
            Button {
                on_click: async move || match set_notes(id, notes.get()).await {
                    Ok(_) => invalidate("/books"),
                    Err(error) => alert("Not saved", &error),
                },
                "Save"
            }
        }
    }
}
