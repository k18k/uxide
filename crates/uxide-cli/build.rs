//! The version that this command says it is. One built from a branch has the number of the last release, so it
//! says its commit too: `0.11.0+20a09b0`.

use std::path::Path;
use std::process::Command;

fn main() {
    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_default();
    // Cargo puts this file into every package for crates.io.
    let is_published = Path::new(".cargo_vcs_info.json").exists();
    let commit = if is_published { None } else { git(&["rev-parse", "--short", "HEAD"]) };
    let version = commit.map_or(version.clone(), |commit| format!("{version}+{commit}"));
    println!("cargo::rustc-env=UXIDE_VERSION={version}");
    println!("cargo::rerun-if-changed=build.rs");
    // Grows with every commit and every change of the branch.
    if !is_published && let Some(log) = git(&["rev-parse", "--git-path", "logs/HEAD"]) {
        println!("cargo::rerun-if-changed={log}");
    }
}

fn git(arguments: &[&str]) -> Option<String> {
    let answer = Command::new("git").args(arguments).output().ok()?;
    let text = String::from_utf8(answer.stdout).ok()?.trim().to_string();
    (answer.status.success() && !text.is_empty()).then_some(text)
}
