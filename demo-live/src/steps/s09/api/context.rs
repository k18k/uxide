//! What the server has: here a list in its memory, in place of a database.

use std::sync::{Arc, Mutex};

use uxide::rpc;

use super::todos::Todo;

#[rpc::root]
#[derive(Clone)]
pub struct App {
    pub db: Db,
    pub todos: rpc::Topic<Todo>,
}

impl App {
    pub fn start() -> App {
        let db = Db::default();
        for title in ["Buy milk", "Call Ada"] {
            db.add(title);
        }
        App { db, todos: rpc::Topic::new() }
    }
}

#[derive(Clone, Default)]
pub struct Db(Arc<Mutex<Vec<Todo>>>);

impl Db {
    pub fn add(&self, title: &str) -> Todo {
        let mut all = self.0.lock().unwrap();
        let todo = Todo { id: all.len() as u32 + 1, title: title.to_string() };
        all.push(todo.clone());
        todo
    }

    pub async fn todos(&self) -> std::io::Result<Vec<Todo>> {
        Ok(self.0.lock().unwrap().clone())
    }

    pub async fn insert(&self, title: String) -> std::io::Result<Todo> {
        Ok(self.add(&title))
    }
}
