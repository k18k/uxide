//! Stands for a database: it is in memory, so everything is gone when the server stops.

use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};
use std::io::Result;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::account::User;
use super::todos::Todo;

#[derive(Default)]
struct Tables {
    todos: Vec<Todo>,
    /// By the token.
    sessions: HashMap<String, User>,
}

#[derive(Clone, Default)]
pub struct Db(Arc<Mutex<Tables>>);

impl Db {
    fn tables(&self) -> MutexGuard<'_, Tables> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub async fn todos(&self, open_only: bool) -> Result<Vec<Todo>> {
        Ok(self.tables().todos.iter().filter(|todo| !open_only || !todo.done).cloned().collect())
    }

    pub async fn insert(&self, user: &User, title: String) -> Result<Todo> {
        let todos = &mut self.tables().todos;
        let todo = Todo { id: todos.len() as u32 + 1, owner: user.name.clone(), title, done: false };
        todos.push(todo.clone());
        Ok(todo)
    }

    /// The todo as it is now, or `None` if this user has none with the number.
    pub async fn set_done(&self, user: &User, id: u32, done: bool) -> Result<Option<Todo>> {
        let mut tables = self.tables();
        let todo = tables.todos.iter_mut().find(|todo| todo.id == id && todo.owner == user.name);
        Ok(todo.map(|todo| {
            todo.done = done;
            todo.clone()
        }))
    }

    pub async fn start_session(&self, user: User) -> Result<String> {
        // Good enough for an example. Take 32 bytes of the crate `getrandom` for yours.
        let token: String = (0..4).map(|part| format!("{:016x}", RandomState::new().hash_one(part))).collect();
        self.tables().sessions.insert(token.clone(), user);
        Ok(token)
    }

    pub async fn user_by_token(&self, token: &str) -> Result<Option<User>> {
        Ok(self.tables().sessions.get(token).cloned())
    }

    pub async fn end_session(&self, token: &str) -> Result<()> {
        self.tables().sessions.remove(token);
        Ok(())
    }
}
