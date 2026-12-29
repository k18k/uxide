use serde::{Deserialize, Serialize};
use uxide::rpc;

#[rpc::server]
use super::context::{App, Session};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Todo {
    pub id: u32,
    pub owner: String,
    pub title: String,
    pub done: bool,
}

/// What the app has something to say about.
#[derive(Serialize, Deserialize, rpc::Error)]
pub enum AddError {
    Empty,
    TooLong { most: usize },
}

#[rpc::query]
pub async fn list(app: App, open_only: bool) -> rpc::Result<Vec<Todo>> {
    Ok(app.db.todos(open_only).await?)
}

#[rpc::mutation]
pub async fn add(session: Session, title: String) -> rpc::Result<Todo, AddError> {
    const MOST: usize = 80;
    let title = title.trim().to_string();
    if title.is_empty() {
        return Err(AddError::Empty.into());
    }
    if title.chars().count() > MOST {
        return Err(AddError::TooLong { most: MOST }.into());
    }
    let todo = session.db.insert(&session.user, title).await?;
    session.todos.send(todo.clone());
    Ok(todo)
}

#[rpc::mutation]
pub async fn set_done(session: Session, id: u32, done: bool) -> rpc::Result<Todo> {
    let todo = session.db.set_done(&session.user, id, done).await?;
    Ok(todo.ok_or(rpc::Refusal::new(404, "This is not one of your todos"))?)
}

/// Every new todo of this user, also from another device.
#[rpc::subscription]
pub async fn added(session: Session) -> rpc::Result<rpc::Feed<Todo>> {
    Ok(session.todos.feed_of(move |todo| todo.owner == session.user.name))
}
