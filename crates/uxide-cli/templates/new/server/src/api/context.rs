//! What a procedure gets first. Its type says who may call. Add a `Session` with a middleware here
//! once people sign in: https://k18k.github.io/uxide/guide/sessions.html

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use uxide::rpc;

use super::books::Book;

/// Every request begins with this. Kept in memory, so everything new is gone when the server
/// stops. A database goes here.
#[rpc::root]
#[derive(Clone)]
pub struct App {
    books: Arc<Mutex<Vec<Book>>>,
}

impl App {
    pub fn connect() -> std::io::Result<App> {
        Ok(App { books: Arc::new(Mutex::new(first_books())) })
    }

    pub fn books(&self) -> MutexGuard<'_, Vec<Book>> {
        self.books.lock().unwrap_or_else(PoisonError::into_inner)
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
