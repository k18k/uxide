//! Apps that are a program in Rust, on Linux and Windows: the package around the app's library, and
//! `uxide run` for it.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Instant;

use crate::project::{Platform, Project};
use crate::settings::{self, Build};
use crate::util::{relative, snapshot, succeeds, wait_for_change, write_if_changed};
use crate::windows;

/// What `uxide run` does after a change.
#[derive(Clone, Copy, PartialEq)]
pub enum Way {
    /// Nothing: it ends with the app.
    Once,
    /// Builds the app again and starts it.
    Watch,
    /// The same, and the new version goes on where the old one was.
    Hot,
}

/// How the switch of a target gets to the compiler, beside the flags that somebody has set.
pub fn switch(command: &mut Command, platform: Platform, more: &[String]) {
    let name = format!("uxide_{}", platform.name());
    add_flags(command, ["--cfg".to_string(), name].iter().chain(more).cloned().collect());
}

/// Gives flags to the compiler, beside those that somebody has set.
pub fn add_flags(command: &mut Command, flags: Vec<String>) {
    // Cargo takes the flags from the first of these places that has some, and does not add them up.
    if let Some(own) = std::env::var("CARGO_ENCODED_RUSTFLAGS").ok().filter(|own| !own.is_empty()) {
        command.env("CARGO_ENCODED_RUSTFLAGS", format!("{own}\u{1f}{}", flags.join("\u{1f}")));
    } else if let Some(own) = std::env::var("RUSTFLAGS").ok().filter(|own| !own.trim().is_empty()) {
        command.env("RUSTFLAGS", format!("{own} {}", flags.join(" ")));
    } else {
        // Joins those for a target in `.cargo/config.toml`, and makes Cargo pass over `build.rustflags`.
        let folder = command.get_current_dir().map(Path::to_path_buf).unwrap_or_default();
        let own = build_flags(&configs(&folder), std::env::var("CARGO_BUILD_RUSTFLAGS").ok());
        let flags: Vec<_> = own.into_iter().chain(flags).map(toml::Value::String).collect();
        let flags = toml::Value::Array(flags);
        command
            .arg("--config")
            .arg(format!("target.'cfg(target_os = \"{}\")'.rustflags={flags}", std::env::consts::OS));
    }
}

/// The settings of Cargo for a folder, the most general ones first.
fn configs(folder: &Path) -> Vec<toml::Table> {
    let home = std::env::var_os("CARGO_HOME").map(PathBuf::from);
    let user = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    let home = home.or_else(|| Some(PathBuf::from(std::env::var_os(user)?).join(".cargo")));
    let mut places: Vec<PathBuf> = folder.ancestors().map(|folder| folder.join(".cargo")).collect();
    if let Some(home) = home.filter(|home| !places.contains(home)) {
        places.push(home);
    }
    let read = |place: &PathBuf| {
        // Cargo prefers the old name if both are there.
        let text = ["config", "config.toml"].iter().find_map(|name| std::fs::read_to_string(place.join(name)).ok())?;
        text.parse().ok()
    };
    places.iter().rev().filter_map(read).collect()
}

/// The flags that Cargo would take from `build.rustflags`: none if there are some for this target.
fn build_flags(configs: &[toml::Table], variable: Option<String>) -> Vec<String> {
    let list = |value: &toml::Value| match value {
        toml::Value::String(text) => text.split_whitespace().map(String::from).collect(),
        toml::Value::Array(all) => all.iter().filter_map(|flag| flag.as_str().map(String::from)).collect(),
        _ => Vec::new(),
    };
    let is_for_here = |name: &str| {
        const OTHERS: [&str; 8] = ["windows", "linux", "unix", "macos", "ios", "android", "wasm", "apple"];
        let own: &[&str] = if cfg!(windows) { &["windows"] } else { &["linux", "unix"] };
        let named = if cfg!(windows) { "windows" } else { "linux-gnu" };
        let is_named = name.starts_with(std::env::consts::ARCH) && name.contains(named);
        is_named || name.starts_with("cfg(") && !OTHERS.iter().any(|other| !own.contains(other) && name.contains(other))
    };
    let targets = configs.iter().filter_map(|config| config.get("target")?.as_table()).flatten();
    if targets.into_iter().any(|(name, target)| is_for_here(name) && target.get("rustflags").is_some()) {
        return Vec::new();
    }
    let own = configs.iter().filter_map(|config| config.get("build")?.get("rustflags"));
    let own = own.flat_map(list);
    own.chain(variable.iter().flat_map(|flags| flags.split_whitespace().map(String::from))).collect()
}

/// The name of the program while it is built. Later it gets the app's id, which Cargo does not take.
pub fn name(project: &Project, platform: Platform) -> String {
    format!("{}_{}", project.lib, platform.name())
}

/// Where the apps for a target are built: one folder for all apps of a workspace, since most of it is
/// the framework. Not beside the generated projects, whose folders have the names of packages.
pub fn target(project: &Project, platform: Platform) -> PathBuf {
    project.target_dir.join("uxide").join(format!("built-{}", platform.name()))
}

/// The program around the app: a package of its own, since an app is a library.
pub fn generate(project: &Project, platform: Platform) -> Result<PathBuf, String> {
    let folder = project.generated(platform.name());
    project.sign(platform.name())?;
    let name = name(project, platform);
    let manifest = format!(
        "# Generated by `uxide`, do not edit.\n[package]\nname = {name:?}\nversion = \"0.0.0\"\nedition = \"2024\"\n\n\
         [[bin]]\nname = {name:?}\npath = \"main.rs\"\n\n[dependencies]\n{:?} = {{ path = {:?} }}\n\n\
         [workspace]\nresolver = \"3\"\n{}",
        project.package,
        project.dir.display().to_string(),
        profile(project),
    );
    write_if_changed(&folder.join("Cargo.toml"), manifest.as_bytes())?;
    // An app that people start has no terminal beside its window.
    let no_terminal = if platform == Platform::Windows {
        "#![cfg_attr(not(debug_assertions), windows_subsystem = \"windows\")]\n\n"
    } else {
        ""
    };
    let main = format!(
        "// Generated by `uxide`, do not edit.\n\n{no_terminal}// Keeps the app's library in the program.\nuse {} as _;\n\n\
         unsafe extern \"Rust\" {{\n    fn __uxide_run() -> std::process::ExitCode;\n}}\n\n\
         fn main() -> std::process::ExitCode {{\n    // SAFETY: `#[uxide::main]` makes it with this signature.\n    \
         unsafe {{ __uxide_run() }}\n}}\n",
        project.lib
    );
    write_if_changed(&folder.join("main.rs"), main.as_bytes())?;
    // The same versions as in the app. Cargo adds the program itself, so the file changes.
    let (lock, taken) = (project.workspace_root.join("Cargo.lock"), folder.join("Cargo.lock.app"));
    if let Ok(own) = std::fs::read(lock)
        && std::fs::read(&taken).ok().as_ref() != Some(&own)
    {
        write_if_changed(&folder.join("Cargo.lock"), &own)?;
        write_if_changed(&taken, &own)?;
    }
    Ok(folder)
}

/// The settings of the app for its builds. They stand in its workspace, where Cargo does not look
/// for those of the program.
fn profile(project: &Project) -> String {
    let manifest = std::fs::read_to_string(project.workspace_root.join("Cargo.toml")).unwrap_or_default();
    let manifest: toml::Table = manifest.parse().unwrap_or_default();
    let mut own = toml::Table::new();
    for name in ["profile", "patch"] {
        if let Some(value) = manifest.get(name) {
            own.insert(name.to_string(), value.clone());
        }
    }
    // The paths of a patch are relative to the file they stand in.
    if let Some(sources) = own.get_mut("patch").and_then(toml::Value::as_table_mut) {
        for patches in sources.iter_mut().filter_map(|(_, all)| all.as_table_mut()) {
            for path in patches.iter_mut().filter_map(|(_, patch)| patch.get_mut("path")) {
                let whole = project.workspace_root.join(path.as_str().unwrap_or_default());
                *path = toml::Value::String(whole.display().to_string());
            }
        }
    }
    let release = own
        .entry("profile")
        .or_insert_with(|| toml::Value::Table(toml::Table::new()))
        .as_table_mut()
        .map(|all| all.entry("release").or_insert_with(|| toml::Value::Table(toml::Table::new())));
    if let Some(release) = release.and_then(toml::Value::as_table_mut) {
        for (name, value) in [("lto", toml::Value::Boolean(true)), ("codegen-units", toml::Value::Integer(1))] {
            release.entry(name).or_insert(value);
        }
        // Panics are shown in the window, so they must not end the program.
        release.insert("panic".to_string(), toml::Value::String("unwind".to_string()));
    }
    format!("\n{own}")
}

/// Compiles the program and returns where it is, or nothing if the compiler has complained. `aim`
/// prepares the call of Cargo, and says which more flags it needs and for which target it is.
pub fn compile(
    project: &Project,
    platform: Platform,
    release: bool,
    aim: impl FnOnce(&mut Command) -> Result<(Vec<String>, Option<&'static str>), String>,
) -> Result<Option<PathBuf>, String> {
    let folder = generate(project, platform)?;
    if platform == Platform::Windows {
        windows::describe(project, &folder)?;
    }
    let mut target = target(project, platform);
    let mut build = Command::new("cargo");
    build.current_dir(&folder).arg("build").arg("--target-dir").arg(&target);
    let (flags, triple) = aim(&mut build)?;
    switch(&mut build, platform, &flags);
    if release {
        build.arg("--release");
    }
    build.arg("--config").arg(settings::write(project, Build::new(release))?);
    if !succeeds(build.envs(project.build_env())) {
        return Ok(None);
    }
    target.extend(triple);
    let profile = if release { "release" } else { "debug" };
    let program = format!("{}{}", name(project, platform), std::env::consts::EXE_SUFFIX);
    Ok(Some(target.join(profile).join(program)))
}

/// Puts what ships with the app beside its code into a folder.
pub fn write_data(project: &Project, folder: &Path) -> Result<(), String> {
    project.copy_assets(&folder.join("assets"))?;
    let (mut fonts, folder) = (project.fonts()?, folder.join("fonts"));
    for (place, font) in fonts.iter_mut().enumerate() {
        font.name = plain_name(place, &font.name);
    }
    // Those that are still there stay as they are: the app may run and use them.
    for old in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
        if !fonts.iter().any(|font| old.file_name() == *font.name) {
            let _ = std::fs::remove_file(old.path());
        }
    }
    for font in fonts {
        write_if_changed(&folder.join(&font.name), &font.contents)?;
    }
    Ok(())
}

/// WinUI finds no font whose file has a space or a letter such as `ż` in its name. The place in the
/// list keeps two names apart that become the same.
fn plain_name(place: usize, name: &str) -> String {
    let is_plain = |letter: char| letter.is_ascii_alphanumeric() || ".-_".contains(letter);
    if name.chars().all(is_plain) {
        name.to_string()
    } else {
        format!("{place}-{}", name.replace(|letter| !is_plain(letter), "_"))
    }
}

/// For this computer, with its own libraries.
fn aim_here(build: &mut Command, platform: Platform) -> Result<(Vec<String>, Option<&'static str>), String> {
    Ok((if platform == Platform::Windows { windows::prepare(build)? } else { Vec::new() }, None))
}

/// What `uxide run` gives the app beside its code.
pub fn data(project: &Project, platform: Platform) -> PathBuf {
    project.generated(platform.name()).join("data")
}

fn build_now(project: &Project, platform: Platform) -> Option<PathBuf> {
    let started = Instant::now();
    println!("Building…");
    let built = compile(project, platform, false, |build| aim_here(build, platform))
        .and_then(|program| write_data(project, &data(project, platform)).map(|()| program));
    match built {
        Ok(Some(program)) => {
            println!("Built ({:.1} s).", started.elapsed().as_secs_f32());
            Some(program)
        }
        Ok(None) => {
            println!("Build failed (see above).");
            None
        }
        Err(error) => {
            println!("error: {error}");
            None
        }
    }
}

fn start(project: &Project, platform: Platform, program: &Path, way: Way) -> Result<Child, String> {
    let copy;
    let program = if platform == Platform::Windows {
        copy = copy_to_run(project, program)?;
        &copy
    } else {
        program
    };
    let mut app = Command::new(program);
    app.envs(project.env()).env("UXIDE_DATA", data(project, platform));
    if way == Way::Hot {
        // The app hears there that it has to leave its state in the file.
        app.env("UXIDE_HOT", state_file(project, platform)).stdin(Stdio::piped());
    }
    app.spawn().map_err(|error| format!("could not start {}: {error}", program.display()))
}

/// Where a version of the app leaves its state for the next one.
fn state_file(project: &Project, platform: Platform) -> PathBuf {
    project.generated(platform.name()).join("state.json")
}

/// Windows lets nobody overwrite a program that runs, so the next build could not write its own. The
/// copy is beside the assets and the fonts, as in an app that is installed: WinUI finds a font only there.
fn copy_to_run(project: &Project, program: &Path) -> Result<PathBuf, String> {
    let folder = data(project, Platform::Windows);
    std::fs::create_dir_all(&folder).map_err(|error| format!("could not create {}: {error}", folder.display()))?;
    let copy = folder.join(program.file_name().unwrap_or_default());
    let mut copied = std::fs::copy(program, &copy);
    // The one that has just ended is held for a moment more, also by what looks for viruses.
    for _ in 0..20 {
        if copied.is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
        copied = std::fs::copy(program, &copy);
    }
    copied.map(|_| copy).map_err(|error| format!("the app is still open, close it first ({error})"))
}

pub fn stop(running: &mut Option<Child>) {
    if let Some(mut app) = running.take() {
        let _ = app.kill();
        let _ = app.wait();
    }
}

/// Lets the running app leave its state in the file, for the version after it. One that does not
/// answer has to end without that.
fn hand_over(running: &mut Option<Child>) {
    let asked = running.as_mut().and_then(|app| app.stdin.take()).map(|mut line| line.write_all(b"save\n"));
    if let (Some(Ok(())), Some(app)) = (asked, running.as_mut()) {
        for _ in 0..60 {
            if !matches!(app.try_wait(), Ok(None)) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }
    stop(running);
}

/// `uxide run gtk` and `uxide run windows`: builds the app and opens its window. Ends with it,
/// unless it waits for changes.
pub fn run(platform: Platform, way: Way) -> Result<(), String> {
    let mut project = Project::find()?.without_packages();
    let mut seen = snapshot(&project.workspace_root);
    let program = build_now(&project, platform);
    let Some(program) = program else {
        if way == Way::Once {
            return Err("the build failed".to_string());
        }
        return watching(project, platform, way, None, seen);
    };
    let _ = std::fs::remove_file(state_file(&project, platform));
    let mut app = start(&project, platform, &program, way)?;
    if way != Way::Once {
        // What the build itself has written is no change.
        seen = snapshot(&project.workspace_root);
        project = Project::find()?.without_packages();
        return watching(project, platform, way, Some(app), seen);
    }
    let ended = app.wait().map_err(|error| error.to_string())?;
    if ended.success() { Ok(()) } else { Err(format!("the app ended with {ended}")) }
}

fn watching(
    mut project: Project,
    platform: Platform,
    way: Way,
    mut running: Option<Child>,
    mut seen: std::collections::BTreeMap<PathBuf, std::time::SystemTime>,
) -> Result<(), String> {
    if way == Way::Hot {
        println!("Hot reload is on. Edit the app's `src/`. Press Ctrl-C to stop.");
    } else {
        println!("Watching for changes. Press Ctrl-C to stop.");
    }
    loop {
        let Some(changed) = wait_for_change(&project.workspace_root, &mut seen) else { continue };
        println!("\n{} changed.", relative(&changed, &project.workspace_root));
        match Project::find().map(Project::without_packages) {
            Ok(new) => project = new,
            Err(error) => {
                println!("error: {error}");
                continue;
            }
        }
        // The old version stays until there is a new one.
        if let Some(program) = build_now(&project, platform) {
            if way == Way::Hot {
                hand_over(&mut running);
            } else {
                stop(&mut running);
            }
            match start(&project, platform, &program, way) {
                Ok(app) => running = Some(app),
                Err(error) => println!("error: {error}"),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_font_file_gets_a_name_that_winui_finds() {
        assert_eq!(super::plain_name(0, "Inter-Bold.ttf"), "Inter-Bold.ttf");
        assert_eq!(super::plain_name(2, "Pismo #1 ż.ttf"), "2-Pismo__1__.ttf");
    }

    #[test]
    fn flags_of_the_user_for_every_build_stay() {
        let read = |text: &str| text.parse::<toml::Table>().unwrap();
        let general = read("[build]\nrustflags = \"-C target-cpu=native\"");
        let own = read("[build]\nrustflags = [\"-C\", \"link-arg=-fuse-ld=mold\"]");
        let all = build_flags(&[general.clone(), own], Some("-O".to_string()));
        assert_eq!(all, ["-C", "target-cpu=native", "-C", "link-arg=-fuse-ld=mold", "-O"]);
        // Cargo takes only those for the target if there are some, and joins them itself.
        let own = if cfg!(windows) { "windows" } else { "unix" };
        let target = read(&format!("[target.'cfg({own})']\nrustflags = [\"-g\"]"));
        assert!(build_flags(&[general.clone(), target], None).is_empty());
        let other = read("[target.'cfg(target_os = \"macos\")']\nrustflags = [\"-g\"]");
        assert_eq!(build_flags(&[general, other], None).len(), 2);
    }
}
