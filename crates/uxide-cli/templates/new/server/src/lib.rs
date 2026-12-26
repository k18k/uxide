//! A list with details, and the server behind it: `api.rs` describes the
//! addresses, the screens ask them, `server.rs` answers.

use uxide::prelude::*;

pub mod api;
mod details;
mod list;
#[cfg(not(any(target_os = "ios", target_os = "android", target_family = "wasm")))]
pub mod server;

use details::Details;
use list::{AddBook, Books};

/// The screens that have an address: for links, and for the address bar of a
/// browser.
#[derive(Route)]
pub enum Page {
    #[route("/")]
    Books,
    #[route("/books/{id}")]
    Book { id: u32 },
}

#[component]
fn App() -> impl IntoView {
    routes(
        || Page::Books,
        |page| match page {
            Page::Books => {}
            Page::Book { id } => push("Book", move || ux! { Details { id: id } }),
        },
    );
    ux! {
        Stack {
            title: "{{name}}",
            action: (icons::PLUS, "Add a book", || sheet(AddBook)),
            Books {}
        }
    }
}

#[uxide::main]
fn main() {
    // `uxide run` takes the server on your computer, see [run.env] in uxide.toml.
    // The app you ship takes the one under [values].
    http::set_base_url(&env("API_URL").unwrap_or(app_value!("server").into()));
    uxide::launch(App);
}

#[cfg(test)]
mod tests {
    use uxide::headless::Headless;

    use super::{App, server::service};

    #[test]
    fn a_book_opens_and_keeps_its_notes() {
        let (app, server) = (Headless::mount(App), service());
        app.answer_from(&server);
        app.click("Frankenstein");
        app.answer_from(&server);
        assert_eq!(app.address(), "/books/1");
        app.type_text("Notes", "Read it again");
        app.click("Save");
        app.answer_from(&server);
        app.back();
        app.click("Frankenstein");
        app.answer_from(&server);
        assert!(app.texts().contains(&"by Mary Shelley".to_string()));
    }

    #[test]
    fn a_new_book_is_in_the_list() {
        let (app, server) = (Headless::mount(App), service());
        app.answer_from(&server);
        app.click("Add a book");
        app.type_text("Title", "Dracula");
        app.type_text("Author", "Bram Stoker");
        app.click("Add");
        app.answer_from(&server);
        assert!(app.texts().contains(&"Dracula".to_string()));
    }

    #[test]
    fn the_server_says_why_it_refuses() {
        let (app, server) = (Headless::mount(App), service());
        app.answer_from(&server);
        app.click("Add a book");
        app.click("Add");
        app.answer_from(&server);
        assert_eq!(app.dialogs(), ["Not added: A book needs a title"]);
    }
}
