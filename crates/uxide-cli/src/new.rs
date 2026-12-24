//! `uxide new`: a new app, ready to run.

use std::path::Path;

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

#[uxide::main]
fn main() {
    uxide::launch(App);
}

#[cfg(test)]
mod tests {
    use uxide::headless::Headless;

    use super::App;

    #[test]
    fn the_button_counts() {
        let app = Headless::mount(App);
        app.click("Add one");
        assert_eq!(app.texts(), ["Count: 1"]);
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
# One square image, at least 1024 pixels: every icon size is made from it.
icon = "assets/icon.png"
"#;

/// What a coding agent should know. Uxide is too new for models to know it well.
const AGENTS: &str = r#"# {{name}}

An app for iOS, Android and the web, written in Rust with Uxide.

## Read first

Uxide is new, so do not write its API from memory. Before you change the UI, load the `uxide` skill. If it is not installed, read it here:
https://raw.githubusercontent.com/k18k/uxide/main/skills/uxide/SKILL.md

- Documentation: https://github.com/k18k/uxide#readme
- What is missing so far: https://github.com/k18k/uxide/blob/main/ROADMAP.md
- Complete apps: https://github.com/k18k/uxide/tree/main/examples
- The API of the version used here: `cargo doc -p uxide --no-deps`

## This project

- `src/lib.rs` is the app. `uxide.toml` holds its name, id, version and icon.
- The Xcode, Gradle and web projects are generated in `target/uxide/`. Do not edit them.
- `cargo test` runs the tests without a device. Add one for each screen.
- `uxide build web` checks that the app also compiles for a real platform.
- `uxide run web --watch` starts a server that keeps running, so start it in the background.
"#;

/// The framework dependency: this checkout while Uxide is developed from
/// source, the published version otherwise.
fn dependency() -> String {
    let checkout = Path::new(env!("CARGO_MANIFEST_DIR")).join("../uxide");
    match checkout.canonicalize() {
        Ok(path) if path.join("Cargo.toml").is_file() => format!("{{ path = {:?} }}", path.display().to_string()),
        _ => format!("\"{}\"", env!("CARGO_PKG_VERSION")),
    }
}

pub fn run(folder: &str) -> Result<(), String> {
    let dir = Path::new(folder);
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
    if dir.exists() {
        return Err(format!("`{folder}` already exists"));
    }

    // "my-app" is shown as "My App".
    let name = package
        .split('-')
        .filter(|word| !word.is_empty())
        .map(|word| word[..1].to_uppercase() + &word[1..])
        .collect::<Vec<_>>()
        .join(" ");
    let id = package.replace('-', "");
    let fill = |text: &str| text.replace("{{name}}", &name).replace("{{id}}", &id);

    let manifest = format!(
        "[package]\nname = \"{package}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\nuxide = {}\n# For the data your app reads from a server: #[derive(Deserialize)].\nserde = {{ version = \"1\", features = [\"derive\"] }}\n\n\
         # A workspace of its own, even when created inside another project.\n[workspace]\n",
        dependency()
    );
    let files: [(&str, Vec<u8>); 6] = [
        ("Cargo.toml", manifest.into_bytes()),
        ("uxide.toml", fill(CONFIG).into_bytes()),
        ("src/lib.rs", fill(LIB).into_bytes()),
        ("assets/icon.png", DEFAULT_ICON.to_vec()),
        ("AGENTS.md", fill(AGENTS).into_bytes()),
        (".gitignore", b"/target/\n".to_vec()),
    ];
    for (path, contents) in files {
        let path = dir.join(path);
        let parent = path.parent().expect("every file is inside the new folder");
        std::fs::create_dir_all(parent).map_err(|error| format!("could not create {}: {error}", parent.display()))?;
        std::fs::write(&path, contents).map_err(|error| format!("could not write {}: {error}", path.display()))?;
    }

    println!("Created {name} in {folder}/\n");
    println!("  cd {folder}");
    println!("  uxide run web --watch        in the browser");
    println!("  uxide run ios --hot          in an iOS simulator");
    println!("  uxide run android --watch    on an Android emulator or device");
    println!("  uxide run ios android web    everywhere at once\n");
    println!("The app is src/lib.rs; its name, id and icon are in uxide.toml.");
    println!("AGENTS.md tells coding agents where to find the documentation.");
    Ok(())
}
