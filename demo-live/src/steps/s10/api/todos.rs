use uxide::rpc;
use uxv::Uxv;

#[rpc::server]
use super::context::App;

#[derive(Uxv, Clone, PartialEq, Debug)]
pub struct Todo {
    pub id: u32,
    pub title: String,
}

#[derive(Uxv)]
pub struct NewTodo {
    #[uxv(min = 1, max = 80)]
    pub title: String,
}

#[rpc::query]
pub async fn list(app: App) -> rpc::Result<Vec<Todo>> {
    Ok(app.db.todos().await?)
}

#[rpc::subscription]
pub async fn added(app: App) -> rpc::Result<rpc::Feed<Todo>> {
    Ok(app.todos.feed_of(|_| true))
}

#[rpc::mutation]
pub async fn add(app: App, new: NewTodo) -> rpc::Result<Todo> {
    let todo = app.db.insert(new.title).await?;
    app.todos.send(todo.clone());
    Ok(todo)
}
