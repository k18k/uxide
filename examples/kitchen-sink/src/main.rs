//! The server: the procedures of `api` on port 8793, and files, a socket and a page to sign in on 8794.
//! `uxide run` starts it with the app. On uxide.dev both are behind one address, see the README.

use kitchen_sink::api::{self, context::App};

mod files;

fn main() -> std::io::Result<()> {
    let host = std::env::var("HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let files = files::address(&host);
    std::thread::spawn(move || {
        if let Err(error) = files::run(files) {
            eprintln!("error: no files and no socket on {files}: {error}");
            std::process::exit(1);
        }
    });
    // Pages of any address may ask: there is nothing to protect.
    let router = api::router(App::default()).allow_origin("*").max_streams(8, 400);
    uxide::server::run_blocking(router, (host.as_str(), 8793))
}
