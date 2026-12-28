//! Small helpers shared by the commands.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::time::SystemTime;

use crate::project::Platform;

/// Whether to show what Xcode and Gradle print.
pub static VERBOSE: AtomicBool = AtomicBool::new(false);

/// Runs a command and returns what it printed, or its error output.
pub fn output(command: &mut Command) -> Result<String, String> {
    let program = command.get_program().to_string_lossy().into_owned();
    let result =
        command.stdin(Stdio::null()).output().map_err(|error| format!("could not run `{program}`: {error}"))?;
    if result.status.success() {
        Ok(String::from_utf8_lossy(&result.stdout).into_owned())
    } else {
        let message = String::from_utf8_lossy(&result.stderr).trim().to_string();
        Err(if message.is_empty() { format!("`{program}` failed") } else { message })
    }
}

/// Runs a command that prints its own progress. Returns whether it succeeded.
pub fn succeeds(command: &mut Command) -> bool {
    command.stdin(Stdio::null()).status().is_ok_and(|status| status.success())
}

/// Writes `contents` to `path` unless the file already holds exactly that,
/// so build tools do not see a change where there is none.
pub fn write_if_changed(path: &Path, contents: &[u8]) -> Result<(), String> {
    if std::fs::read(path).is_ok_and(|existing| existing == contents) {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| format!("could not create {}: {error}", parent.display()))?;
    }
    std::fs::write(path, contents).map_err(|error| format!("could not write {}: {error}", path.display()))
}

/// Removes a file that may not be there.
pub fn remove(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("could not remove {}: {error}", path.display()))
        }
        _ => Ok(()),
    }
}

/// Installs a Rust target if it is missing.
pub fn ensure_target(triple: &str) -> Result<(), String> {
    let installed = output(Command::new("rustup").args(["target", "list", "--installed"]))?;
    if installed.lines().any(|line| line.trim() == triple) {
        return Ok(());
    }
    println!("Installing the Rust target {triple} (once)…");
    if succeeds(Command::new("rustup").args(["target", "add", triple])) {
        Ok(())
    } else {
        Err(format!("could not install the Rust target `{triple}`; run `rustup target add {triple}`"))
    }
}

/// Modification times of the source files under `root`.
pub fn snapshot(root: &Path) -> BTreeMap<PathBuf, SystemTime> {
    let mut files = BTreeMap::new();
    collect(root, &mut files);
    files
}

fn collect(folder: &Path, files: &mut BTreeMap<PathBuf, SystemTime>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') || name == "target" || name == "node_modules" {
            continue;
        }
        if path.is_dir() {
            collect(&path, files);
        } else if matches!(
            path.extension().and_then(|extension| extension.to_str()),
            Some(
                "rs" | "toml"
                    | "json"
                    | "html"
                    | "png"
                    | "jpg"
                    | "jpeg"
                    | "gif"
                    | "webp"
                    | "mp3"
                    | "wav"
                    | "svg"
                    | "ttf"
                    | "otf"
                    | "swift"
                    | "kt"
                    | "java"
                    | "js"
                    | "css"
            )
        ) && let Ok(modified) = entry.metadata().and_then(|metadata| metadata.modified())
        {
            files.insert(path, modified);
        }
    }
}

/// A file that differs between two snapshots.
pub fn changed_path(before: &BTreeMap<PathBuf, SystemTime>, after: &BTreeMap<PathBuf, SystemTime>) -> Option<PathBuf> {
    after
        .iter()
        .find(|(path, modified)| before.get(*path) != Some(*modified))
        .or_else(|| before.iter().find(|(path, _)| !after.contains_key(*path)))
        .map(|(path, _)| path.clone())
}

/// Blocks until a source file under `root` changes, then returns it.
pub fn wait_for_change(root: &Path, seen: &mut BTreeMap<PathBuf, SystemTime>) -> Option<PathBuf> {
    loop {
        std::thread::sleep(std::time::Duration::from_millis(250));
        if snapshot(root) == *seen {
            continue;
        }
        // Editors often save in several steps: wait until the files settle.
        std::thread::sleep(std::time::Duration::from_millis(120));
        let settled = snapshot(root);
        let changed = changed_path(seen, &settled);
        *seen = settled;
        return changed;
    }
}

/// `path` relative to `root`, for messages.
pub fn relative(path: &Path, root: &Path) -> String {
    path.strip_prefix(root).unwrap_or(path).display().to_string()
}

/// Escapes text for XML and HTML.
pub fn xml(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Copies the native code that a package has for a platform. The Mac runs what is written for iOS, unless the folder
/// `mac` has a file of the same name.
pub fn copy_native(package: &Path, platform: Platform, to: &Path, extensions: &[&str]) -> Result<Vec<String>, String> {
    let folders: &[Platform] = if platform == Platform::Mac { &[Platform::Ios, Platform::Mac] } else { &[platform] };
    let mut copied = Vec::new();
    for folder in folders {
        copied.extend(copy_sources(&package.join(folder.name()), to, extensions)?);
    }
    copied.sort();
    copied.dedup();
    Ok(copied)
}

/// Copies the files with one of `extensions` from `from` into `to`, keeping
/// their folders. Returns their paths relative to `from`, in order.
pub fn copy_sources(from: &Path, to: &Path, extensions: &[&str]) -> Result<Vec<String>, String> {
    let mut copied = Vec::new();
    let Ok(entries) = std::fs::read_dir(from) else {
        return Ok(copied);
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            copied.extend(
                copy_sources(&path, &to.join(&name), extensions)?.into_iter().map(|inner| format!("{name}/{inner}")),
            );
        } else if path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extensions.contains(&extension))
        {
            let contents =
                std::fs::read(&path).map_err(|error| format!("could not read {}: {error}", path.display()))?;
            write_if_changed(&to.join(&name), &contents)?;
            copied.push(name);
        }
    }
    Ok(copied)
}

/// Makes `to` a copy of the folder `from`, without hidden files and those in
/// `left_out`. Files that are not in `from` any more go away.
pub fn mirror(from: &Path, to: &Path, left_out: &[PathBuf]) -> Result<(), String> {
    // Also for nothing at all: Xcode wants to find the folder.
    std::fs::create_dir_all(to).map_err(|error| format!("could not create {}: {error}", to.display()))?;
    let entries = |folder: &Path| std::fs::read_dir(folder).into_iter().flatten().flatten().collect::<Vec<_>>();
    let mut kept = Vec::new();
    for entry in entries(from) {
        let (path, name) = (entry.path(), entry.file_name());
        if name.to_string_lossy().starts_with('.') || left_out.contains(&path) {
            continue;
        }
        let target = to.join(&name);
        if path.is_dir() {
            mirror(&path, &target, left_out)?;
        } else {
            let contents =
                std::fs::read(&path).map_err(|error| format!("could not read {}: {error}", path.display()))?;
            write_if_changed(&target, &contents)?;
        }
        kept.push(name);
    }
    for old in entries(to).into_iter().filter(|entry| !kept.contains(&entry.file_name())) {
        if old.path().is_dir() { remove_folder(&old.path())? } else { remove(&old.path())? }
    }
    Ok(())
}

/// Deletes a folder of a generated project, if it is there.
pub fn remove_folder(folder: &Path) -> Result<(), String> {
    match std::fs::remove_dir_all(folder) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("could not delete {}: {error}", folder.display()))
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copied_folder_exists_when_empty_and_loses_what_is_gone() {
        let base = std::env::temp_dir().join(format!("uxide-mirror-{}", std::process::id()));
        let (from, to) = (base.join("from"), base.join("to"));
        std::fs::create_dir_all(from.join("sub")).unwrap();
        std::fs::write(from.join("icon.png"), "icon").unwrap();
        mirror(&from, &to, &[from.join("icon.png")]).unwrap();
        assert!(to.is_dir() && !to.join("icon.png").exists());
        std::fs::write(from.join("sub/a.txt"), "a").unwrap();
        mirror(&from, &to, &[]).unwrap();
        assert_eq!(std::fs::read_to_string(to.join("sub/a.txt")).unwrap(), "a");
        std::fs::remove_dir_all(from.join("sub")).unwrap();
        mirror(&from, &to, &[]).unwrap();
        assert!(!to.join("sub").exists() && to.join("icon.png").exists());
        remove_folder(&base).unwrap();
    }
}
