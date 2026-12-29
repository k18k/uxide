//! What the server can do. The app calls these functions; what is behind them is only in the server.

use uxide::rpc;

pub mod books;

#[rpc::server]
pub mod context;

// The way to a procedure is its address: `books.list`.
rpc::router! {
    books: { list, one, add, set_notes },
}
