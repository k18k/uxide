//! `uxide symbolicate`: names the functions and lines of a crash report.

use std::io::Write;
use std::process::{Command, Stdio};

use serde_json::Value;

use crate::android;
use crate::project::Project;
use crate::util::output;

/// `report` is a file with `CrashReport::json`.
pub fn run(report: &str) -> Result<(), String> {
    let project = Project::find()?;
    let text = std::fs::read_to_string(report).map_err(|error| format!("could not read {report}: {error}"))?;
    let report: Value = serde_json::from_str(&text)
        .map_err(|error| format!("this is not a report that `CrashReport::json` has written: {error}"))?;
    let field = |name: &str| report[name].as_str().unwrap_or_default();
    let (platform, version, build) =
        (field("platform"), field("version"), report["build"].as_u64().unwrap_or_default());
    println!("{platform}, version {version} ({build}), screen \"{}\"", field("screen"));
    println!("{}", field("message"));

    let addresses: Vec<&str> = report["addresses"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    if addresses.is_empty() {
        println!("The report has no addresses; the message is all that is known.");
        return Ok(());
    }
    let folder = project.symbols(version, build).join(platform);
    let (mut tool, symbols) = match platform {
        "ios" | "mac" => {
            let symbols = folder.join("App");
            let mut atos = Command::new("atos");
            // Apps begin at this address before the system moves them.
            atos.args(["-arch", "arm64", "-fullPath", "-inlineFrames", "-l", "0x100000000", "-o"]).arg(&symbols);
            let moved = |address: &&str| {
                let address = u64::from_str_radix(address.trim_start_matches("0x"), 16).unwrap_or_default();
                format!("{:#x}", address + 0x1_0000_0000)
            };
            atos.args(addresses.iter().map(moved));
            (atos, symbols)
        }
        "android" => {
            let name = match field("arch") {
                "arm" => "armeabi-v7a",
                "x86_64" => "x86_64",
                _ => "arm64-v8a",
            };
            let symbols = folder.join(format!("{name}.so"));
            let mut tool = Command::new(android::symbolizer()?);
            tool.args(["--demangle", "--pretty-print", "--obj"]).arg(&symbols).args(&addresses);
            (tool, symbols)
        }
        other => return Err(format!("there are no addresses to look up for `{other}`")),
    };
    if !symbols.is_file() {
        return Err(format!(
            "the names of version {version} ({build}) are not in {}. `uxide build` keeps them there: \
             use the computer that built it, or put the kept folder back.",
            symbols.display()
        ));
    }
    println!();
    let root = format!("{}/", project.workspace_root.display());
    // The way of the panic itself through the standard library says nothing.
    let noise = [
        "/rustlib/src/",
        "/library/std/",
        "/library/core/",
        "/library/alloc/",
        "/src/context.rs",
        "uxide::platform::",
        "uxide::release::",
        "_Unwind",
        "rust_",
        "deduplicated_symbol",
        "__rust",
    ];
    let mut lines = output(&mut tool)?;
    if platform != "android" {
        lines = readable(&lines).unwrap_or(lines);
    }
    for line in lines.lines().filter(|line| !line.trim().is_empty()) {
        if !noise.iter().any(|noise| line.contains(noise)) {
            println!("  {}", line.trim_end().replace(&root, ""));
        }
    }
    Ok(())
}

/// `atos` leaves the names as the compiler writes them.
fn readable(lines: &str) -> Option<String> {
    let mut filter = Command::new("xcrun")
        .arg("llvm-cxxfilt")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    filter.stdin.take()?.write_all(lines.as_bytes()).ok()?;
    let done = filter.wait_with_output().ok().filter(|done| done.status.success())?;
    String::from_utf8(done.stdout).ok()
}
