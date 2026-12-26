use uxide::prelude::*;

use crate::Page;
use crate::api::{Book, add_book, books};

#[component]
pub fn Books() -> impl IntoView {
    let word = signal(String::new());
    let found = query_endpoint(move || books(Some(word.get()).filter(|word| !word.is_empty())));
    ux! {
        ScrollView {
            padding: 16,
            gap: 12,
            on_refresh: move || found.refetch(),
            refreshing: move || found.fetching(),
            TextInput { value: word, placeholder: "Search" }
            match found.get() {
                Load::Loading => { Spinner {} }
                Load::Failed(error) => {
                    Text { color: Color::Danger, "{error}" }
                    Button { on_click: move || found.refetch(), "Try again" }
                }
                Load::Ready(all) if all.is_empty() => {
                    Text { color: Color::SecondaryText, "Nothing here yet." }
                }
                Load::Ready(all) => {
                    for book in all { key: book.id, Item { book } }
                }
            }
        }
    }
}

#[component]
fn Item(book: Book) -> impl IntoView {
    let Book { id, title, author, .. } = book;
    ux! {
        View {
            padding: 16,
            gap: 4,
            corner_radius: 12,
            background: Color::Surface,
            on_click: move || go(Page::Book { id }),
            Text { weight: Weight::Semibold, "{title}" }
            Text { color: Color::SecondaryText, "{author}" }
        }
    }
}

#[component]
pub fn AddBook() -> impl IntoView {
    let (title, author) = (signal(String::new()), signal(String::new()));
    ux! {
        View {
            padding: 24,
            gap: 16,
            Text { font_size: 20, bold: true, "A new book" }
            TextInput { value: title, placeholder: "Title" }
            TextInput { value: author, placeholder: "Author" }
            Button {
                on_click: async move || match add_book(title.get(), author.get()).await {
                    Ok(_) => {
                        invalidate("/books");
                        dismiss();
                    }
                    Err(error) => alert("Not added", &error),
                },
                "Add"
            }
        }
    }
}
