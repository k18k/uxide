//! Step 10, and the server of all steps after it.

#[rpc::server]
pub mod context;
pub mod todos;

use uxide::rpc;

rpc::router! { todos: { list, added, add } }
