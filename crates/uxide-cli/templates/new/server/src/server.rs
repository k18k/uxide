//! The server's side: what each address does. `main.rs` puts it on the network.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use uxide::{Refusal, Service};

use crate::api::{Book, add_book, book, books, set_notes};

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
    let shelf = Shelf(Arc::new(Mutex::new(first_books())));
    let (all, one, new, noted) = (shelf.clone(), shelf.clone(), shelf.clone(), shelf);
    Service::new()
        .on(books::serve(move |word: Option<String>| {
            let shelf = all.clone();
            async move {
                let word = word.unwrap_or_default().to_lowercase();
                let fits = |book: &&Book| format!("{} {}", book.title, book.author).to_lowercase().contains(&word);
                Ok(shelf.books().iter().filter(fits).cloned().collect())
            }
        }))
        .on(book::serve(move |id| {
            let shelf = one.clone();
            async move { shelf.books().iter().find(|book| book.id == id).cloned().ok_or_else(gone) }
        }))
        .on(add_book::serve(move |title: String, author: String| {
            let shelf = new.clone();
            async move {
                if title.trim().is_empty() {
                    return Err(Refusal::new(422, "A book needs a title"));
                }
                let mut books = shelf.books();
                let book = Book { id: books.len() as u32 + 1, title, author, notes: String::new() };
                books.push(book.clone());
                Ok(book)
            }
        }))
        .on(set_notes::serve(move |id, notes| {
            let shelf = noted.clone();
            async move {
                let mut books = shelf.books();
                let book = books.iter_mut().find(|book| book.id == id).ok_or_else(gone)?;
                book.notes = notes;
                Ok(book.clone())
            }
        }))
}

fn gone() -> Refusal {
    Refusal::new(404, "This book is gone")
}
