//! The server of the steps. `STEP=7` and `STEP=9` are as far as it was there; without it, all of it.

use todos::steps::{s07, s09, s10};

fn main() -> std::io::Result<()> {
    let router = match std::env::var("STEP").as_deref() {
        Ok("7") => s07::api::router(s07::api::context::App::start()),
        Ok("9") => s09::api::router(s09::api::context::App::start()),
        _ => s10::api::router(s10::api::context::App::start()),
    };
    uxide::server::run_blocking(router, "127.0.0.1:8080")
}
