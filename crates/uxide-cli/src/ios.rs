//! iOS: generate the Xcode project, build, run in the simulator, hot reload.

use std::collections::BTreeSet;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering;
use std::time::Instant;

use crate::icons;
use crate::project::{Orientation, Platform, Project};
use crate::template::{self, Values, modules};
use crate::util::{
    VERBOSE, ensure_target, output, relative, remove, snapshot, succeeds, wait_for_change, write_if_changed, xml,
};
use crate::xcode;

pub const SIMULATOR_TARGET: &str = "aarch64-apple-ios-sim";
const DEVICE_TARGET: &str = "aarch64-apple-ios";

pub struct Simulator {
    pub name: String,
    pub udid: String,
}

/// The available iOS simulators: name, id and whether it runs.
pub fn simulators() -> Result<Vec<(String, String, bool)>, String> {
    let listing = output(Command::new("xcrun").args(["simctl", "list", "devices", "available", "--json"]))
        .map_err(|error| format!("could not list simulators ({error}). Is Xcode installed?"))?;
    let listing: serde_json::Value =
        serde_json::from_str(&listing).map_err(|error| format!("could not read the simulator list: {error}"))?;

    let mut devices = Vec::new();
    for (runtime, list) in listing["devices"].as_object().into_iter().flatten() {
        if !runtime.contains("iOS") {
            continue;
        }
        for device in list.as_array().into_iter().flatten() {
            let field = |name: &str| device[name].as_str().unwrap_or_default().to_string();
            devices.push((field("name"), field("udid"), field("state") == "Booted"));
        }
    }

    Ok(devices)
}

/// Picks the simulator to run on, booting it if needed.
pub fn simulator(wanted: Option<&str>) -> Result<Simulator, String> {
    let devices = simulators()?;
    let chosen = match wanted {
        Some(wanted) => devices
            .iter()
            .find(|(name, udid, _)| name == wanted || udid == wanted)
            .ok_or_else(|| format!("no available iOS simulator is called `{wanted}`"))?,
        None => devices
            .iter()
            .find(|(_, _, booted)| *booted)
            .or_else(|| devices.iter().find(|(name, _, _)| name.starts_with("iPhone")))
            .ok_or("no iOS simulator is available; install one in Xcode")?,
    };
    let (name, udid, booted) = chosen.clone();
    if !booted {
        println!("Booting {name}…");
        output(Command::new("xcrun").args(["simctl", "boot", &udid]))?;
        show_simulator();
    }
    Ok(Simulator { name, udid })
}

/// Opens the app that shows running simulators: Simulator, or Device Hub,
/// which replaces it in newer versions of Xcode.
fn show_simulator() {
    let opened = ["Simulator", "DeviceHub"].iter().any(|name| output(Command::new("open").args(["-a", name])).is_ok());
    if !opened {
        println!("Could not open the simulator's window; open it from Xcode.");
    }
}

/// One `Info.plist` value.
fn plist_value(value: &toml::Value, indent: &str) -> String {
    match value {
        toml::Value::String(text) => format!("{indent}<string>{}</string>\n", xml(text)),
        toml::Value::Boolean(true) => format!("{indent}<true/>\n"),
        toml::Value::Boolean(false) => format!("{indent}<false/>\n"),
        toml::Value::Integer(number) => format!("{indent}<integer>{number}</integer>\n"),
        toml::Value::Float(number) => format!("{indent}<real>{number}</real>\n"),
        toml::Value::Datetime(date) => format!("{indent}<string>{date}</string>\n"),
        toml::Value::Array(items) => {
            let inner: String = items.iter().map(|item| plist_value(item, &format!("{indent}\t"))).collect();
            format!("{indent}<array>\n{inner}{indent}</array>\n")
        }
        toml::Value::Table(table) => {
            let inner: String = table
                .iter()
                .map(|(key, item)| {
                    format!("{indent}\t<key>{}</key>\n{}", xml(key), plist_value(item, &format!("{indent}\t")))
                })
                .collect();
            format!("{indent}<dict>\n{inner}{indent}</dict>\n")
        }
    }
}

/// Writes the Xcode project for this app and returns its folder.
pub fn generate(project: &Project) -> Result<PathBuf, String> {
    project.require(Platform::Ios)?;
    let folder = project.generated("ios");
    let config = &project.config;

    let mut settings = String::new();
    let mut setting = |key: &str, value: &str| {
        settings.push_str(&format!("\t\t\t\t{key} = \"{}\";\n", value.replace('\\', "\\\\").replace('"', "\\\"")));
    };
    if let Some(team) = &config.ios.team {
        setting("DEVELOPMENT_TEAM", team);
    }
    let mut entitlements = config.ios.entitlements.clone();
    if !config.app.domains.is_empty() && config.ios.team.is_some() {
        // Apple checks this right when signing, so it needs a team.
        let domains: Vec<String> = config.app.domains.iter().map(|domain| format!("applinks:{domain}")).collect();
        entitlements.entry("com.apple.developer.associated-domains".to_string()).or_insert_with(|| domains.into());
    }
    if !entitlements.is_empty() {
        setting("CODE_SIGN_ENTITLEMENTS", "App.entitlements");
        let entries: String = entitlements
            .iter()
            .map(|(key, value)| format!("\t<key>{}</key>\n{}", xml(key), plist_value(value, "\t")))
            .collect();
        let file = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\">\n<dict>\n{entries}</dict>\n</plist>\n"
        );
        write_if_changed(&folder.join("App.entitlements"), file.as_bytes())?;
    }
    for (key, value) in &config.ios.build_settings {
        setting(key, value);
    }
    let mut entries = config.ios.info.clone();
    // A server on the developer's computer rarely has HTTPS. This allows plain
    // HTTP for local addresses only.
    entries.entry("NSAppTransportSecurity".to_string()).or_insert_with(|| {
        let mut security = toml::Table::new();
        security.insert("NSAllowsLocalNetworking".into(), true.into());
        security.into()
    });
    if let Some(scheme) = &config.app.scheme {
        let mut kind = toml::Table::new();
        kind.insert("CFBundleURLName".into(), config.app.id.clone().into());
        kind.insert("CFBundleURLSchemes".into(), vec![scheme.clone()].into());
        let kinds = entries.entry("CFBundleURLTypes".to_string()).or_insert_with(|| toml::Value::Array(Vec::new()));
        if let toml::Value::Array(kinds) = kinds {
            kinds.push(kind.into());
        }
    }
    // iOS picks the language of its own screens from what the app supports.
    let languages = &config.app.languages;
    if let Some(usual) = languages.first() {
        entries.entry("CFBundleDevelopmentRegion".to_string()).or_insert_with(|| usual.clone().into());
        entries.entry("CFBundleLocalizations".to_string()).or_insert_with(|| languages.clone().into());
    } else {
        // Unknown, so they are in the language of the user.
        entries.entry("CFBundleAllowMixedLocalizations".to_string()).or_insert_with(|| true.into());
    }
    let mut info: String =
        entries.iter().map(|(key, value)| format!("\t<key>{}</key>\n{}", xml(key), plist_value(value, "\t"))).collect();
    // Fonts: files in `App/` are copied into the app; iOS loads the listed ones.
    let fonts = project.fonts()?;
    if !fonts.is_empty() {
        let names = fonts.iter().map(|font| toml::Value::String(font.name.clone())).collect();
        info.push_str(&format!("\t<key>UIAppFonts</key>\n{}", plist_value(&toml::Value::Array(names), "\t")));
    }
    for font in &fonts {
        write_if_changed(&folder.join("App/Fonts").join(&font.name), &font.contents)?;
    }
    // Swift written for the app's own native elements; Xcode compiles
    // everything in `App/`.
    project.copy_native(Platform::Ios, &folder.join("App/Native"), &["swift"])?;

    let mut values = Values::new();
    values.insert("name", config.app.name.replace('"', "\\\""));
    values.insert("id", config.app.id.clone());
    values.insert("version", config.app.version.clone());
    values.insert("build", config.app.build.to_string());
    values.insert("ios_deployment_target", config.ios.deployment_target.clone());
    let orientations: &[&str] = match config.app.orientation {
        Orientation::Any => &["Portrait", "LandscapeLeft", "LandscapeRight"],
        Orientation::Portrait => &["Portrait"],
        Orientation::Landscape => &["LandscapeLeft", "LandscapeRight"],
    };
    let orientations: Vec<_> = orientations.iter().map(|name| format!("UIInterfaceOrientation{name}")).collect();
    values.insert("ios_orientations", orientations.join(" "));
    values.insert("ios_build_settings", settings);
    values.insert("ios_info", info);
    values.insert("lib", project.lib.clone());
    values.insert("package", project.package.clone());
    values.insert("project_dir", project.dir.display().to_string());
    values.insert("target_dir", project.target_dir.display().to_string());
    values.extend(xcode::parts(&config.ios, config.app.assets.is_some()));
    project.copy_assets(&folder.join("assets"))?;
    if let Ok(lock) = std::fs::read(project.dir.join(PACKAGE_LOCK)) {
        write_if_changed(&folder.join(XCODE_LOCK), &lock)?;
    }
    template::write(template::IOS, &folder, &values)?;
    for (name, contents) in modules::IOS {
        write_if_changed(&folder.join("Modules").join(name), contents.as_bytes())?;
        // `build-rust.sh` decides during a build which of them are needed.
        let compiled = folder.join("App/Modules").join(name);
        if !compiled.is_file() {
            write_if_changed(&compiled, contents.as_bytes())?;
        }
    }
    // Names from before 0.1.2; Xcode compiles everything in `App/`.
    remove(&folder.join("App/UxideDevice.swift"))?;
    remove(&folder.join("App/UxideNetwork.swift"))?;

    let icon = icons::load(project)?;
    icons::write_opaque(&icon, 1024, &folder.join("App/Assets.xcassets/AppIcon.appiconset/icon.png"))?;
    Ok(folder)
}

/// Which versions of Swift packages a build has used, next to `Cargo.lock` for
/// the same reason.
const PACKAGE_LOCK: &str = "Package.resolved";
const XCODE_LOCK: &str = "App.xcodeproj/project.xcworkspace/xcshareddata/swiftpm/Package.resolved";

pub fn derived(project: &Project) -> PathBuf {
    project.generated("ios-build")
}

/// Compiles the Rust code before Xcode does, with the same script: here cargo
/// shows what it is doing, and an error is not lost between Xcode's messages.
fn compile(project: &Project, folder: &Path, platform: &str, profile: &str) -> bool {
    succeeds(
        Command::new("sh")
            .arg(folder.join("build-rust.sh"))
            .env("PLATFORM_NAME", platform)
            .env("RUST_PROFILE", profile)
            .env("SRCROOT", folder)
            .env("IPHONEOS_DEPLOYMENT_TARGET", &project.config.ios.deployment_target)
            .envs(project.build_env()),
    )
}

/// Builds the app with Xcode. Returns whether it worked.
fn xcodebuild(project: &Project, folder: &Path, configuration: &str, destination: &str, extra: &[&str]) -> bool {
    let mut build = Command::new("xcodebuild");
    build
        .current_dir(folder)
        .args(["-project", "App.xcodeproj", "-scheme", "App", "-configuration", configuration])
        .args(["-destination", destination])
        .arg("-derivedDataPath")
        .arg(derived(project))
        .args(extra)
        .arg("UXIDE_RUST_IS_BUILT=YES")
        .args((!VERBOSE.load(Ordering::Relaxed)).then_some("-quiet"))
        .arg("build");
    let built = without_noise(&mut build);
    if built
        && !project.config.ios.packages.is_empty()
        && let Ok(lock) = std::fs::read(folder.join(XCODE_LOCK))
        && let Err(error) = write_if_changed(&project.dir.join(PACKAGE_LOCK), &lock)
    {
        println!("{error}");
    }
    built
}

/// Runs Xcode without a complaint that it has about every project of this kind.
fn without_noise(command: &mut Command) -> bool {
    let Ok(mut xcode) = command.stderr(Stdio::piped()).spawn() else {
        println!("could not run xcodebuild");
        return false;
    };
    let messages = xcode.stderr.take().map(BufReader::new);
    for line in messages.into_iter().flat_map(|messages| messages.lines().map_while(Result::ok)) {
        if !line.contains("IDERunDestination: Supported platforms") {
            eprintln!("{line}");
        }
    }
    xcode.wait().is_ok_and(|status| status.success())
}

pub fn build_for_simulator(project: &Project, simulator: &Simulator) -> Result<bool, String> {
    ensure_target(SIMULATOR_TARGET)?;
    let folder = generate(project)?;
    let built = compile(project, &folder, "iphonesimulator", "debug")
        && xcodebuild(project, &folder, "Debug", &format!("platform=iOS Simulator,id={}", simulator.udid), &[]);
    if !built {
        println!("Build failed (see above).");
    }
    Ok(built)
}

/// Installs the built app and starts it, replacing a running copy. With
/// `hot_file`, the app loads its code from the library that file names.
fn launch(project: &Project, simulator: &Simulator, hot_file: Option<&Path>) -> Result<(), String> {
    let app = derived(project).join("Build/Products/Debug-iphonesimulator/App.app");
    output(Command::new("xcrun").args(["simctl", "install", &simulator.udid]).arg(&app))?;
    let mut start = Command::new("xcrun");
    start.args(["simctl", "launch", "--terminate-running-process", &simulator.udid, &project.config.app.id]);
    // simctl passes variables with this prefix on to the app.
    for (name, value) in project.env() {
        start.env(format!("SIMCTL_CHILD_{name}"), value);
    }
    if let Some(hot_file) = hot_file {
        start.env("SIMCTL_CHILD_UXIDE_HOT", hot_file);
    }
    output(&mut start).map(|_| ())
}

fn build_and_launch(project: &Project, simulator: &Simulator) {
    let started = Instant::now();
    println!("Building…");
    let result = build_for_simulator(project, simulator).and_then(|built| {
        if built {
            launch(project, simulator, None)?;
            println!("Running ({:.1} s).", started.elapsed().as_secs_f32());
        }
        Ok(())
    });
    if let Err(error) = result {
        println!("error: {error}");
    }
}

/// `uxide run ios`: build, install, launch; with `watch`, again after every change.
pub fn run(device: Option<&str>, watch: bool) -> Result<(), String> {
    let mut project = Project::find()?;
    let simulator = simulator(device)?;
    println!("Simulator: {} ({})", simulator.name, simulator.udid);
    let mut seen = snapshot(&project.workspace_root);
    build_and_launch(&project, &simulator);
    if !watch {
        return Ok(());
    }
    println!("Watching for changes. Press Ctrl-C to stop.");
    loop {
        let changed = wait_for_change(&project.workspace_root, &mut seen);
        println!(
            "\nChanged: {}",
            changed.map_or("a file".to_string(), |path| relative(&path, &project.workspace_root))
        );
        // uxide.toml may have changed: read it again.
        match Project::find() {
            Ok(fresh) => project = fresh,
            Err(error) => {
                println!("error: {error}");
                continue;
            }
        }
        build_and_launch(&project, &simulator);
    }
}

/// `uxide run ios --hot`: a change in the app's `src/` is loaded into the
/// running process. The framework stays loaded as a shared library and keeps
/// the signals' values; only the app's own code is replaced.
pub fn run_hot(device: Option<&str>) -> Result<(), String> {
    let mut project = Project::find()?;
    let simulator = simulator(device)?;
    println!("Simulator: {} ({})", simulator.name, simulator.udid);

    let reload = project.generated("hot");
    let _ = std::fs::remove_dir_all(&reload);
    std::fs::create_dir_all(&reload).map_err(|error| error.to_string())?;
    let hot_file = reload.join("current");
    let mut generation = 0;

    let start = |project: &Project, generation: &mut usize| {
        println!("Building…");
        let started = Instant::now();
        let result = build_for_simulator(project, &simulator).and_then(|built| {
            if built && publish_hot(project, &reload, &hot_file, generation) {
                launch(project, &simulator, Some(&hot_file))?;
                println!("Running ({:.1} s).", started.elapsed().as_secs_f32());
            }
            Ok(())
        });
        if let Err(error) = result {
            println!("error: {error}");
        }
    };
    let mut seen = snapshot(&project.workspace_root);
    start(&project, &mut generation);

    println!("Hot reload is on. Edit the app's `src/`. Press Ctrl-C to stop.");
    loop {
        let changed = wait_for_change(&project.workspace_root, &mut seen);
        let name = changed.as_ref().map_or("a file".to_string(), |path| relative(path, &project.workspace_root));
        println!("\nChanged: {name}");

        // Only the app's own code can be swapped; anything else needs a restart.
        if changed.as_ref().is_some_and(|path| project.is_app_code(path)) {
            let started = Instant::now();
            if publish_hot(&project, &reload, &hot_file, &mut generation) {
                println!("Reloaded ({:.1} s).", started.elapsed().as_secs_f32());
            }
        } else {
            println!("This is not the app's own code: restarting the app.");
            match Project::find() {
                Ok(fresh) => project = fresh,
                Err(error) => {
                    println!("error: {error}");
                    continue;
                }
            }
            start(&project, &mut generation);
        }
    }
}

/// Builds the app's code as a dynamic library and makes it the current one.
/// Returns whether it worked.
fn publish_hot(project: &Project, reload: &Path, hot_file: &Path, generation: &mut usize) -> bool {
    let result = (|| -> Result<(), String> {
        let hot = project.target_dir.join("uxide").join("hot-build");
        let sysroot = output(Command::new("rustc").args(["--print", "sysroot"]))?;
        let std_libraries = Path::new(sysroot.trim()).join(format!("lib/rustlib/{SIMULATOR_TARGET}/lib"));
        // Link the standard library and the framework dynamically, so that
        // every version of the app shares the one copy that is already loaded.
        let flags = format!("-C prefer-dynamic -C link-arg=-Wl,-rpath,{}", std_libraries.display());
        let built = succeeds(
            Command::new("cargo")
                .current_dir(&project.dir)
                .args(["rustc", "-p", &project.package, "--lib", "--crate-type", "dylib"])
                // The first time everything is compiled once more, which takes a while.
                .args((*generation > 0).then_some("--quiet"))
                .args(["--target", SIMULATOR_TARGET])
                .env("CARGO_TARGET_DIR", &hot)
                .env("RUSTFLAGS", flags)
                .env("IPHONEOS_DEPLOYMENT_TARGET", &project.config.ios.deployment_target),
        );
        if !built {
            return Err("the build failed (see above)".to_string());
        }

        // The loader recognises a library by its path and name, so every
        // version gets its own.
        *generation += 1;
        let library = reload.join(format!("app-{generation}.dylib"));
        let source = hot.join(SIMULATOR_TARGET).join("debug").join(format!("lib{}.dylib", project.lib));
        std::fs::copy(&source, &library).map_err(|error| format!("could not copy {}: {error}", source.display()))?;
        output(Command::new("install_name_tool").arg("-id").arg(&library).arg(&library))?;
        output(Command::new("codesign").args(["--force", "--sign", "-"]).arg(&library))?;

        // Written in one step, so the app never reads half a path.
        let staging = reload.join("current.new");
        write_if_changed(&staging, library.display().to_string().as_bytes())?;
        std::fs::rename(&staging, hot_file).map_err(|error| error.to_string())
    })();
    match result {
        Ok(()) => true,
        Err(error) => {
            println!("Could not reload: {error}. Waiting for the next change.");
            false
        }
    }
}

/// `uxide build ios`: an optimized build for a device.
pub fn build() -> Result<(), String> {
    let project = Project::find()?;
    ensure_target(DEVICE_TARGET)?;
    let folder = generate(&project)?;
    println!("Building for a device (release)…");
    // Without a team the app cannot be signed; it still builds, for checking.
    let extra: &[&str] = if project.config.ios.team.is_some() { &[] } else { &["CODE_SIGNING_ALLOWED=NO"] };
    if !compile(&project, &folder, "iphoneos", "release")
        || !xcodebuild(&project, &folder, "Release", "generic/platform=iOS", extra)
    {
        return Err("the build failed".to_string());
    }
    let app = derived(&project).join("Build/Products/Release-iphoneos/App.app");
    println!("Built {}", app.display());
    let is_used = |(name, contents): &&modules::Source| {
        std::fs::read(folder.join("App/Modules").join(name)).is_ok_and(|now| now == contents.as_bytes())
    };
    let used: Vec<_> = modules::IOS.iter().filter(is_used).copied().collect();
    if let Some(names) = modules::left_out(modules::IOS, &used) {
        println!("Not used by the app, so not in it: {names}");
    }
    let has = |file: &str| used.iter().any(|(name, _)| *name == file);
    let texts =
        modules::IOS_TEXTS.iter().filter(|(file, text)| has(file) && !project.config.ios.info.contains_key(*text));
    let missing: BTreeSet<_> = texts.map(|(_, text)| *text).collect();
    for text in missing {
        println!("The app asks the user for something: say why with {text} under [ios.info] in uxide.toml.");
    }
    if project.config.ios.team.is_none() {
        println!("It is not signed: set `ios.team` in uxide.toml to sign it.");
    }
    println!("To archive and upload it, open the project with `uxide open ios`.");
    Ok(())
}

/// `uxide open ios`: the generated project in Xcode, for signing, archiving
/// and anything the configuration does not cover.
pub fn open() -> Result<(), String> {
    let project = Project::find()?;
    let folder = generate(&project)?;
    println!("Opening {}", folder.display());
    println!("This project is regenerated from uxide.toml: keep lasting changes there.");
    output(Command::new("open").arg(folder.join("App.xcodeproj"))).map(|_| ())
}
