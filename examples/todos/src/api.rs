//! What the server can do. The app calls these functions; what is behind them is only in the server.

use uxide::rpc;

pub mod account;
pub mod todos;

#[rpc::server]
pub mod context;
#[rpc::server]
mod db;

// The way to a procedure is its address: `todos.list`.
rpc::router! {
    todos: { list, add, set_done, added },
    account: { sign_in, sign_out, me },
}
