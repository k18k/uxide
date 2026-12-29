//! What a procedure gets first. Its type says who may call: one that takes a `Session` is only for
//! those who have signed in.

use uxide::rpc;

use super::account::User;
use super::db::Db;
use super::todos::Todo;

/// Every request begins with this.
#[rpc::root]
#[derive(Clone)]
pub struct App {
    pub db: Db,
    pub todos: rpc::Topic<Todo>,
}

impl App {
    pub fn connect() -> std::io::Result<App> {
        Ok(App { db: Db::default(), todos: rpc::Topic::new() })
    }
}

pub struct Session {
    pub db: Db,
    pub todos: rpc::Topic<Todo>,
    pub user: User,
    pub token: String,
}

#[rpc::middleware]
async fn session(app: App, request: &rpc::Request) -> rpc::Result<Session> {
    let token = request.bearer().ok_or(rpc::Refusal::new(401, "Sign in first"))?;
    let user = app.db.user_by_token(token).await?.ok_or(rpc::Refusal::new(401, "Sign in again"))?;
    Ok(Session { db: app.db, todos: app.todos, user, token: token.to_string() })
}
