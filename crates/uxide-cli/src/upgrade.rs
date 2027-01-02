//! `uxide upgrade`: a project gets a newer version of Uxide, this command too,
//! and code that a version has renamed is written anew.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::doctor::version;
use crate::fmt::{Kind, files, tokens};
use crate::util::{output, succeeds};

const OWN: &str = env!("CARGO_PKG_VERSION");
/// Set for the new command that this one starts, so that it does not start another.
const AGAIN: &str = "UXIDE_UPGRADES";

/// A name that has another one since a version.
struct Renamed {
    since: &'static str,
    /// One name, wherever it stands but in a text or a comment.
    from: &'static str,
    to: &'static str,
    /// A crate that is not needed any more.
    drops: Option<&'static str>,
}

/// Add a line for every name that a release changes, and people will follow.
const RENAMED: [Renamed; 3] = [
    // They became a part of `uxide`.
    Renamed { since: "0.2.0", from: "uxide_location", to: "uxide::location", drops: Some("uxide-location") },
    Renamed { since: "0.2.0", from: "uxide_contacts", to: "uxide::contacts", drops: Some("uxide-contacts") },
    Renamed { since: "0.2.0", from: "uxide_calls", to: "uxide::calls", drops: Some("uxide-calls") },
];

/// What applies on the way from one version to another.
fn between(old: &str, new: &str) -> impl Iterator<Item = &'static Renamed> {
    let (old, new) = (version(old), version(new));
    RENAMED.iter().filter(move |rule| version(rule.since) > old && version(rule.since) <= new)
}

/// The newest version on crates.io.
fn newest() -> Result<String, String> {
    // Outside of the project: inside, cargo would tell of the version used there.
    let mut ask = Command::new("cargo");
    ask.current_dir(std::env::temp_dir()).args(["info", "uxide", "--registry", "crates-io"]);
    let found = output(&mut ask).map_err(|error| format!("could not ask crates.io for the newest version: {error}"))?;
    let version = found.lines().find_map(|line| line.strip_prefix("version: "));
    // "0.1.0 (latest 0.1.2)" when an older one is what fits.
    let version = version.and_then(|line| line.split("(latest ").nth(1).or(Some(line)));
    let version = version.map(|version| version.trim_end_matches(')').trim().to_string());
    version.filter(|version| is_version(version)).ok_or("crates.io gave no version of `uxide`".to_string())
}

fn is_version(text: &str) -> bool {
    let numbers = text.split(['-', '+']).next().unwrap_or_default();
    numbers.split('.').count() == 3 && numbers.split('.').all(|part| part.parse::<u32>().is_ok())
}

/// Puts the new version into a Cargo.toml, and takes out the crates that are not
/// needed any more. Says what else it found.
fn change_manifest(source: &str, new: &str, dropped: &[&str]) -> (String, Vec<String>) {
    let mut result = String::new();
    let mut notes = Vec::new();
    let mut section = String::new();
    // The version alone: other keys and comments stay.
    let set = |line: &str, start: usize| {
        let open = start + line[start..].find('"')? + 1;
        let close = open + line[open..].find('"')?;
        Some(format!("{}{new}{}", &line[..open], &line[close..]))
    };
    for line in source.split_inclusive('\n') {
        let text = line.trim();
        if text.starts_with('[') {
            section = text.trim_matches(['[', ']']).to_string();
        }
        let in_list = section.ends_with("dependencies");
        let name = text.split(['=', '.', ' ']).next().unwrap_or_default().trim_matches('"');
        if in_list && dropped.contains(&name) {
            continue;
        }
        let of_uxide = (in_list && name == "uxide" && text.contains('='))
            || (section.ends_with("dependencies.uxide") && name == "version");
        if !of_uxide {
            result.push_str(line);
            continue;
        }
        let value = line.find('=').unwrap_or(0);
        let has_table = line[value..].trim_start_matches(['=', ' ']).starts_with('{');
        let changed = match (has_table, line.find("version")) {
            (false, _) if text.contains("workspace") => None,
            (false, _) => set(line, value),
            (true, Some(at)) => set(line, at),
            (true, None) => {
                if !text.contains("workspace") {
                    notes.push(format!("this one comes from elsewhere, so it stays: {text}"));
                }
                None
            }
        };
        result.push_str(changed.as_deref().unwrap_or(line));
    }
    (result, notes)
}

/// Writes the new names into Rust code.
fn change_code(source: &str, rules: &[&Renamed]) -> String {
    let mut result = String::new();
    let mut done = 0;
    for token in tokens(source).into_iter().filter(|token| token.kind == Kind::Name) {
        if let Some(rule) = rules.iter().find(|rule| rule.from == &source[token.at.clone()]) {
            result.push_str(&source[done..token.at.start]);
            result.push_str(rule.to);
            done = token.at.end;
        }
    }
    result + &source[done..]
}

fn write(path: &Path, old: &str, new: &str, root: &Path) -> Result<(), String> {
    if old != new {
        std::fs::write(path, new).map_err(|error| format!("could not write {}: {error}", path.display()))?;
        println!("Changed {}", path.strip_prefix(root).unwrap_or(path).display());
    }
    Ok(())
}

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|error| format!("could not read {}: {error}", path.display()))
}

pub fn run(wanted: Option<&str>) -> Result<(), String> {
    if let Some(wrong) = wanted.filter(|wanted| !is_version(wanted)) {
        return Err(format!("`{wrong}` is not a version like `{OWN}`"));
    }
    let metadata = output(Command::new("cargo").args(["metadata", "--no-deps", "--format-version", "1"]))
        .map_err(|error| format!("this is not inside a Cargo project ({error})"))?;
    let metadata: serde_json::Value = serde_json::from_str(&metadata).map_err(|error| error.to_string())?;
    let root = PathBuf::from(metadata["workspace_root"].as_str().unwrap_or_default());
    let new = match wanted {
        Some(wanted) => wanted.to_string(),
        // A command that is not on crates.io yet is newer than what is.
        None => Some(newest()?).filter(|newest| version(newest) > version(OWN)).unwrap_or(OWN.to_string()),
    };

    // The command fits the framework of its own version, and only the new one
    // knows what has changed on the way there.
    if new != OWN && std::env::var_os(AGAIN).is_none() {
        // Asked first: on Linux a program that was replaced does not find itself.
        let program = std::env::current_exe().map_err(|error| format!("could not find this command: {error}"))?;
        println!("This command is {OWN}. Installing uxide-cli {new}…");
        let package = format!("uxide-cli@{new}");
        if !succeeds(Command::new("cargo").args(["install", "--locked", &package])) {
            return Err(format!("could not install uxide-cli {new}, so nothing was changed"));
        }
        let worked = succeeds(Command::new(program).args(["upgrade", &new]).env(AGAIN, "1"));
        return if worked { Ok(()) } else { Err("the upgrade stopped (see above)".to_string()) };
    }

    let lock = root.join("Cargo.lock");
    let old = crate::doctor::locked(&std::fs::read_to_string(&lock).unwrap_or_default()).unwrap_or(new.clone());
    let rules: Vec<_> = between(&old, &new).collect();
    let dropped: Vec<_> = rules.iter().filter_map(|rule| rule.drops).collect();
    let mut manifests: Vec<PathBuf> = metadata["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|package| package["manifest_path"].as_str().map(PathBuf::from))
        .collect();
    manifests.push(root.join("Cargo.toml"));
    manifests.sort();
    manifests.dedup();
    let sources = files()?;
    for path in manifests {
        let source = read(&path)?;
        let (changed, notes) = change_manifest(&source, &new, &dropped);
        write(&path, &source, &changed, &root)?;
        notes.iter().for_each(|note| println!("{}: {note}", path.strip_prefix(&root).unwrap_or(&path).display()));
    }
    for path in sources {
        let source = read(&path)?;
        write(&path, &source, &change_code(&source, &rules), &root)?;
    }
    // Since 0.12 the code says which platforms an app is for.
    if version(&new) > version("0.11.0") {
        for package in metadata["packages"].as_array().into_iter().flatten() {
            let Some(folder) = package["manifest_path"].as_str().and_then(|path| Path::new(path).parent()) else {
                continue;
            };
            let config = folder.join("uxide.toml");
            let Some((names, rest)) = read(&config).ok().and_then(|source| crate::entry::take_from_config(&source))
            else {
                continue;
            };
            let mut is_moved = false;
            for file in files()?.into_iter().filter(|file| file.starts_with(folder)) {
                let source = read(&file)?;
                if let Some(changed) = crate::entry::with_list(&source, &names) {
                    write(&file, &source, &changed, &root)?;
                    is_moved = true;
                }
            }
            if is_moved {
                write(&config, &read(&config)?, &rest, &root)?;
            }
        }
    }
    // The workflow of `uxide ci github` installs the command.
    let workflow = root.join(".github/workflows/app.yml");
    if let Ok(source) = std::fs::read_to_string(&workflow) {
        write(
            &workflow,
            &source,
            &source.replace(&format!("UXIDE_VERSION: \"{old}\""), &format!("UXIDE_VERSION: \"{new}\"")),
            &root,
        )?;
    }
    // Other packages stay as they are.
    let locked = || crate::doctor::locked(&std::fs::read_to_string(&lock).unwrap_or_default());
    if locked().is_some_and(|locked| locked != new) {
        output(Command::new("cargo").args(["update", "--package", "uxide", "--precise", &new]))
            .map_err(|error| format!("the files are changed, but cargo cannot find a set of versions: {error}"))?;
    }
    if old == new {
        println!("The project uses uxide {new} already.");
        return Ok(());
    }
    println!(
        "\nFrom uxide {old} to {new}. Look at the changes with `git diff`, then run `cargo test` and `uxide check`."
    );
    println!(
        "What is new, and what the compiler may ask you to change: https://github.com/k18k/uxide/blob/main/CHANGELOG.md"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_manifest_gets_the_version_and_keeps_the_rest() {
        let source = r#"[package]
name = "shop" # uxide = "no"
version = "0.1.0"

[dependencies]
uxide = "0.1.2" # the framework
uxide-location = { git = "https://github.com/k18k/uxide" }
serde = { version = "1", features = ["derive"] }

[dev-dependencies]
uxide = { version = "0.1.2", features = [] }

[target.'cfg(unix)'.dependencies.uxide]
version = "0.1.2"
"#;
        let (new, notes) = change_manifest(source, "0.2.0", &["uxide-location"]);
        assert_eq!(
            new,
            source
                .replace("0.1.2", "0.2.0")
                .replace("uxide-location = { git = \"https://github.com/k18k/uxide\" }\n", "")
        );
        assert!(notes.is_empty());
    }

    #[test]
    fn a_framework_from_elsewhere_stays() {
        let source = "[dependencies]\nuxide = { path = \"../uxide\" }\n";
        let (new, notes) = change_manifest(source, "0.2.0", &[]);
        assert_eq!((new.as_str(), notes.len()), (source, 1));
        let source = "[dependencies]\nuxide.workspace = true\nuxide = { workspace = true }\n";
        assert_eq!(change_manifest(source, "0.2.0", &[]), (source.to_string(), Vec::new()));
    }

    #[test]
    fn code_gets_new_names_but_not_inside_of_texts() {
        let rules: Vec<_> = between("0.1.2", "0.2.0").collect();
        let source =
            "use uxide_location::Location; // uxide_location\nlet a = \"uxide_location\"; my_uxide_location();\n";
        let new =
            "use uxide::location::Location; // uxide_location\nlet a = \"uxide_location\"; my_uxide_location();\n";
        assert_eq!(change_code(source, &rules), new);
        assert_eq!(between("0.2.0", "0.3.0").count(), 0);
        assert_eq!(between("0.1.1", "0.1.2").count(), 0);
    }

    #[test]
    fn a_version_has_three_numbers() {
        assert!(is_version("0.2.0") && is_version("1.0.0-beta.1"));
        assert!(!is_version("0.2") && !is_version("latest"));
    }
}
