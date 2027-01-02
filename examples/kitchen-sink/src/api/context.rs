//! What every procedure begins with.

use std::sync::{Arc, Mutex};

use uxide::rpc;

use super::calls::Note;
use super::taps::Taps;

/// What signing in gives to everybody: there is nothing to protect.
pub const TOKEN: &str = "kitchen-sink-guest";

#[rpc::root]
#[derive(Clone)]
pub struct App {
    pub version: &'static str,
    pub taps: Arc<Mutex<Taps>>,
    pub changed: rpc::Topic<Taps>,
    pub notes: rpc::Topic<Note>,
}

impl Default for App {
    fn default() -> Self {
        App {
            version: env!("CARGO_PKG_VERSION"),
            taps: Arc::default(),
            changed: rpc::Topic::new(),
            notes: rpc::Topic::new(),
        }
    }
}

pub struct Session {
    pub user: String,
}

#[rpc::middleware]
async fn session(_app: App, request: &rpc::Request) -> rpc::Result<Session> {
    match request.bearer() {
        Some(TOKEN) => Ok(Session { user: "Guest".into() }),
        _ => Err(rpc::Refusal::new(401, "Sign in first").into()),
    }
}
