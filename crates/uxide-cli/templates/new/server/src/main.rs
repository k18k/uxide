//! The server. `uxide run` starts it with the app, and `cargo run` alone.

use {{lib}}::api::{self, context::App};

fn main() -> std::io::Result<()> {
    // Pages of any address may ask. Name your own instead: https://app.example.com
    let router = api::router(App::connect()?).allow_origin("*");
    // Behind something that speaks HTTPS, for more than your own network.
    let address = std::env::var("ADDRESS").unwrap_or("127.0.0.1:8080".into());
    uxide::server::run_blocking(router, address)
}
