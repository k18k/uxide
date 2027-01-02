//! Step 9: the server checks what comes.

#[rpc::server]
pub mod context;
pub mod todos;

use uxide::rpc;

rpc::router! { todos: { list, add } }
