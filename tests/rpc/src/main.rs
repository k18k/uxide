//! The server of the test. Its streams end every second, so that the app has to come back.

use std::time::Duration;

use rpc_app::api::{self, context::App};

fn main() -> std::io::Result<()> {
    let router = api::router(App::start()).stream_time(Duration::from_secs(1)).allow_origin("*");
    uxide::server::run_blocking(router, "127.0.0.1:8791")
}
