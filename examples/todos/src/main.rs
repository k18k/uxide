//! The server, on port 8790. `uxide run` starts it with the app, and `cargo run -p todos` alone.

use todos::api::{self, context::App};

fn main() -> std::io::Result<()> {
    // Pages of any address may ask.
    let router = api::router(App::connect()?).allow_origin("*");
    uxide::server::run_blocking(router, "127.0.0.1:8790")
}
