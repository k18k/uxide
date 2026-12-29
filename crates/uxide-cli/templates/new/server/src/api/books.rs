use serde::{Deserialize, Serialize};
use uxide::rpc;

#[rpc::server]
use super::context::App;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Book {
    pub id: u32,
    pub title: String,
    pub author: String,
    pub notes: String,
}

/// An error that the app has something to do about.
#[derive(Serialize, Deserialize, rpc::Error)]
pub enum AddError {
    NoTitle,
}

/// All books whose title or author contains the word.
#[rpc::query]
pub async fn list(app: App, word: Option<String>) -> rpc::Result<Vec<Book>> {
    let word = word.unwrap_or_default().to_lowercase();
    let fits = |book: &&Book| format!("{} {}", book.title, book.author).to_lowercase().contains(&word);
    Ok(app.books().iter().filter(fits).cloned().collect())
}

#[rpc::query]
pub async fn one(app: App, id: u32) -> rpc::Result<Book> {
    let book = app.books().iter().find(|book| book.id == id).cloned();
    Ok(book.ok_or_else(gone)?)
}

#[rpc::mutation]
pub async fn add(app: App, title: String, author: String) -> rpc::Result<Book, AddError> {
    if title.trim().is_empty() {
        return Err(AddError::NoTitle.into());
    }
    let mut books = app.books();
    let book = Book { id: books.len() as u32 + 1, title, author, notes: String::new() };
    books.push(book.clone());
    Ok(book)
}

#[rpc::mutation]
pub async fn set_notes(app: App, id: u32, notes: String) -> rpc::Result<Book> {
    let mut books = app.books();
    let book = books.iter_mut().find(|book| book.id == id).ok_or_else(gone)?;
    book.notes = notes;
    Ok(book.clone())
}

#[rpc::server]
fn gone() -> rpc::Refusal {
    rpc::Refusal::new(404, "This book is gone")
}
