//! Builds the packages that the app carries, as a patch would bring them.

use std::path::Path;
use std::process::Command;

fn main() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
    for source in [
        "app",
        "tour",
        "package",
        "patch",
        "macros",
        "protocol",
        "../../../crates/uxide/src",
        "../../../examples/tour/src",
    ] {
        println!("cargo::rerun-if-changed={folder}/{source}");
    }
    let out = std::env::var("OUT_DIR").expect("Cargo sets it");
    let mut cargo = Command::new(std::env::var("CARGO").expect("Cargo sets it"));
    // What Cargo and Xcode say about this build is wrong for the other one.
    for (name, _) in std::env::vars() {
        if name.starts_with("CARGO_") || ["RUSTFLAGS", "RUSTC", "SDKROOT", "TARGET", "HOST"].contains(&name.as_str()) {
            cargo.env_remove(name);
        }
    }
    let built = cargo
        .args(["build", "--release", "-p", "app", "-p", "tour-screens", "--target", "wasm32-wasip1", "--target-dir"])
        // Not the folder that waits for this script to end.
        .arg(Path::new(folder).join("target/packages"))
        .current_dir(folder)
        .status()
        .expect("Cargo is there");
    assert!(built.success(), "the packages could not be built");
    for name in ["app", "tour_screens"] {
        let package = Path::new(folder).join(format!("target/packages/wasm32-wasip1/release/{name}.wasm"));
        std::fs::copy(package, Path::new(&out).join(format!("{name}.wasm"))).expect("Cargo has built it");
    }
}
