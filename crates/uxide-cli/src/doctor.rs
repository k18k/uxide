//! `uxide doctor`: is everything there that the app's platforms need?

use std::path::Path;
use std::process::Command;

use crate::project::{Platform, Project};
use crate::util::output;
use crate::{android, clean, elf, gtk, icons, ios, web, windows};

/// The version of Rust that Uxide needs, as in its Cargo.toml.
const RUST: &str = env!("CARGO_PKG_RUST_VERSION");
/// What the Android build tools need.
const JAVA: u32 = 17;

/// Collects the answers, and prints them as they come.
#[derive(Default)]
struct Report {
    missing: usize,
}

impl Report {
    fn good(&self, what: &str) {
        println!("✓ {what}");
    }

    /// Works without it, but it is good to know.
    fn note(&self, what: &str) {
        println!("• {what}");
    }

    fn bad(&mut self, what: &str) {
        self.missing += 1;
        println!("✗ {what}");
    }

    fn check(&mut self, answer: Result<String, String>) {
        match answer {
            Ok(what) => self.good(&what),
            Err(what) => self.bad(&what),
        }
    }
}

/// The numbers of a version, such as `1.88` in `rustc 1.88.0 (…)`.
pub fn version(text: &str) -> Vec<u32> {
    let starts = |word: &&str| word.starts_with(|first: char| first.is_ascii_digit());
    let word = text.split([' ', '"', '\n']).find(starts).unwrap_or_default();
    word.split(['.', '-', '+', '_']).map_while(|part| part.parse().ok()).collect()
}

fn rust() -> Result<String, String> {
    let how = "https://rustup.rs";
    let found = output(Command::new("rustc").arg("--version")).map_err(|_| format!("Rust was not found: {how}"))?;
    if version(&found) < version(RUST) {
        return Err(format!("{} is too old, Uxide needs {RUST}: rustup update", found.trim()));
    }
    Ok(found.trim().to_string())
}

fn targets(platforms: &[Platform]) -> Option<String> {
    let installed = output(Command::new("rustup").args(["target", "list", "--installed"])).ok()?;
    let needed = platforms.iter().filter_map(|platform| match platform {
        Platform::Ios => Some(ios::SIMULATOR_TARGET),
        Platform::Android => Some(android::CHECK_TARGET),
        Platform::Web => Some(web::TARGET),
        // Built with what Rust is installed for.
        Platform::Gtk | Platform::Windows => None,
        Platform::Mac => Some(ios::MAC_TARGET),
    });
    let missing: Vec<_> = needed.filter(|target| !installed.lines().any(|line| line.trim() == *target)).collect();
    (!missing.is_empty()).then(|| format!("The first build installs these Rust targets: {}", missing.join(", ")))
}

fn xcode() -> Result<String, String> {
    if !cfg!(target_os = "macos") {
        return Err("iOS apps can only be built on a Mac".to_string());
    }
    let found = output(Command::new("xcodebuild").arg("-version")).map_err(|error| {
        format!(
            "Xcode does not work: install it from the App Store, open it once, and choose it with \
             `sudo xcode-select -s /Applications/Xcode.app` ({})",
            error.lines().next().unwrap_or_default()
        )
    })?;
    Ok(found.lines().next().unwrap_or("Xcode").to_string())
}

fn simulator() -> Result<String, String> {
    let how = "in Xcode, under Settings > Components";
    let devices = ios::simulators().map_err(|_| format!("No iOS simulator: get one {how}"))?;
    match devices.iter().find(|(_, _, runs)| *runs).or(devices.first()) {
        Some((name, _, _)) => Ok(format!("{} iOS simulators, such as {name}", devices.len())),
        None => Err(format!("No iOS simulator: get one {how}")),
    }
}

fn java() -> Result<String, String> {
    let how = "install a JDK, for example from https://adoptium.net, or set JAVA_HOME to the one in Android Studio";
    let program = std::env::var("JAVA_HOME").map_or("java".to_string(), |home| format!("{home}/bin/java"));
    // It answers on the wrong stream.
    let answer = Command::new(program).arg("-version").output().ok().filter(|answer| answer.status.success());
    let answer = answer.ok_or_else(|| format!("Java was not found: {how}"))?;
    let found = version(&String::from_utf8_lossy(&answer.stderr)).first().copied().unwrap_or(0);
    if found < JAVA {
        return Err(format!("Java {found} is too old, Android needs {JAVA}: {how}"));
    }
    Ok(format!("Java {found}"))
}

/// Whether the NDK can make libraries for memory pages of 16 KB, which Google
/// Play asks for: it links an empty one and looks.
fn pages(ndk: &Path, tools: &Path) -> Result<String, String> {
    let name = ndk.file_name().unwrap_or_default().to_string_lossy();
    let library = std::env::temp_dir().join(format!("uxide-pages-{}.so", std::process::id()));
    let linked = output(
        Command::new(tools.join("aarch64-linux-android26-clang"))
            .args(["-shared", "-nostdlib", "-x", "c", "/dev/null", "-o"])
            .arg(&library)
            .args(elf::LINK_ARGS),
    );
    let contents = std::fs::read(&library).unwrap_or_default();
    let _ = std::fs::remove_file(&library);
    linked.map_err(|error| format!("The Android NDK {name} does not work: {error}"))?;
    match elf::problem(&contents) {
        Some(_) => Err(format!(
            "The Android NDK {name} cannot build for memory pages of 16 KB, which Google Play asks for: install a newer \
             one in Android Studio"
        )),
        None => Ok(format!("Android NDK {name}, for memory pages of 4 and 16 KB")),
    }
}

/// The version of `uxide` in a Cargo.lock.
pub fn locked(lock: &str) -> Option<String> {
    lock.split("[[package]]")
        .find(|package| package.contains("name = \"uxide\"\n"))
        .and_then(|package| package.lines().find_map(|line| line.strip_prefix("version = \"")))
        .map(|version| version.trim_end_matches('"').to_string())
}

/// Compares this command with the framework in the app. They are made for each
/// other: the native half of the framework comes with the command.
pub fn versions(project: &Project) -> Result<String, String> {
    let own = env!("CARGO_PKG_VERSION");
    let lock = std::fs::read_to_string(project.workspace_root.join("Cargo.lock")).unwrap_or_default();
    match locked(&lock) {
        Some(used) if used != own => {
            let how = if version(&used) > version(own) {
                format!("cargo install uxide-cli@{used}")
            } else {
                format!("cargo update -p uxide --precise {own}")
            };
            Err(format!("This command is {own}, but the app uses uxide {used}: {how}"))
        }
        _ => Ok(format!("uxide {own}, the command and the app")),
    }
}

pub fn run() -> Result<(), String> {
    let mut report = Report::default();
    let project = Project::find();
    report.check(rust());

    let platforms = match &project {
        Ok(project) => {
            report.check(versions(project));
            match icons::load(project) {
                Ok(_) => report.good("uxide.toml, with its icon"),
                Err(error) => report.bad(&error),
            }
            project.config.app.platforms.clone()
        }
        Err(error) => {
            report.note(&format!(
                "Not in an app, so checking for all platforms ({})",
                error.lines().next().unwrap_or("")
            ));
            vec![Platform::Ios, Platform::Android, Platform::Web]
        }
    };
    if let Some(missing) = targets(&platforms) {
        report.note(&missing);
    }

    // An app for the Mac needs Xcode too, and no simulator.
    if platforms.contains(&Platform::Mac) && !platforms.contains(&Platform::Ios) {
        report.check(xcode());
    }
    if platforms.contains(&Platform::Ios) {
        let xcode = xcode();
        let works = xcode.is_ok();
        report.check(xcode);
        if works {
            report.check(simulator());
        }
        if project.as_ref().is_ok_and(|project| project.config.ios.team.is_none()) {
            report.note("To ship for iOS, set `team` under [ios] in uxide.toml");
        }
    }
    if platforms.contains(&Platform::Android) {
        report.check(java());
        match android::sdk() {
            Ok(sdk) => {
                report.good(&format!("Android SDK in {}", sdk.display()));
                report.check(android::ndk_tools(&sdk).and_then(|tools| pages(&android::ndk(&sdk)?, &tools)));
                if !android::has_device(&sdk) {
                    report.note("No Android device is connected and no emulator exists: create one in Android Studio");
                }
            }
            Err(error) => report.bad(&error),
        }
    }

    if platforms.contains(&Platform::Gtk) {
        report.check(gtk::libraries());
        if let Some(missing) = gtk::missing_tools() {
            report.note(&format!("To ship for other computers than this one: {missing}"));
        }
    }

    if platforms.contains(&Platform::Windows) {
        report.check(windows::tools());
        if cfg!(windows) {
            report.check(windows::runtime());
        }
    }

    if let Ok(project) = &project {
        let size = clean::readable(clean::size(&project.target_dir));
        let free = clean::free(&project.workspace_root).map(|free| format!(", and {} are free", clean::readable(free)));
        report.note(&format!(
            "The builds take {size} on the disk{}. `uxide clean` deletes old ones",
            free.unwrap_or_default()
        ));
    }

    match report.missing {
        0 => {
            println!("\nEverything is there.");
            Ok(())
        }
        1 => Err("one thing is missing (see ✗ above)".to_string()),
        count => Err(format!("{count} things are missing (see ✗ above)")),
    }
}

#[cfg(test)]
mod tests {
    use super::version;

    #[test]
    fn versions_are_read_from_what_tools_print() {
        assert_eq!(version("rustc 1.88.0 (6b00bc388 2025-06-23)"), [1, 88, 0]);
        assert_eq!(version("openjdk version \"17.0.21.1\" 2026-11-17"), [17, 0, 21, 1]);
        assert!(version("rustc 1.100.1") > version("1.88"));
        assert_eq!(version("nothing"), Vec::<u32>::new());
    }
}
