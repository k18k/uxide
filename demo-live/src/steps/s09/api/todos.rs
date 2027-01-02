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

#[rpc::mutation]
pub async fn add(app: App, new: NewTodo) -> rpc::Result<Todo> {
    Ok(app.db.insert(new.title).await?)
}
