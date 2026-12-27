//! Builds packages for the tests, as `uxide` does.

use std::process::Command;
use std::sync::Mutex;

/// The package `name` of a crate.
pub fn package(of: &str, name: &str, features: &str) -> Vec<u8> {
    // Several from one crate are built to the same path.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|broken| broken.into_inner());
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
    let built = Command::new(env!("CARGO"))
        .args(["build", "--quiet", "--release", "--locked", "-p", of, "--features", features])
        .args(["--target", "wasm32-wasip1", "--target-dir", "target/packages"])
        .env("UXIDE_PACKAGE", name)
        .current_dir(folder)
        .status()
        .expect("Cargo is there");
    assert!(built.success(), "`rustup target add wasm32-wasip1` may be missing");
    let file = format!("{folder}/target/packages/wasm32-wasip1/release/{}.wasm", of.replace('-', "_"));
    std::fs::read(file).expect("Cargo has built it")
}
