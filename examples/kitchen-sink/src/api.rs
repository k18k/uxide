//! What the server can do. Everybody may call it, so nothing that somebody writes stays there or is shown
//! to people who did not ask for it.

use uxide::rpc;
use uxv::Uxv;

pub mod calls;
pub mod taps;

#[rpc::server]
pub mod context;
#[rpc::server]
use context::{App, Session};

#[derive(Debug, Clone, PartialEq, Uxv)]
pub struct Hello {
    pub text: String,
    /// The time of day at the server, in milliseconds since 1970.
    pub time: f64,
}

#[rpc::query]
pub async fn hello(app: App, name: String) -> rpc::Result<Hello> {
    let name: String = name.chars().take(40).collect();
    Ok(Hello { text: format!("Hello {name}, from Uxide {}", app.version), time: uxide::timestamp() })
}

#[derive(Debug, Clone, PartialEq, Uxv)]
pub struct Booking {
    #[uxv(min = 1, max = 40, server = is_free, label = "Name of the table")]
    pub table: String,
    #[uxv(email, label = "E-mail")]
    pub email: String,
    #[uxv(min = 1, max = 8, label = "People")]
    pub people: u32,
    #[uxv(label = "By the window")]
    pub window: bool,
}

/// Only the server knows which tables are taken.
#[rpc::server]
async fn is_free(table: &str, _app: &App) -> Result<(), String> {
    if table.trim().eq_ignore_ascii_case("one") { Err("Table One is taken".into()) } else { Ok(()) }
}

/// Keeps nothing.
#[rpc::mutation]
pub async fn book(_app: App, booking: Booking) -> rpc::Result<String> {
    Ok(format!("{} for {}", booking.table, booking.people))
}

/// Who has signed in. Without a token the server refuses it before it gets here.
#[rpc::query]
pub async fn me(session: Session) -> rpc::Result<String> {
    Ok(session.user)
}

rpc::router! {
    hello, book, me,
    taps: { all, tap, changed },
    calls: { send, heard },
}
