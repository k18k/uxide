//! `cargo run -p todos` starts the server on port 8790.

fn main() -> std::io::Result<()> {
    // Pages of any address may ask.
    uxide::server::run_blocking(todos::server::service().allow_origin("*"), "127.0.0.1:8790")
}
