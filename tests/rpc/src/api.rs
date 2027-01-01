//! Every kind of code that is for the server alone, each with a text that is easy to find in a
//! program: `MARK-…`.

use uxide::rpc;
use uxv::Uxv;

#[rpc::server]
pub mod context;

#[rpc::server]
use context::Session;

#[derive(Debug, Uxv, rpc::Error)]
pub enum LockError {
    Wrong { tries: u32 },
}

#[rpc::query]
// The path in place of an import: this argument is not in the app.
pub async fn unlock(app: context::App, word: String) -> rpc::Result<u32, LockError> {
    if word != std::hint::black_box("MARK-query") && word != app.word {
        return Err(LockError::Wrong { tries: 3 }.into());
    }
    Ok(7)
}

/// Its rule needs the server, and the type is in the app.
#[derive(Debug, Clone, Uxv)]
pub struct Name {
    #[uxv(min = 1, server = is_free)]
    pub name: String,
}

#[rpc::server]
async fn is_free(name: &str, app: &context::App) -> Result<(), String> {
    if name == app.word { Err(marked("MARK-rule".into())) } else { Ok(()) }
}

#[rpc::mutation]
pub async fn rename(app: context::App, name: Name) -> rpc::Result<String> {
    drop(app);
    Ok(name.name)
}

#[rpc::mutation(max_body = "MARK-limit".len() * 100)]
pub async fn write(session: Session, text: String) -> rpc::Result<String> {
    Ok(marked(format!("{} {text}", session.user)))
}

/// Every second, third or later number, as long as somebody listens.
#[rpc::subscription]
pub async fn numbers(session: Session, step: u32) -> rpc::Result<rpc::Feed<u32>> {
    std::hint::black_box("MARK-subscription");
    Ok(session.numbers.feed_of(move |number| number % step == 0))
}

#[rpc::server]
fn marked(text: String) -> String {
    format!("{text} {}", std::hint::black_box("MARK-function"))
}

rpc::router! { unlock, rename, write, numbers }
