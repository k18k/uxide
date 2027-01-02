//! `uxide new`: a new app, ready to run.

use std::path::{Path, PathBuf};

use crate::template::DEFAULT_ICON;

const LIB: &str = r#"use uxide::prelude::*;

#[component]
fn App() -> impl IntoView {
    let count = signal(0);

    ux! {
        Stack {
            title: "{{name}}",
            View {
                padding: 24,
                gap: 16,
                Text { font_size: 28, bold: true, "Count: {count}" }
                Button { on_click: move || count.update(|n| *n += 1), "Add one" }
            }
        }
    }
}

// What the app is for. There are `gtk`, `mac` and `windows` too. The compiler asks what happens where something
// does not work on all of them.
#[uxide::main(ios, android, web)]
fn main() {
    uxide::launch(App);
}

// Without a device: cargo test. On real views: uxide test ios android web
#[uxide::tests]
mod tests {
    use uxide::testing::Driver;

    async fn the_button_counts(app: Driver) {
        app.tap("Add one").await;
        app.see("Count: 1").await;
    }
}
"#;

const CONFIG: &str = r#"[app]
name = "{{name}}"
# Identifies the app in the App Store and Google Play. Change it before you
# publish; it cannot change afterwards.
id = "com.example.{{id}}"
version = "1.0.0"
build = 1
# The languages of its texts, the usual one first.
languages = ["en"]
# One square image, at least 1024 pixels: every icon size is made from it.
icon = "assets/icon.png"
# Everything else in this folder ships with the app: asset("images/empty.png").
assets = "assets"
"#;

/// What a coding agent should know. Uxide is too new for models to know it well.
const AGENTS: &str = r#"# {{name}}

An app for iOS, Android and the web, written in Rust with Uxide.

## Read first

Uxide is new, so do not write its API from memory. Before you change the UI, load the `uxide` skill. If it is not installed, read it here:
https://raw.githubusercontent.com/k18k/uxide/main/skills/uxide/SKILL.md

- Documentation: https://docs.uxide.dev/llms.txt lists the pages as Markdown, and https://docs.uxide.dev/llms-full.txt has all of them
- What is missing so far: https://github.com/k18k/uxide/blob/main/ROADMAP.md
- Complete apps: https://github.com/k18k/uxide/tree/main/examples
- The API of the version used here: `cargo doc -p uxide --no-deps`

## This project

- `src/lib.rs` is the app. `uxide.toml` holds its name, id, version and icon.
- The Xcode, Gradle and web projects are generated in `target/uxide/`. Do not edit them.
- `cargo test` runs the tests without a device. Add one for each screen. `uxide test web` runs them in a browser without a window.
- `uxide fmt` formats the code, also inside `ux!`.
- `uxide build web` checks that the app also compiles for a real platform.
- `uxide run web --watch` starts a server that keeps running, so start it in the background.
"#;

const MODULE: &str = r##"//! {{name}} for Uxide apps.
//!
//! ```
//! use uxide::prelude::*;
//! use {{lib}}::{{trait}};
//!
//! #[component]
//! fn Device() -> impl IntoView {
//!     let name = signal(String::new());
//!     ux! {
//!         View {
//!             Button {
//!                 // Linux, Windows and the Mac have no code for it. An app that is not for them leaves the `.or(…)` out.
//!                 on_click: move || {
//!                     {{trait}}::describe().or(|| "A computer".into()).then(move |found| name.set(found))
//!                 },
//!                 "Which device?"
//!             }
//!             Text { text: name }
//!         }
//!     }
//! }
//! ```

use uxide::native_module;

// The names of the classes in `ios`, `android` and `web`. They hold the name of
// the crate, so that two crates cannot clash.
#[native_module(ios = "{{class}}", android = "{{kotlin}}.{{trait}}", web = "{{class}}")]
pub trait {{trait}} {
    /// The name of the device and its system.
    fn describe() -> String;
}

#[cfg(test)]
mod tests {
    use uxide::headless::Headless;
    use uxide::prelude::*;

    use super::*;

    #[test]
    fn the_answer_arrives() {
        let app = Headless::mount(|| {
            let name = signal(String::new());
            // A library does not know the platforms of the app, so its own calls need a fallback.
            {{trait}}::describe().or(String::new).then(move |found| name.set(found));
            ux! { Text { text: name } }
        });
        app.reply_native("{{trait}}.describe", "A phone");
        assert_eq!(app.texts(), ["A phone"]);
    }
}
"##;

const SWIFT: &str = r#"import UIKit

@objc({{class}})
final class {{class}}: NSObject {
    @objc func describe(_ call: UxideCall) {
        let device = UIDevice.current
        call.reply("\(device.model), \(device.systemName) \(device.systemVersion)")
    }
}
"#;

const KOTLIN: &str = r#"package {{kotlin}}

import android.os.Build
import dev.uxide.Call

class {{trait}} {
    fun describe(call: Call) = call.reply("${Build.MANUFACTURER} ${Build.MODEL}, Android ${Build.VERSION.RELEASE}")
}
"#;

const JS: &str = r#"uxide.modules.{{class}} = {
  describe() { return navigator.userAgent; },
};
"#;

const MODULE_NEEDS: &str = r#"
# What the apps with this crate need. The guide "Your own native code" lists all keys.
[package.metadata.uxide]
# android-permissions = ["android.permission.CAMERA"]
# ios-frameworks = ["AVFoundation"]

# [package.metadata.uxide.ios-info]
# NSCameraUsageDescription = "Takes your picture."
"#;

const MODULE_README: &str = r#"# {{package}}

{{name}} for [Uxide](https://github.com/k18k/uxide) apps on iOS, Android and the web.

```bash
cargo add {{package}}
```

Try it with the app in `example`:

```bash
cd example && uxide run ios android web
```
"#;

const EXAMPLE: &str = r#"use uxide::prelude::*;
use {{lib}}::{{trait}};

#[component]
fn App() -> impl IntoView {
    let name = signal(String::new());
    ux! {
        View {
            padding: 24,
            gap: 16,
            Button { on_click: move || {{trait}}::describe().then(move |found| name.set(found)), "Which device?" }
            Text { text: name }
        }
    }
}

// What the app is for. There are `gtk`, `mac` and `windows` too. The compiler asks what happens where something
// does not work on all of them.
#[uxide::main(ios, android, web)]
fn main() {
    uxide::launch(App);
}
"#;

/// `uxide new --module`: a crate with native code of its own, and an app to try it.
pub fn run_module(folder: &str) -> Result<(), String> {
    let (dir, package) = place(folder)?;
    // "uxide-step-counter" is the module `StepCounter`.
    let words = |text: &str| {
        text.split('-')
            .filter(|word| !word.is_empty())
            .map(|word| word[..1].to_uppercase() + &word[1..])
            .collect::<Vec<_>>()
    };
    let short = words(package.strip_prefix("uxide-").unwrap_or(&package));
    let example = format!("{package}-example");
    let fill = |text: &str| {
        text.replace("{{package}}", &package)
            .replace("{{lib}}", &package.replace('-', "_"))
            .replace("{{kotlin}}", &package.replace('-', "."))
            .replace("{{class}}", &words(&package).concat())
            .replace("{{trait}}", &short.concat())
            .replace("{{name}}", &short.join(" "))
            .replace("{{id}}", &example.replace('-', ""))
            .into_bytes()
    };
    let manifest = format!(
        "[package]\nname = \"{package}\"\nversion = \"0.1.0\"\nedition = \"2024\"\ndescription = \"{{{{name}}}} for Uxide apps\"\nlicense = \"MIT OR Apache-2.0\"\nreadme = \"README.md\"\nkeywords = [\"uxide\"]\nexclude = [\"example\"]\n\n[dependencies]\nuxide = {}\n{MODULE_NEEDS}\n[workspace]\nmembers = [\"example\"]\n",
        dependency(&[]),
    );
    let app = format!(
        "[package]\nname = \"{example}\"\nversion = \"0.1.0\"\nedition = \"2024\"\npublish = false\n\n[dependencies]\n{package} = {{ path = \"..\" }}\nuxide = {}\n",
        dependency(&[]),
    );
    let class = words(&package).concat();
    // The names decide what fits on a line.
    std::fs::create_dir_all(&dir).map_err(|error| format!("could not create {}: {error}", dir.display()))?;
    let rules = crate::fmt::Rules::of(&dir);
    let tidy = |text: &str| {
        let text = String::from_utf8(fill(text)).unwrap_or_default();
        rules.format(&text).unwrap_or(text).into_bytes()
    };
    write_all(
        &dir,
        vec![
            ("Cargo.toml".into(), fill(&manifest)),
            ("README.md".into(), fill(MODULE_README)),
            ("src/lib.rs".into(), tidy(MODULE)),
            (format!("ios/{class}.swift"), fill(SWIFT)),
            (format!("android/{}.kt", short.concat()), fill(KOTLIN)),
            (format!("web/{}.js", package), fill(JS)),
            ("example/Cargo.toml".into(), app.into_bytes()),
            (
                "example/uxide.toml".into(),
                format!(
                    "[app]\nname = \"Example\"\nid = \"com.example.{}\"\nversion = \"1.0.0\"\nbuild = 1\n",
                    example.replace('-', "")
                )
                .into_bytes(),
            ),
            ("example/src/lib.rs".into(), tidy(EXAMPLE)),
            (".gitignore".into(), b"/target/\n/Cargo.lock\n".to_vec()),
        ],
    )?;
    println!("Created the module {package} in {folder}/\n");
    println!("  src/lib.rs             what apps call");
    println!("  ios, android, web      the code behind it");
    println!("  example                an app to try it: cd {folder}/example && uxide run ios");
    if !package.starts_with("uxide-") {
        println!("\nCall a crate that you publish `uxide-{package}`, so that others find it.");
    }
    Ok(())
}

/// The framework dependency: this checkout while Uxide is developed from
/// source, the published version otherwise.
pub fn dependency(features: &[&str]) -> String {
    let features = if features.is_empty() { String::new() } else { format!(", features = {features:?}") };
    match checkout() {
        Some(path) => format!("{{ path = {path:?}{features} }}"),
        _ if features.is_empty() => format!("{:?}", env!("CARGO_PKG_VERSION")),
        _ => format!("{{ version = {:?}{features} }}", env!("CARGO_PKG_VERSION")),
    }
}

const UXV: &str = "0.2";

/// The same for `uxv`, which has a version of its own.
pub fn uxv() -> String {
    checkout().map_or(format!("\"{UXV}\""), |path| format!("{{ path = {:?} }}", format!("{path}/crates/uxv")))
}

/// The folder of Uxide, for a command that was built in it.
fn checkout() -> Option<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().ok()?;
    // Windows writes a complete path with `\\?\` in front, which few programs understand.
    let text = path.display().to_string().trim_start_matches(r"\\?\").to_string();
    path.join("crates/uxide/src/lib.rs").is_file().then_some(text)
}

/// Whether a folder holds something that a new app would clash with.
fn is_taken(dir: &Path) -> bool {
    ["Cargo.toml", "uxide.toml", "src"].iter().any(|name| dir.join(name).exists())
}

/// Writes the files of a new project, and keeps those that are there.
fn write_all(dir: &Path, files: Vec<(String, Vec<u8>)>) -> Result<(), String> {
    for (path, contents) in files {
        let path = dir.join(path);
        let parent = path.parent().expect("every file is inside the new folder");
        // A README, a LICENSE or notes for agents that are there stay as they are.
        let mut contents = contents;
        if let Ok(own) = std::fs::read(&path) {
            let has_target = String::from_utf8_lossy(&own).lines().any(|line| line.trim_matches('/') == "target");
            if !path.ends_with(".gitignore") || has_target {
                println!("Kept your own {}", path.strip_prefix(dir).unwrap_or(&path).display());
                continue;
            }
            let end = if own.is_empty() || own.ends_with(b"\n") { "" } else { "\n" };
            contents = [&own[..], end.as_bytes(), &contents].concat();
        }
        std::fs::create_dir_all(parent).map_err(|error| format!("could not create {}: {error}", parent.display()))?;
        std::fs::write(&path, contents).map_err(|error| format!("could not write {}: {error}", path.display()))?;
    }
    Ok(())
}

/// The folder of a new project and the name of its package.
fn place(folder: &str) -> Result<(PathBuf, String), String> {
    let given = Path::new(folder);
    // `.` has no name of its own.
    let dir = given.canonicalize().unwrap_or_else(|_| given.to_path_buf());
    let package = dir
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| format!("`{folder}` is not a folder name"))?
        .to_lowercase()
        .replace([' ', '_'], "-");
    let valid = package.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '-')
        && package.starts_with(|letter: char| letter.is_ascii_lowercase());
    if !valid {
        return Err(format!(
            "`{package}` cannot be a package name: use letters, digits and `-`, starting with a letter"
        ));
    }
    if dir.is_file() {
        return Err(format!("`{folder}` is a file"));
    }
    if is_taken(&dir) {
        return Err(format!(
            "there is a project in `{folder}` already: it has a Cargo.toml, a uxide.toml or a src folder"
        ));
    }
    Ok((dir, package))
}

/// A start with more than one screen: `uxide new --template`.
struct Template {
    name: &'static str,
    /// Said after it was created.
    about: &'static str,
    files: &'static [(&'static str, &'static str)],
    /// What it adds to `uxide.toml` and to `Cargo.toml`.
    config: &'static str,
    manifest: &'static str,
    /// If it needs a newer Rust than `uxide` does.
    rust: Option<&'static str>,
    /// Of `uxide`, for the server alone: they stand under `manifest`.
    server_features: &'static [&'static str],
}

macro_rules! sources {
    ($folder:literal: $($file:literal),*) => {
        &[$((
            concat!("src/", $file),
            include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/templates/new/", $folder, "/src/", $file)),
        )),*]
    };
}

const TEMPLATES: [Template; 3] = [
    Template {
        name: "tabs",
        about: "Two tabs: a list whose rows open, with an address each, and settings that stay.",
        files: sources!("tabs": "lib.rs", "home.rs", "settings.rs"),
        config: "",
        manifest: "",
        rust: None,
        server_features: &[],
    },
    Template {
        name: "sign-in",
        about: "Signing in, and tabs that are there only after it. Set the address of your server under [values] in\n\
                uxide.toml; src/sign_in.rs says what it is asked.",
        files: sources!("sign-in": "lib.rs", "session.rs", "sign_in.rs", "account.rs"),
        config: "\n# What the app reads with app_value!.\n[values]\nserver = \"https://api.example.com\"\n",
        manifest: "",
        rust: None,
        server_features: &[],
    },
    Template {
        name: "server",
        about: "A list with details, and its server in Rust. `uxide run` starts both; `cargo run` the server alone.",
        files: sources!("server": "lib.rs", "api.rs", "api/books.rs", "api/context.rs", "list.rs", "details.rs", "main.rs"),
        config: "\n# What the app reads with app_value!: the server of the app you ship.\n[values]\nserver = \
                 \"https://api.example.com\"\n\n# Only for `uxide run`: the one on your computer.\n[run.env]\nAPI_URL = \
                 \"http://127.0.0.1:8080\"\n",
        manifest: "\n# What only the server needs, such as a database, goes here and stays out of the apps. The last\n\
                   # names stand for those with GTK and WinUI.\n\
                   [target.'cfg(not(any(target_os = \"ios\", target_os = \"android\", target_family = \"wasm\", \
                   uxide_gtk, uxide_windows)))'.dependencies]\n",
        // For `#[rpc::server]` at a module with a file of its own.
        rust: Some("1.99"),
        server_features: &["server"],
    },
];

fn template(name: &str) -> Result<&'static Template, String> {
    TEMPLATES.iter().find(|template| template.name == name).ok_or_else(|| {
        let names: Vec<_> = TEMPLATES.iter().map(|template| template.name).collect();
        format!("there is no template `{name}`: choose from {}", names.join(", "))
    })
}

pub fn run(folder: &str, wanted: Option<&str>) -> Result<(), String> {
    let wanted = wanted.map(template).transpose()?;
    let (dir, package) = place(folder)?;
    let is_here = std::env::current_dir().is_ok_and(|here| here.canonicalize().is_ok_and(|here| here == dir));

    // "my-app" is shown as "My App".
    let name = package
        .split('-')
        .filter(|word| !word.is_empty())
        .map(|word| word[..1].to_uppercase() + &word[1..])
        .collect::<Vec<_>>()
        .join(" ");
    let id = package.replace('-', "");
    let fill = |text: &str| {
        text.replace("{{name}}", &name).replace("{{id}}", &id).replace("{{lib}}", &package.replace('-', "_"))
    };
    // The names decide what fits on a line.
    std::fs::create_dir_all(&dir).map_err(|error| format!("could not create {}: {error}", dir.display()))?;
    let rules = crate::fmt::Rules::of(&dir);
    let tidy = |text: &str| {
        let text = fill(text);
        rules.format(&text).unwrap_or(text).into_bytes()
    };

    let manifest = format!(
        "[package]\nname = \"{package}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n{}\n[dependencies]\nuxide = {}\n# For data, forms and what goes to a server: #[derive(Uxv)].\nuxv = {}\n{}\n\
         # A workspace of its own, even when created inside another project.\n[workspace]\n",
        wanted.and_then(|template| template.rust).map_or(String::new(), |rust| format!("rust-version = \"{rust}\"\n")),
        dependency(&[]),
        uxv(),
        wanted.map_or(String::new(), |template| match template.server_features {
            [] => template.manifest.to_string(),
            features => format!("{}uxide = {}\n", template.manifest, dependency(features)),
        }),
    );
    let config = fill(CONFIG) + wanted.map_or("", |template| template.config);
    let mut files: Vec<(String, Vec<u8>)> = vec![
        ("Cargo.toml".into(), manifest.into_bytes()),
        ("uxide.toml".into(), config.into_bytes()),
        ("assets/icon.png".into(), DEFAULT_ICON.to_vec()),
        ("AGENTS.md".into(), fill(AGENTS).into_bytes()),
        (".gitignore".into(), b"/target/\n".to_vec()),
    ];
    match wanted {
        Some(template) => files.extend(template.files.iter().map(|(path, text)| (path.to_string(), tidy(text)))),
        None => files.push(("src/lib.rs".into(), fill(LIB).into_bytes())),
    }
    write_all(&dir, files)?;

    if is_here {
        println!("Created {name} in this folder\n");
    } else {
        println!("Created {name} in {folder}/\n");
        println!("  cd {folder}");
    }
    if cfg!(windows) {
        println!("  uxide run windows --hot      in a window on this computer");
    }
    println!("  uxide run web --hot          in the browser");
    println!("  uxide run ios --hot          in an iOS simulator");
    println!("  uxide run android --hot      on an Android emulator or device");
    println!("  uxide run ios android web    everywhere at once\n");
    if let Some(template) = wanted {
        println!("{}\n", template.about);
    }
    println!("The app is src/lib.rs; its name, id and icon are in uxide.toml.");
    println!("AGENTS.md tells coding agents where to find the documentation.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{UXV, run, run_module};

    /// Or what it creates does not compile: both have to use the same uxv.
    #[test]
    fn a_new_app_takes_the_uxv_that_this_version_uses() {
        let own = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../Cargo.toml")).unwrap();
        let used = own.lines().find(|line| line.starts_with("uxv = ")).unwrap();
        assert!(used.contains(&format!("version = \"{UXV}.")), "{used}");
    }

    #[test]
    fn a_new_module_has_the_name_of_its_crate_everywhere() {
        let dir = std::env::temp_dir().join(format!("uxide-module-{}", std::process::id())).join("uxide-step-counter");
        run_module(dir.to_str().unwrap()).unwrap();
        let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
        let code = read("src/lib.rs");
        assert!(code.contains(r#"ios = "UxideStepCounter""#), "{code}");
        assert!(code.contains(r#"android = "uxide.step.counter.StepCounter""#), "{code}");
        assert!(read("ios/UxideStepCounter.swift").contains("@objc(UxideStepCounter)"));
        assert!(read("android/StepCounter.kt").contains("package uxide.step.counter"));
        assert!(read("example/src/lib.rs").contains("use uxide_step_counter::StepCounter;"));
        std::fs::remove_dir_all(dir.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_template_brings_its_screens_and_what_they_need() {
        let base = std::env::temp_dir().join(format!("uxide-template-{}", std::process::id()));
        for template in &super::TEMPLATES {
            let dir = base.join(format!("{}-app", template.name));
            run(dir.to_str().unwrap(), Some(template.name)).unwrap();
            for (path, _) in template.files {
                let code = std::fs::read_to_string(dir.join(path)).unwrap();
                assert!(!code.contains("{{lib}}") && !code.contains("{{name}}"), "{path}");
            }
            let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
            assert!(read("Cargo.toml").parse::<toml::Table>().is_ok());
            assert!(read("uxide.toml").parse::<toml::Table>().is_ok());
        }
        assert!(run(base.join("x").to_str().unwrap(), Some("tab")).is_err_and(|error| error.contains("tabs, sign-in")));
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn a_new_app_fits_into_a_fresh_clone_but_not_into_a_project() {
        let dir = std::env::temp_dir().join(format!("uxide-new-{}", std::process::id())).join("chat-app");
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        std::fs::write(dir.join(".gitignore"), "*.log").unwrap();
        std::fs::write(dir.join("AGENTS.md"), "Be kind.").unwrap();
        let folder = dir.to_str().unwrap();

        run(folder, None).unwrap();
        let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
        assert!(read("Cargo.toml").contains("name = \"chat-app\""));
        assert_eq!(read(".gitignore"), "*.log\n/target/\n");
        assert_eq!(read("AGENTS.md"), "Be kind.");
        assert!(run(folder, None).is_err_and(|error| error.contains("already")));
        std::fs::remove_dir_all(dir.parent().unwrap()).unwrap();
    }
}
