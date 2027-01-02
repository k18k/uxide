//! Step 7: the same project is the server too.

#[rpc::server]
pub mod context;
pub mod todos;

use uxide::rpc;

rpc::router! { todos: { list, add } }
