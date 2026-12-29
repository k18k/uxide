//! What the app and its server agree on. Rename a field here, and both stop
//! compiling until they know the new name.

use uxide::endpoints;

pub use described::*;

// One module, so that a server without a handler for one of them does not compile.
#[endpoints]
mod described {
    use serde::{Deserialize, Serialize};
    use uxide::endpoint;

    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    pub struct Book {
        pub id: u32,
        pub title: String,
        pub author: String,
        pub notes: String,
    }

    /// All books whose title or author contains the word.
    #[endpoint(GET, "/books")]
    pub fn books(word: Option<String>) -> Vec<Book>;

    #[endpoint(GET, "/books/{id}")]
    pub fn book(id: u32) -> Book;

    #[endpoint(POST, "/books")]
    pub fn add_book(title: String, author: String) -> Book;

    #[endpoint(PUT, "/books/{id}/notes")]
    pub fn set_notes(id: u32, notes: String) -> Book;
}
