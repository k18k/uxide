//! What the app and its server agree on. Rename a field here, and both stop
//! compiling until they know the new name.

use serde::{Deserialize, Serialize};
use uxide::endpoint;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Todo {
    pub id: u32,
    pub title: String,
    pub done: bool,
}

#[endpoint(GET, "/todos")]
pub fn todos(open_only: bool) -> Vec<Todo>;

#[endpoint(POST, "/todos")]
pub fn add_todo(title: String) -> Todo;

#[endpoint(PUT, "/todos/{id}/done")]
pub fn set_done(id: u32, done: bool) -> Todo;
