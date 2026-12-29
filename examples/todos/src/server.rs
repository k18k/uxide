//! The server's side: what each address does. `main.rs` puts it on the network.

use std::sync::{Arc, Mutex, PoisonError};

use uxide::{Layer, Refusal, Service};

use crate::api::{Handlers, Todo, add_todo, set_done, todos};

/// Kept in memory, so they are gone when the server stops.
type Todos = Arc<Mutex<Vec<Todo>>>;

pub fn service() -> Service {
    let public = Layer::with(Todos::default());
    Handlers {
        todos: todos::serve_in(&public, async |all: Todos, open_only| {
            let all = all.lock().unwrap_or_else(PoisonError::into_inner);
            Ok(all.iter().filter(|todo| !open_only || !todo.done).cloned().collect())
        }),
        add_todo: add_todo::serve_in(&public, async |all: Todos, title: String| {
            let title = title.trim().to_string();
            if title.is_empty() {
                return Err(Refusal::new(422, "A todo needs a title"));
            }
            let mut all = all.lock().unwrap_or_else(PoisonError::into_inner);
            let todo = Todo { id: all.len() as u32 + 1, title, done: false };
            all.push(todo.clone());
            Ok(todo)
        }),
        set_done: set_done::serve_in(&public, async |all: Todos, id, done| {
            let mut all = all.lock().unwrap_or_else(PoisonError::into_inner);
            let todo = all.iter_mut().find(|todo| todo.id == id);
            let todo = todo.ok_or_else(|| Refusal::new(404, "This todo is gone"))?;
            todo.done = done;
            Ok(todo.clone())
        }),
    }
    .service()
}
