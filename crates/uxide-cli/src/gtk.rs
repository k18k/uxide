//! Linux: a program with GTK 4, and the folder that a package is made of.

use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::Instant;

use crate::icons;
use crate::project::{Platform, Project};
use crate::util::{output, relative, remove_folder, snapshot, succeeds, wait_for_change, write_if_changed, xml};

mod packages;
mod processor;
mod program;
mod sha256;

pub use processor::{Processor, missing_tools};

/// The sizes of icons that desktops look for.
const ICONS: [u32; 6] = [16, 32, 48, 128, 256, 512];

/// The libraries of the system that an app is linked with, by their names for `pkg-config`.
pub const LIBRARIES: [&str; 2] = ["gtk4 >= 4.6", "libsoup-3.0"];

/// Says how to get what is missing, or which GTK is there.
pub fn libraries() -> Result<String, String> {
    if !cfg!(target_os = "linux") {
        return Err("an app for Linux can only be built on Linux".to_string());
    }
    for library in LIBRARIES {
        let found = Command::new("pkg-config").args(["--print-errors", "--exists", library]).output();
        if !found.is_ok_and(|found| found.status.success()) {
            return Err(format!(
                "{library} for developers is missing. Ubuntu and Debian: `sudo apt install pkg-config libgtk-4-dev \
                 libsoup-3.0-dev`. Fedora: `sudo dnf install gtk4-devel libsoup3-devel`. Arch: `sudo pacman -S gtk4 \
                 libsoup3`"
            ));
        }
    }
    let version = output(Command::new("pkg-config").args(["--modversion", "gtk4"]))?;
    Ok(format!("GTK {}", version.trim()))
}

/// How the flag for a desktop app gets to the compiler, beside the flags that somebody has set.
pub fn switch(command: &mut Command, more: &[String]) {
    let flags: Vec<String> = ["--cfg", "uxide_desktop"].map(String::from).iter().chain(more).cloned().collect();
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
        command.arg("--config").arg(format!("target.'cfg(target_os = \"linux\")'.rustflags={flags}"));
    }
}

/// The settings of Cargo for a folder, the most general ones first.
fn configs(folder: &Path) -> Vec<toml::Table> {
    let home = std::env::var_os("CARGO_HOME").map(PathBuf::from);
    let home = home.or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".cargo")));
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
        const OTHERS: [&str; 6] = ["windows", "macos", "ios", "android", "wasm", "apple"];
        let is_named = name.starts_with(std::env::consts::ARCH) && name.contains("linux-gnu");
        is_named || name.starts_with("cfg(") && !OTHERS.iter().any(|other| name.contains(other))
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
fn program_name(project: &Project) -> String {
    format!("{}_desktop", project.lib)
}

/// Where desktop apps are built: one folder for all apps of a workspace, since most of it is GTK.
pub fn target(project: &Project) -> PathBuf {
    project.target_dir.join("uxide").join("desktop")
}

/// The program around the app: a package of its own, since an app is a library.
fn generate(project: &Project) -> Result<PathBuf, String> {
    let folder = project.generated("gtk");
    let name = program_name(project);
    let manifest = format!(
        "# Generated by `uxide`, do not edit.\n[package]\nname = {name:?}\nversion = \"0.0.0\"\nedition = \"2024\"\n\n\
         [[bin]]\nname = {name:?}\npath = \"main.rs\"\n\n[dependencies]\n{:?} = {{ path = {:?} }}\n\n\
         [workspace]\nresolver = \"3\"\n{}",
        project.package,
        project.dir.display().to_string(),
        profile(project),
    );
    write_if_changed(&folder.join("Cargo.toml"), manifest.as_bytes())?;
    let main = format!(
        "// Generated by `uxide`, do not edit.\n\n// Keeps the app's library in the program.\nuse {} as _;\n\n\
         unsafe extern \"Rust\" {{\n    fn __uxide_desktop() -> std::process::ExitCode;\n}}\n\n\
         fn main() -> std::process::ExitCode {{\n    // SAFETY: `#[uxide::main]` makes it with this signature.\n    \
         unsafe {{ __uxide_desktop() }}\n}}\n",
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

/// Compiles the program and returns where it is, or nothing if the compiler has complained. With a
/// processor it is linked with the downloaded libraries, to ship it.
fn compile(project: &Project, release: bool, processor: Option<Processor>) -> Result<Option<PathBuf>, String> {
    let folder = generate(project)?;
    let mut target = target(project);
    let mut build = Command::new("cargo");
    build.current_dir(&folder).arg("build").arg("--target-dir").arg(&target);
    let flags = processor.map(|processor| processor::aim(&mut build, processor)).transpose()?.unwrap_or_default();
    switch(&mut build, &flags);
    if release {
        build.arg("--release").envs(project.release_settings());
    }
    if !succeeds(build.envs(project.build_env())) {
        return Ok(None);
    }
    target.extend(processor.map(Processor::target));
    let profile = if release { "release" } else { "debug" };
    Ok(Some(target.join(profile).join(program_name(project))))
}

/// Puts what ships with the app beside its code into a folder.
fn write_data(project: &Project, folder: &Path) -> Result<(), String> {
    project.copy_assets(&folder.join("assets"))?;
    remove_folder(&folder.join("fonts"))?;
    for font in project.fonts()? {
        write_if_changed(&folder.join("fonts").join(&font.name), &font.contents)?;
    }
    Ok(())
}

fn build_now(project: &Project) -> Option<PathBuf> {
    let started = Instant::now();
    println!("Building…");
    let built = compile(project, false, None)
        .and_then(|program| write_data(project, &project.generated("gtk").join("data")).map(|()| program));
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

fn start(project: &Project, program: &Path) -> Result<Child, String> {
    Command::new(program)
        .envs(project.env())
        .env("UXIDE_DATA", project.generated("gtk").join("data"))
        .spawn()
        .map_err(|error| format!("could not start {}: {error}", program.display()))
}

fn stop(running: &mut Option<Child>) {
    if let Some(mut app) = running.take() {
        let _ = app.kill();
        let _ = app.wait();
    }
}

/// `uxide run gtk`: builds the app and opens its window. Ends with it; with `watch` it builds and
/// starts again after every change.
pub fn run(watch: bool) -> Result<(), String> {
    libraries()?;
    let mut project = Project::find()?.without_packages();
    let mut seen = snapshot(&project.workspace_root);
    let program = build_now(&project);
    let Some(program) = program else {
        if !watch {
            return Err("the build failed".to_string());
        }
        return watching(project, None, seen);
    };
    let mut app = start(&project, &program)?;
    if watch {
        // What the build itself has written is no change.
        seen = snapshot(&project.workspace_root);
        project = Project::find()?.without_packages();
        return watching(project, Some(app), seen);
    }
    let ended = app.wait().map_err(|error| error.to_string())?;
    if ended.success() { Ok(()) } else { Err(format!("the app ended with {ended}")) }
}

fn watching(
    mut project: Project,
    mut running: Option<Child>,
    mut seen: std::collections::BTreeMap<PathBuf, std::time::SystemTime>,
) -> Result<(), String> {
    println!("Watching for changes. Press Ctrl-C to stop.");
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
        if let Some(program) = build_now(&project) {
            stop(&mut running);
            match start(&project, &program) {
                Ok(app) => running = Some(app),
                Err(error) => println!("error: {error}"),
            }
        }
    }
}

/// The entry in the menu of a desktop.
fn desktop_file(project: &Project) -> String {
    let app = &project.config.app;
    let plain = |text: &str| text.replace('\\', "\\\\").replace('\n', " ");
    let mut file = format!(
        "[Desktop Entry]\nType=Application\nName={}\nExec={} %u\nIcon={}\nTerminal=false\nCategories={}\n\
         StartupNotify=true\n",
        plain(&app.name),
        app.id,
        app.id,
        project.config.gtk.categories.iter().map(|name| format!("{name};")).collect::<String>(),
    );
    if let Some(scheme) = &app.scheme {
        file.push_str(&format!("MimeType=x-scheme-handler/{scheme};\n"));
    }
    file
}

/// What shops for apps show, see <https://freedesktop.org/software/appstream/docs/>.
fn metainfo(project: &Project) -> String {
    let (app, gtk) = (&project.config.app, &project.config.gtk);
    let summary = gtk.summary.as_deref().unwrap_or(&app.name);
    let mut file = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<component type=\"desktop-application\">\n  <id>{}</id>\n  \
         <name>{}</name>\n  <summary>{}</summary>\n  <metadata_license>CC0-1.0</metadata_license>\n  \
         <launchable type=\"desktop-id\">{}.desktop</launchable>\n  <description><p>{}</p></description>\n",
        xml(&app.id),
        xml(&app.name),
        xml(summary),
        xml(&app.id),
        xml(gtk.description.as_deref().unwrap_or(summary)),
    );
    for (key, tag) in [(&gtk.license, "project_license"), (&gtk.developer, "developer_name")] {
        if let Some(value) = key {
            file.push_str(&format!("  <{tag}>{}</{tag}>\n", xml(value)));
        }
    }
    if let Some(homepage) = &gtk.homepage {
        file.push_str(&format!("  <url type=\"homepage\">{}</url>\n", xml(homepage)));
    }
    file + "</component>\n"
}

/// How `flatpak-builder` makes a package of the folder beside it.
fn flatpak(project: &Project) -> String {
    let (app, gtk) = (&project.config.app, &project.config.gtk);
    let mut arguments: Vec<String> = ["--share=ipc", "--socket=fallback-x11", "--socket=wayland", "--device=dri"]
        .into_iter()
        .chain(["--share=network", "--socket=pulseaudio"])
        .map(str::to_string)
        .collect();
    arguments.extend(gtk.flatpak_permissions.iter().cloned());
    let manifest = serde_json::json!({
        "id": app.id,
        "runtime": "org.gnome.Platform",
        "runtime-version": gtk.gnome.as_deref().unwrap_or("49"),
        "sdk": "org.gnome.Sdk",
        "command": app.id,
        "finish-args": arguments,
        "modules": [{
            "name": "app",
            "buildsystem": "simple",
            "build-commands": ["cp -r bin share /app/"],
            "sources": [{ "type": "dir", "path": "app" }],
        }],
    });
    format!("{manifest:#}\n")
}

/// `uxide build gtk`: for each processor an optimized program in a folder with everything that
/// belongs to it, laid out as Linux wants it, and packages of that folder.
pub fn build(chosen: Option<Vec<Processor>>) -> Result<(), String> {
    if !cfg!(target_os = "linux") {
        return Err("an app for Linux can only be built on Linux".to_string());
    }
    let project = Project::find()?.without_packages();
    project.require(Platform::Gtk)?;
    let chosen = chosen.or_else(|| project.config.gtk.architectures.clone()).filter(|chosen| !chosen.is_empty());
    let processors = chosen.map_or_else(|| Processor::own().map(|own| vec![own]), Ok)?;
    let release = project.generated("gtk-release");
    remove_folder(&release)?;
    for processor in processors {
        build_for(&project, processor, &release)?;
    }
    println!("In {}", release.display());
    println!("  .deb          Debian, Ubuntu, Mint: sudo apt install ./<file>");
    println!("  .rpm          Fedora: sudo dnf install ./<file>. openSUSE: sudo zypper install ./<file>");
    println!("  .pkg.tar.gz   Arch, Manjaro: sudo pacman -U <file>");
    println!("  .tar.gz       others: unpack it into /usr/local, or into ~/.local for one user");
    println!("  flatpak/      nearly all: flatpak-builder --user --install --force-clean build <folder>/<id>.json");
    Ok(())
}

fn build_for(project: &Project, processor: Processor, release: &Path) -> Result<(), String> {
    let (app, started) = (&project.config.app, Instant::now());
    // Without the tools for it an app for this computer can still be built, with its own libraries.
    let own = Processor::own().is_ok_and(|own| own == processor).then(missing_tools).flatten();
    let program = match &own {
        Some(missing) => {
            println!("Building for {} with the libraries of this computer, because {missing}.", processor.name());
            println!("The app will not start on systems that are older than this one.");
            libraries()?;
            compile(project, true, None)?
        }
        None => {
            println!("Building for {}…", processor.name());
            compile(project, true, Some(processor))?
        }
    };
    let program = program.ok_or("the build failed")?;
    let folder = release.join("flatpak").join(processor.name());
    let whole = folder.join("app");
    let installed = whole.join("bin").join(&app.id);
    std::fs::create_dir_all(whole.join("bin")).map_err(|error| error.to_string())?;
    std::fs::copy(&program, &installed).map_err(|error| format!("could not copy the program: {error}"))?;
    // The names of functions are kept for crash reports and are not in what ships.
    let symbols = project.symbols(&app.version, app.build.into()).join("gtk").join(processor.name());
    std::fs::create_dir_all(&symbols).map_err(|error| error.to_string())?;
    std::fs::copy(&program, symbols.join(&app.id)).map_err(|error| error.to_string())?;
    if !processor::strip(&installed, processor) {
        println!("There is no `llvm-strip` and no `strip` for it, so the program is larger than it has to be.");
    }

    let (id, share) = (&app.id, whole.join("share"));
    write_data(project, &share.join(id))?;
    write_if_changed(&share.join(format!("applications/{id}.desktop")), desktop_file(project).as_bytes())?;
    write_if_changed(&share.join(format!("metainfo/{id}.metainfo.xml")), metainfo(project).as_bytes())?;
    let icon = icons::load(project)?;
    for size in ICONS {
        icons::write(&icon, size, &share.join(format!("icons/hicolor/{size}x{size}/apps/{id}.png")))?;
    }
    write_if_changed(&folder.join(format!("{id}.json")), flatpak(project).as_bytes())?;

    let contents = std::fs::read(&installed).map_err(|error| error.to_string())?;
    let needs = program::needs(&contents).ok_or("the program is not one for Linux")?;
    let about = about(project);
    let file = |end: &str| release.join(format!("{id}-{}-{}.{end}", app.version, processor.name()));
    packages::archive(&whole, &file("tar.gz"), &about)?;
    packages::deb(&whole, &file("deb"), &about, &needs, processor)?;
    packages::rpm(&whole, &file("rpm"), &about, &needs, processor)?;
    packages::pacman(&whole, &file("pkg.tar.gz"), &about, &needs, processor)?;
    let (seconds, size) = (started.elapsed().as_secs_f32(), contents.len() as f64 / 1e6);
    println!(
        "Built for {} ({seconds:.1} s), {size:.1} MB. Needs glibc {}.{}.",
        processor.name(),
        needs.glibc.0,
        needs.glibc.1
    );
    Ok(())
}

fn about(project: &Project) -> packages::About {
    let (app, gtk) = (&project.config.app, &project.config.gtk);
    let summary = gtk.summary.clone().unwrap_or_else(|| app.name.clone());
    // A build that has to give the same bytes each time sets it.
    let set = std::env::var("SOURCE_DATE_EPOCH").ok().and_then(|time| time.parse().ok());
    let now = || std::time::UNIX_EPOCH.elapsed().map_or(0, |time| time.as_secs());
    packages::About {
        id: app.id.clone(),
        version: app.version.clone(),
        build: app.build,
        description: gtk.description.clone().unwrap_or_else(|| summary.clone()),
        summary,
        license: gtk.license.clone().unwrap_or_else(|| "LicenseRef-proprietary".to_string()),
        developer: gtk.developer.clone().unwrap_or_else(|| app.name.clone()),
        homepage: gtk.homepage.clone(),
        time: set.unwrap_or_else(now),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_of_the_user_for_every_build_stay() {
        let read = |text: &str| text.parse::<toml::Table>().unwrap();
        let general = read("[build]\nrustflags = \"-C target-cpu=native\"");
        let own = read("[build]\nrustflags = [\"-C\", \"link-arg=-fuse-ld=mold\"]");
        let all = build_flags(&[general.clone(), own], Some("-O".to_string()));
        assert_eq!(all, ["-C", "target-cpu=native", "-C", "link-arg=-fuse-ld=mold", "-O"]);
        // Cargo takes only those for the target if there are some, and joins them itself.
        let target = read("[target.'cfg(unix)']\nrustflags = [\"-g\"]");
        assert!(build_flags(&[general.clone(), target], None).is_empty());
        let windows = read("[target.'cfg(windows)']\nrustflags = [\"-g\"]");
        assert_eq!(build_flags(&[general, windows], None).len(), 2);
    }
}
