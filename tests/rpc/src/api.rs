//! Every kind of code that is for the server alone, each with a text that is easy to find in a
//! program: `MARK-…`.

use serde::{Deserialize, Serialize};
use uxide::rpc;

#[rpc::server]
pub mod context;

#[rpc::server]
use context::Session;

#[derive(Debug, Serialize, Deserialize, rpc::Error)]
pub enum LockError {
    Wrong { tries: u32 },
}

#[rpc::query]
// The path in place of an import: this argument is not in the app.
pub async fn unlock(app: context::App, password: String) -> rpc::Result<u32, LockError> {
    if password != std::hint::black_box("MARK-query") && password != app.password {
        return Err(LockError::Wrong { tries: 3 }.into());
    }
    Ok(7)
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

rpc::router! { unlock, write, numbers }
