//! The server, on port 8790. `uxide run` starts it with the app, and `cargo run -p todos` alone.

fn main() -> std::io::Result<()> {
    // Pages of any address may ask.
    uxide::server::run_blocking(todos::server::service().allow_origin("*"), "127.0.0.1:8790")
}
