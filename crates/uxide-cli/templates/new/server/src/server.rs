//! The server's side: what each address does. `main.rs` puts it on the network.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use uxide::{Layer, Refusal, Service};

use crate::api::{Book, Handlers, add_book, book, books, set_notes};

/// Kept in memory, so everything new is gone when the server stops. A database
/// goes here.
#[derive(Clone)]
struct Shelf(Arc<Mutex<Vec<Book>>>);

impl Shelf {
    fn books(&self) -> MutexGuard<'_, Vec<Book>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn first_books() -> Vec<Book> {
    let books = [("Frankenstein", "Mary Shelley"), ("Solaris", "Stanisław Lem"), ("Emma", "Jane Austen")];
    let book = |(index, (title, author)): (usize, (&str, &str))| Book {
        id: index as u32 + 1,
        title: title.into(),
        author: author.into(),
        notes: String::new(),
    };
    books.into_iter().enumerate().map(book).collect()
}

pub fn service() -> Service {
    // Who may call an endpoint, and what its handler gets first. Add `signed_in` here once
    // people sign in: https://k18k.github.io/uxide/guide/sessions.html
    let public = Layer::with(Shelf(Arc::new(Mutex::new(first_books()))));
    Handlers {
        books: books::serve_in(&public, async |shelf, word: Option<String>| {
            let word = word.unwrap_or_default().to_lowercase();
            let fits = |book: &&Book| format!("{} {}", book.title, book.author).to_lowercase().contains(&word);
            Ok(shelf.books().iter().filter(fits).cloned().collect())
        }),
        book: book::serve_in(&public, async |shelf, id| {
            shelf.books().iter().find(|book| book.id == id).cloned().ok_or_else(gone)
        }),
        add_book: add_book::serve_in(&public, async |shelf, title: String, author| {
            if title.trim().is_empty() {
                return Err(Refusal::new(422, "A book needs a title"));
            }
            let mut books = shelf.books();
            let book = Book { id: books.len() as u32 + 1, title, author, notes: String::new() };
            books.push(book.clone());
            Ok(book)
        }),
        set_notes: set_notes::serve_in(&public, async |shelf, id, notes| {
            let mut books = shelf.books();
            let book = books.iter_mut().find(|book| book.id == id).ok_or_else(gone)?;
            book.notes = notes;
            Ok(book.clone())
        }),
    }
    .service()
}

fn gone() -> Refusal {
    Refusal::new(404, "This book is gone")
}
