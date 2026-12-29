use serde::{Deserialize, Serialize};
use uxide::rpc;

#[rpc::server]
use super::context::{App, Session};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct User {
    pub name: String,
}

/// Gives the token of a new session. An example needs no password; yours does:
/// https://k18k.github.io/uxide/guide/sessions.html
#[rpc::mutation]
pub async fn sign_in(app: App, name: String) -> rpc::Result<String> {
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err(rpc::Refusal::new(422, "Type your name").into());
    }
    Ok(app.db.start_session(User { name }).await?)
}

#[rpc::mutation]
pub async fn sign_out(session: Session) -> rpc::Result<()> {
    Ok(session.db.end_session(&session.token).await?)
}

#[rpc::query]
pub async fn me(session: Session) -> rpc::Result<User> {
    Ok(session.user)
}
