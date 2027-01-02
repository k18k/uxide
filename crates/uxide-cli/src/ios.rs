//! iOS: generate the Xcode project, build, run in the simulator, hot reload.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering;
use std::time::Instant;

use crate::clean;
use crate::hot::Hot;
use crate::icons;
use crate::privacy::Reason;
use crate::project::{Config, Device, Orientation, Platform, Project, with_packages};
use crate::settings::{self, Build};
use crate::splash;
use crate::template::{self, Values, modules};
use crate::util::{
    VERBOSE, ensure_target, output, relative, remove, remove_folder, snapshot, succeeds, wait_for_change,
    write_if_changed, xml,
};
use crate::xcode;

pub const SIMULATOR_TARGET: &str = "aarch64-apple-ios-sim";
const DEVICE_TARGET: &str = "aarch64-apple-ios";
/// Everything that this file compiles for.
pub const TARGETS: [&str; 4] = [SIMULATOR_TARGET, DEVICE_TARGET, MAC_TARGET, "x86_64-apple-ios-macabi"];
pub const MAC_TARGET: &str = "aarch64-apple-ios-macabi";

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
pub fn plist_value(value: &toml::Value, indent: &str) -> String {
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

/// What the project in Xcode is for.
fn platform(project: &Project) -> Platform {
    if project.is_mac { Platform::Mac } else { Platform::Ios }
}

/// The folder in which Xcode builds.
fn builds(project: &Project) -> PathBuf {
    project.generated(&format!("{}-build", platform(project).name()))
}

/// Where Xcode builds an app for the Mac.
pub const MAC: &str = "generic/platform=macOS,variant=Mac Catalyst";

/// What the bundle of the app is called. On a Mac people see it: in the menu bar and in the Finder.
fn product(project: &Project) -> String {
    if !project.is_mac {
        return "App".to_string();
    }
    // What a file or the format of the project does not take.
    project.config.app.name.replace(['/', ':', '"', '\\', '$'], "-")
}

/// The folder that is the app, by its name.
pub fn bundle(project: &Project) -> String {
    format!("{}.app", product(project))
}

/// The settings of the project that an app for the Mac has and one for a phone does not.
fn mac_settings(project: &Project) -> Vec<(&'static str, String)> {
    let mut settings = vec![
        ("SUPPORTS_MACCATALYST", "YES".to_string()),
        ("DERIVE_MACCATALYST_PRODUCT_BUNDLE_IDENTIFIER", "NO".to_string()),
        // An app from outside of the App Store is only opened if it has this.
        ("ENABLE_HARDENED_RUNTIME", "YES".to_string()),
    ];
    if project.config.ios.team.is_none() {
        // Signed for this computer alone. A Mac starts nothing without a signature.
        settings.push(("CODE_SIGN_IDENTITY", "-".to_string()));
    }
    settings
}

/// Settings that Uxide needs too, so those of the app come after its own and not in their place.
const ADDED: [&str; 2] = ["HEADER_SEARCH_PATHS", "OTHER_LDFLAGS"];

/// A text as it stands between quotes in `project.pbxproj` and in a file with texts.
fn in_quotes(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n")
}

/// The texts of `Info.plist` in other languages: iOS looks for them in a folder for each.
fn write_translations(app: &Path, translated: &BTreeMap<String, toml::Table>) -> Result<(), String> {
    for entry in std::fs::read_dir(app).into_iter().flatten().flatten() {
        let name = entry.file_name().display().to_string();
        if name.strip_suffix(".lproj").is_some_and(|language| !translated.contains_key(language)) {
            remove_folder(&entry.path())?;
        }
    }
    for (language, texts) in translated {
        let lines = texts.iter().filter_map(|(key, text)| Some((key, text.as_str()?)));
        let lines: String =
            lines.map(|(key, text)| format!("\"{}\" = \"{}\";\n", in_quotes(key), in_quotes(text))).collect();
        write_if_changed(&app.join(format!("{language}.lproj/InfoPlist.strings")), lines.as_bytes())?;
    }
    Ok(())
}

/// Writes the Xcode project for this app and returns its folder.
pub fn generate(project: &Project) -> Result<PathBuf, String> {
    let (platform, is_mac) = (platform(project), project.is_mac);
    // To try an app in a window nobody has to change its configuration, as with Linux.
    if !is_mac {
        project.require(platform)?;
    }
    let folder = project.generated(platform.name());
    project.sign(platform.name())?;
    let config = &project.config;

    let mut settings = String::new();
    let mut setting = |key: &str, value: &str| {
        settings.push_str(&format!("\t\t\t\t\"{key}\" = \"{}\";\n", in_quotes(value)));
    };
    if let Some(team) = &config.ios.team {
        setting("DEVELOPMENT_TEAM", team);
    }
    if is_mac {
        for (key, value) in mac_settings(project) {
            setting(key, &value);
        }
    }
    let packaged = packaged(project, &folder);
    let mut entitlements = config.ios.entitlements.clone();
    if is_mac {
        // The App Store wants the sandbox. It is there in every build, so that an app does not
        // meet it for the first time when it is shipped.
        for key in ["com.apple.security.app-sandbox", "com.apple.security.network.client"] {
            entitlements.entry(key.to_string()).or_insert_with(|| true.into());
        }
    }
    let has_module = |file: &str| packaged.contains(&file);
    let wakes = !is_mac && has_module("UxideWaking.swift");
    for (_, wanted) in modules::all().entitlements(is_mac).iter().filter(|(file, _)| packaged.contains(&file.as_str()))
    {
        for (key, value) in wanted {
            // A Mac starts no program with such a right that nobody of Apple's program has signed. Without a
            // team the app runs without it, and the module says so when it is called.
            if is_mac && config.ios.team.is_none() && key.starts_with("com.apple.developer.") {
                println!("note: without `team` under [ios] in uxide.toml the app runs without `{key}`");
                continue;
            }
            entitlements.entry(key.clone()).or_insert_with(|| value.clone());
        }
    }
    if !config.app.domains.is_empty() && config.ios.team.is_some() {
        // Apple checks this right when signing, so it needs a team.
        let domains: Vec<String> = config.app.domains.iter().map(|domain| format!("applinks:{domain}")).collect();
        entitlements.entry("com.apple.developer.associated-domains".to_string()).or_insert_with(|| domains.into());
    }
    if !entitlements.is_empty() {
        setting("CODE_SIGN_ENTITLEMENTS", "App.entitlements");
        write_if_changed(&folder.join("App.entitlements"), signed_plist(&entitlements, config.ios_id()).as_bytes())?;
    } else {
        remove(&folder.join("App.entitlements"))?;
    }
    // These stand behind those of the template, and in this format the last one wins.
    for (key, value) in config.ios.build_settings.iter().filter(|(key, _)| !ADDED.contains(&key.as_str())) {
        setting(key, value);
    }
    let added = |key: &str| config.ios.build_settings.get(key).map(|value| format!(" {}", in_quotes(value)));
    let (mut entries, translated) = config.ios_info();
    write_translations(&folder.join("App"), &translated)?;
    // A server on the developer's computer rarely has HTTPS. This allows plain
    // HTTP for local addresses only.
    entries.entry("NSAppTransportSecurity".to_string()).or_insert_with(|| {
        let mut security = toml::Table::new();
        security.insert("NSAllowsLocalNetworking".into(), true.into());
        security.into()
    });
    if let Some(scheme) = &config.app.scheme {
        let mut kind = toml::Table::new();
        kind.insert("CFBundleURLName".into(), config.ios_id().into());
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
    if is_mac {
        let mac = &config.mac;
        let sizes =
            [("UxideFirstWindow", mac.width, mac.height), ("UxideSmallestWindow", mac.min_width, mac.min_height)];
        for (name, width, height) in sizes {
            let mut size = toml::Table::new();
            size.insert("width".into(), i64::from(width).into());
            size.insert("height".into(), i64::from(height).into());
            entries.insert(name.to_string(), size.into());
        }
        // One window, which is the app.
        let mut scenes = toml::Table::new();
        scenes.insert("UIApplicationSupportsMultipleScenes".into(), false.into());
        entries.insert("UIApplicationSceneManifest".to_string(), scenes.into());
        if let Some(category) = &config.mac.category {
            entries.insert("LSApplicationCategoryType".to_string(), category.clone().into());
        }
    }
    if wakes {
        entries.insert("UxideGroup".to_string(), group(config.ios_id()).into());
    }
    if !is_mac && (has_module("UxideRinging.swift") || has_module("UxideCallSound.swift")) {
        // Without both, iOS starts no app for a call, and a call falls silent behind the lock.
        let modes = entries.entry("UIBackgroundModes".to_string()).or_insert_with(|| toml::Value::Array(Vec::new()));
        if let toml::Value::Array(modes) = modes {
            for mode in ["voip", "audio"] {
                if !modes.iter().any(|own| own.as_str() == Some(mode)) {
                    modes.push(mode.into());
                }
            }
        }
    }
    if !entries.contains_key("UILaunchScreen") && !entries.contains_key("UILaunchStoryboardName") {
        let mut screen = toml::Table::new();
        screen.insert("UIColorName".into(), "SplashBackground".into());
        screen.insert("UIImageName".into(), "Splash".into());
        entries.insert("UILaunchScreen".to_string(), screen.into());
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
    project.copy_native(platform, &folder.join("App/Native"), &["swift"])?;

    let mut values = Values::new();
    // 6 is the Mac: controls look and measure like those of other programs there. With the number
    // of the iPad everything would be drawn smaller than it is, and blurred by that.
    values.insert("product", product(project));
    let devices = &config.ios.devices;
    let devices =
        [(Device::Iphone, "1"), (Device::Ipad, "2")].into_iter().filter(|(device, _)| devices.contains(device));
    let devices: Vec<_> = devices.map(|(_, number)| number).collect();
    values.insert("device_family", if is_mac { "6".to_string() } else { devices.join(",") });
    values.insert("scenes_generated", if is_mac { "NO" } else { "YES" }.to_string());
    values.insert("name", config.app.name.replace('"', "\\\""));
    values.insert("id", config.ios_id().to_string());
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
    values.insert("ios_more_headers", added("HEADER_SEARCH_PATHS").unwrap_or_default());
    values.insert("ios_more_flags", added("OTHER_LDFLAGS").unwrap_or_default());
    values.insert("regions", languages.iter().map(|language| format!("\t\t\t\t\"{language}\",\n")).collect());
    values.insert("ios_info", info);
    values.insert("lib", project.lib.clone());
    values.insert("package", project.package.clone());
    values.insert("project_dir", project.dir.display().to_string());
    values.insert("target_dir", project.target_dir.display().to_string());
    let settings = [Build::Debug, Build::Release].map(|build| settings::write(project, build));
    for (name, file) in ["debug_settings", "release_settings"].into_iter().zip(settings) {
        values.insert(name, file?.display().to_string());
    }
    // For a build that Xcode starts by itself.
    values.insert("variant", project.variant.clone().unwrap_or_default());
    values.insert("has_packages", if project.packages().is_some() { "YES" } else { "" }.to_string());
    let of_modules = modules::all().ios_packages.iter().filter(|(file, _)| packaged.contains(&file.as_str()));
    let packages = with_packages(&config.ios.packages, of_modules.flat_map(|(_, packages)| packages));
    let waking = if wakes { Some(write_waking(project, &folder, &values)?) } else { None };
    if !wakes {
        // Xcode would complain about what is left of an earlier one.
        let _ = std::fs::remove_dir_all(folder.join("Wake"));
    }
    let of_system = modules::all().ios_libraries.iter().filter(|(file, _)| packaged.contains(&file.as_str()));
    let of_system: String = of_system.flat_map(|(_, names)| names).map(|name| format!(" -l{name}")).collect();
    let flags = if wakes { shared_flags(config, &of_system) } else { None };
    let shared = [Build::Debug, Build::Release]
        .map(|build| flags.as_ref().map(|_| shared_code(project, build)).unwrap_or_default());
    let waking = waking.as_deref().map(|settings| (settings, &shared));
    values.extend(xcode::parts(&config.ios, &packages, config.app.assets.is_some(), waking));
    if flags.is_some() {
        write_if_changed(&folder.join("Shared-Info.plist"), shared_info(config).as_bytes())?;
    }
    values.insert("shares", if flags.is_some() { "YES" } else { "" }.to_string());
    values.insert("shared_flags", flags.unwrap_or_default());
    for (name, shared) in ["shared_debug", "shared_release"].into_iter().zip(shared) {
        values.insert(name, if shared.is_empty() { shared } else { format!("\t\t\t\t{shared}\n") });
    }
    values.insert("ios_libraries", of_system);
    let sources = modules::all().swift(is_mac).iter().map(|(file, _)| file.as_str());
    let that_wait: Vec<_> = sources.filter(|file| modules::all().changes_project(file, is_mac)).collect();
    values.insert("packaged_modules", that_wait.join(" "));
    values.insert("linked_modules", packaged.join(" "));
    project.copy_assets(&folder.join("assets"))?;
    if let Ok(lock) = std::fs::read(project.dir.join(PACKAGE_LOCK)) {
        write_if_changed(&folder.join(XCODE_LOCK), &lock)?;
    }
    template::write(template::IOS, &folder, &values)?;
    let sources: Vec<_> = modules::all().swift(is_mac).iter().collect();
    write_if_changed(&folder.join(PRIVACY), config.ios.privacy.manifest(&reasons(&sources)).as_bytes())?;
    for (name, contents) in modules::all().swift(is_mac) {
        write_if_changed(&folder.join("Modules").join(name), contents.as_bytes())?;
        // `build-rust.sh` decides during a build which of them are needed.
        let compiled = folder.join("App/Modules").join(name);
        if !compiled.is_file() {
            // One that changes the project waits until the app is seen to call it.
            let waits = that_wait.contains(&name.as_str());
            write_if_changed(&compiled, if waits { NOT_USED } else { contents }.as_bytes())?;
        }
    }
    // Names from before 0.1.2; Xcode compiles everything in `App/`.
    remove(&folder.join("App/UxideDevice.swift"))?;
    remove(&folder.join("App/UxideNetwork.swift"))?;

    let icon = icons::load(project)?;
    splash::load(project)?.write_ios(&folder.join("App/Assets.xcassets"))?;
    icons::write_opaque(&icon, 1024, &folder.join("App/Assets.xcassets/AppIcon.appiconset/icon.png"))?;
    Ok(folder)
}

/// Where the app and its program for messages keep their files together.
fn group(id: &str) -> String {
    format!("group.{id}")
}

/// Entitlements with the id of the app in them: Xcode registers them at Apple, also for the program for messages,
/// whose own id is another one.
fn signed_plist(entries: &BTreeMap<String, toml::Value>, id: &str) -> String {
    plist(entries).replace("$(UXIDE_APP_ID)", id)
}

fn plist(entries: &BTreeMap<String, toml::Value>) -> String {
    let entries: String =
        entries.iter().map(|(key, value)| format!("\t<key>{}</key>\n{}", xml(key), plist_value(value, "\t"))).collect();
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\">\n<dict>\n{entries}</dict>\n</plist>\n")
}

/// Where the code of the app and of the program for messages is once for both: in a release and on an iPhone.
fn shared_code(project: &Project, build: Build) -> String {
    let target = project.target_dir.display().to_string();
    let path = format!("{target}/$(RUST_TARGET)/$(RUST_PROFILE)/uxide-shared/UxideShared.framework/UxideShared");
    // As in `build-rust.sh`.
    let sdk = if build == Build::Release { "iphone*" } else { "iphoneos*" };
    format!("\"UXIDE_CODE[sdk={sdk}]\" = \"{}\";", in_quotes(&path))
}

/// What that framework is linked with, besides the libraries that Rust asks for. `None` if only Xcode can do
/// it, and then both programs get the code: Rust may call functions of a compiled framework.
fn shared_flags(config: &Config, of_system: &str) -> Option<String> {
    let own = config.ios.build_settings.get("OTHER_LDFLAGS").map(String::as_str).unwrap_or_default();
    let is_plain = |c: char| c.is_ascii_alphanumeric() || " -_,./+=:".contains(c);
    if !config.ios.xcframeworks.is_empty() || !own.chars().all(is_plain) {
        return None;
    }
    let frameworks: String = config.ios.frameworks.iter().map(|name| format!(" -framework {name}")).collect();
    Some(format!("{frameworks}{of_system} {own}").trim().to_string())
}

fn shared_info(config: &Config) -> String {
    let info: BTreeMap<String, toml::Value> = [
        ("CFBundleExecutable", "UxideShared".to_string()),
        ("CFBundleIdentifier", format!("{}.shared", config.ios_id())),
        ("CFBundleInfoDictionaryVersion", "6.0".to_string()),
        ("CFBundleName", "UxideShared".to_string()),
        ("CFBundlePackageType", "FMWK".to_string()),
        ("CFBundleShortVersionString", config.app.version.clone()),
        ("CFBundleVersion", config.app.build.to_string()),
        ("MinimumOSVersion", config.ios.deployment_target.clone()),
    ]
    .map(|(key, text)| (key.to_string(), text.into()))
    .into();
    plist(&info)
}

/// The program inside of the app that iOS starts for a message of a server; see `Notifications::on_wake`. It is
/// linked to the same Rust library, of which it takes only what `#[uxide::wake]` calls. Returns its settings.
fn write_waking(project: &Project, folder: &Path, app: &Values) -> Result<String, String> {
    let config = &project.config;
    let wake = folder.join("Wake");
    let of_modules = modules::all()
        .swift(false)
        .iter()
        .filter(|(name, _)| ["UxideSecrets.swift", "UxideWoken.swift", "UxideButtons.swift"].contains(&name.as_str()));
    for (name, contents) in of_modules {
        write_if_changed(&wake.join(name), contents.as_bytes())?;
    }
    write_if_changed(&wake.join("UxideModules.swift"), include_bytes!("../templates/ios/App/UxideModules.swift"))?;
    write_if_changed(&wake.join("UxideWake.swift"), include_bytes!("../templates/ios-wake/UxideWake.swift"))?;
    let id = config.ios_id();
    let value = |text: &str| toml::Value::String(text.to_string());
    let mut extension = toml::Table::new();
    extension.insert("NSExtensionPointIdentifier".into(), value("com.apple.usernotifications.service"));
    extension.insert("NSExtensionPrincipalClass".into(), value("UxideWake"));
    let mut info: BTreeMap<String, toml::Value> = [
        ("CFBundleDevelopmentRegion", "en"),
        ("CFBundleDisplayName", config.app.name.as_str()),
        ("CFBundleExecutable", "$(EXECUTABLE_NAME)"),
        ("CFBundleIdentifier", "$(PRODUCT_BUNDLE_IDENTIFIER)"),
        ("CFBundleInfoDictionaryVersion", "6.0"),
        ("CFBundleName", "$(PRODUCT_NAME)"),
        ("CFBundlePackageType", "XPC!"),
        ("CFBundleShortVersionString", "$(MARKETING_VERSION)"),
        ("CFBundleVersion", "$(CURRENT_PROJECT_VERSION)"),
        ("UxideGroup", &group(id)),
    ]
    .map(|(key, text)| (key.to_string(), value(text)))
    .into();
    info.insert("NSExtension".into(), extension.into());
    let mut security = toml::Table::new();
    security.insert("NSAllowsLocalNetworking".into(), true.into());
    info.insert("NSAppTransportSecurity".into(), security.into());
    write_if_changed(&folder.join("Wake-Info.plist"), plist(&info).as_bytes())?;
    let shared = modules::all().ios_entitlements.iter().find(|(file, _)| file == "UxideWaking.swift");
    let shared = shared.map(|(_, wanted)| wanted.clone()).unwrap_or_default();
    write_if_changed(&folder.join("Wake.entitlements"), signed_plist(&shared, id).as_bytes())?;
    let lib = format!("{}/$(RUST_TARGET)/$(RUST_PROFILE)/lib{}.a", project.target_dir.display(), project.lib);
    let code = "$(UXIDE_CODE)";
    let frameworks: String = config.ios.frameworks.iter().map(|name| format!(" -framework {name}")).collect();
    let mut settings = vec![
        ("PRODUCT_BUNDLE_IDENTIFIER", format!("{id}.wake")),
        ("MARKETING_VERSION", app["version"].clone()),
        ("CURRENT_PROJECT_VERSION", app["build"].clone()),
        ("TARGETED_DEVICE_FAMILY", app["device_family"].clone()),
        ("HEADER_SEARCH_PATHS", "$(SRCROOT)/include".to_string()),
        ("RUST_TARGET[sdk=iphoneos*]", "aarch64-apple-ios".to_string()),
        ("RUST_TARGET[sdk=iphonesimulator*]", "aarch64-apple-ios-sim".to_string()),
        ("EXCLUDED_ARCHS[sdk=iphonesimulator*]", "x86_64".to_string()),
        // The library is the one of the app, and all of it has to link before what is not called goes.
        ("UXIDE_CODE", lib),
        ("OTHER_LDFLAGS", format!("\"{code}\"{frameworks} -lc++ -Wl,-dead_strip,-dead_strip_dylibs,-S,-x")),
    ];
    if let Some(team) = &config.ios.team {
        settings.push(("DEVELOPMENT_TEAM", team.clone()));
    }
    Ok(settings.iter().map(|(key, value)| format!("\"{key}\" = \"{}\"; ", in_quotes(value))).collect())
}

/// Which versions of Swift packages a build has used, next to `Cargo.lock` for
/// the same reason.
const PACKAGE_LOCK: &str = "Package.resolved";
const PRIVACY: &str = "App/PrivacyInfo.xcprivacy";
/// What `build-rust.sh` writes in the place of a module that stays out.
const NOT_USED: &str = "// The app does not use it.\n";
const XCODE_LOCK: &str = "App.xcodeproj/project.xcworkspace/xcshareddata/swiftpm/Package.resolved";

/// Whether the last build has found that the app calls this module.
fn is_used((name, contents): &modules::Source, folder: &Path) -> bool {
    std::fs::read(folder.join("App/Modules").join(name)).is_ok_and(|now| now == contents.as_bytes())
}

/// The modules in the app that change the project: they are built on Swift
/// packages of others, or need an entitlement.
fn packaged(project: &Project, folder: &Path) -> Vec<&'static str> {
    let all = modules::all().swift(project.is_mac).iter();
    let used = all.filter(|source| is_used(source, folder)).map(|(name, _)| name.as_str());
    used.filter(|name| modules::all().changes_project(name, project.is_mac)).collect()
}

/// Why these modules use parts of the system that Apple wants a reason for.
fn reasons(used: &[&modules::Source]) -> Vec<&'static Reason> {
    let of_used = modules::all().ios_privacy.iter().filter(|(file, _)| used.iter().any(|(name, _)| name == file));
    of_used.flat_map(|(_, reasons)| reasons).collect()
}

pub fn derived(project: &Project) -> PathBuf {
    builds(project)
}

/// Compiles the Rust code before Xcode does, with the same script: here cargo
/// shows what it is doing, and an error is not lost between Xcode's messages.
/// The compiled code then tells which Swift packages and entitlements belong into
/// the project.
pub fn compile(project: &Project, folder: &Path, platform: &str, profile: &str) -> Result<bool, String> {
    crate::patch::prepare(project, profile == "release")?;
    let script = folder.join("build-rust.sh");
    let run = || {
        succeeds(
            Command::new("sh")
                .arg(&script)
                .env("PLATFORM_NAME", platform)
                .env("RUST_PROFILE", profile)
                .env("ARCHS", if project.is_mac && profile == "release" { "x86_64 arm64" } else { "arm64" })
                .env("SRCROOT", folder)
                .env("UXIDE_ADDS_PACKAGES", "YES")
                .env("IPHONEOS_DEPLOYMENT_TARGET", &project.config.ios.deployment_target)
                .envs(project.build_env()),
        )
    };
    let (before, old) = (packaged(project, folder), std::fs::read(&script).ok());
    if !run() {
        return Ok(false);
    }
    if packaged(project, folder) != before {
        generate(project)?;
        // Now that the app is known to have a program for messages, the script makes the framework for both. In the
        // first build of such an app it did not know yet.
        if std::fs::read(&script).ok() != old {
            return Ok(run());
        }
    }
    Ok(true)
}

/// How a run of Xcode has ended.
enum Outcome {
    Worked,
    Failed,
    /// It wanted to sign for developers, and the team has registered no device. With what Xcode
    /// has said about it, which is not on the screen yet.
    NoDevice(Vec<String>),
}

impl Outcome {
    fn worked(self) -> bool {
        if let Outcome::NoDevice(said) = &self {
            said.iter().for_each(|line| println!("{line}"));
        }
        matches!(self, Outcome::Worked)
    }
}

/// Builds the app with Xcode. Returns whether it worked.
pub fn xcodebuild(
    project: &Project,
    folder: &Path,
    configuration: &str,
    destination: &str,
    action: &str,
    extra: &[&str],
) -> bool {
    try_xcodebuild(project, folder, configuration, destination, action, extra).worked()
}

fn try_xcodebuild(
    project: &Project,
    folder: &Path,
    configuration: &str,
    destination: &str,
    action: &str,
    extra: &[&str],
) -> Outcome {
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
        .arg(action);
    let built = run_xcode(&mut build);
    if matches!(built, Outcome::Worked)
        && !project.config.ios.packages.is_empty()
        && let Ok(lock) = std::fs::read(folder.join(XCODE_LOCK))
        && let Err(error) = write_if_changed(&project.dir.join(PACKAGE_LOCK), &lock)
    {
        println!("{error}");
    }
    built
}

/// Runs Xcode without the complaints that it has about every project of this kind.
pub fn without_noise(command: &mut Command) -> bool {
    run_xcode(command).worked()
}

fn is_noise(line: &str) -> bool {
    let noise = [
        "IDERunDestination: Supported platforms",
        "IDESchemeActionsInvocationRecord",
        "/SDKExplicitPrecompiledModules/",
        "Run script build phase 'Build Rust'",
        "Run script build phase 'Embed Shared'",
        // Named by the app and by Uxide, or by two libraries.
        "ignoring duplicate libraries",
    ];
    noise.iter().any(|noise| line.contains(noise))
}

fn run_xcode(command: &mut Command) -> Outcome {
    let Ok(mut xcode) = command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn() else {
        println!("could not run xcodebuild");
        return Outcome::Failed;
    };
    let said = xcode.stdout.take().map(BufReader::new);
    let said = std::thread::spawn(move || {
        let (mut has_no_device, mut about_signing) = (false, Vec::new());
        for line in said.into_iter().flat_map(|said| said.split(b'\n').map_while(Result::ok)) {
            let line = String::from_utf8_lossy(&line).into_owned();
            let is_no_device = line.contains("has no devices from which to generate a provisioning profile");
            has_no_device |= is_no_device;
            // The second follows from the first, and comes after it.
            if is_no_device || line.contains("error: No profiles for") {
                about_signing.push(line);
            } else if !is_noise(&line) {
                println!("{line}");
            }
        }
        (has_no_device, about_signing)
    });
    let messages = xcode.stderr.take().map(BufReader::new);
    for line in messages.into_iter().flat_map(|messages| messages.lines().map_while(Result::ok)) {
        if !is_noise(&line) {
            eprintln!("{line}");
        }
    }
    let worked = xcode.wait().is_ok_and(|status| status.success());
    let (has_no_device, about_signing) = said.join().unwrap_or_default();
    if has_no_device && !worked {
        return Outcome::NoDevice(about_signing);
    }
    about_signing.iter().for_each(|line| println!("{line}"));
    if worked { Outcome::Worked } else { Outcome::Failed }
}

/// Gives the app in an archive without a signature one that says what it may use of the system.
/// Xcode takes that over into the file for the App Store, and would not know it otherwise.
fn keep_entitlements(project: &Project, folder: &Path, app: &Path) -> Result<(), String> {
    let Ok(wanted) = std::fs::read_to_string(folder.join("App.entitlements")) else {
        return Ok(());
    };
    let team = format!("{}.", project.config.ios.team.as_deref().unwrap_or_default());
    let id = project.config.ios_id();
    let known = [
        ("$(AppIdentifierPrefix)", team.as_str()),
        ("$(TeamIdentifierPrefix)", &team),
        ("$(PRODUCT_BUNDLE_IDENTIFIER)", id),
        ("$(CFBundleIdentifier)", id),
    ];
    let wanted = known.iter().fold(wanted, |text, (name, value)| text.replace(name, value));
    if wanted.contains("$(") {
        return Err(
            "a value under [ios.entitlements] has a variable that only Xcode knows: connect an iPhone to this \
                    Mac once, so that Xcode can sign the archive itself"
                .to_string(),
        );
    }
    let file = builds(project).join("archive.entitlements");
    write_if_changed(&file, wanted.as_bytes())?;
    // What is inside comes first: the signature of the app covers it.
    for part in std::fs::read_dir(app.join("Frameworks")).into_iter().flatten().flatten() {
        output(Command::new("codesign").args(["--force", "--sign", "-"]).arg(part.path()))?;
    }
    let mut sign = Command::new("codesign");
    sign.args(["--force", "--sign", "-", "--generate-entitlement-der", "--entitlements"]).arg(&file).arg(app);
    output(&mut sign).map(drop)
}

pub fn build_for_simulator(project: &Project, simulator: &Simulator) -> Result<bool, String> {
    ensure_target(SIMULATOR_TARGET)?;
    let folder = generate(project)?;
    let built = compile(project, &folder, "iphonesimulator", "debug")?
        && xcodebuild(
            project,
            &folder,
            "Debug",
            &format!("platform=iOS Simulator,id={}", simulator.udid),
            "build",
            &[],
        );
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
    start.args(["simctl", "launch", "--terminate-running-process", &simulator.udid, project.config.ios_id()]);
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
    let mut project = Project::find()?.without_packages();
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
            let is_ready = built && publish_hot(project, &reload, &hot_file, generation, true);
            if is_ready {
                launch(project, &simulator, Some(&hot_file))?;
                println!("Running ({:.1} s).", started.elapsed().as_secs_f32());
            }
            Ok(is_ready)
        });
        result.unwrap_or_else(|error| {
            println!("error: {error}");
            false
        })
    };
    let mut seen = snapshot(&project.workspace_root);
    let mut is_running = start(&project, &mut generation);

    println!("Hot reload is on. Edit the app's `src/`. Press Ctrl-C to stop.");
    loop {
        let changed = wait_for_change(&project.workspace_root, &mut seen);
        let name = changed.as_ref().map_or("a file".to_string(), |path| relative(path, &project.workspace_root));
        println!("\nChanged: {name}");

        // Only the app's own code can be swapped; anything else needs a restart.
        let is_app_code = changed.as_ref().is_some_and(|path| project.is_app_code(path));
        if is_running && is_app_code {
            let started = Instant::now();
            if publish_hot(&project, &reload, &hot_file, &mut generation, false) {
                println!("Reloaded ({:.1} s).", started.elapsed().as_secs_f32());
            }
        } else {
            if !is_app_code {
                println!("This is not the app's own code: restarting the app.");
            }
            match Project::find() {
                Ok(fresh) => project = fresh.without_packages(),
                Err(error) => {
                    println!("error: {error}");
                    continue;
                }
            }
            is_running = start(&project, &mut generation);
        }
    }
}

/// Builds the app's code as a dynamic library and makes it the current one.
/// Returns whether it worked.
/// `is_first` is before a start of the app.
pub fn publish_hot(project: &Project, reload: &Path, hot_file: &Path, generation: &mut usize, is_first: bool) -> bool {
    let target = if project.is_mac { MAC_TARGET } else { SIMULATOR_TARGET };
    let result = (|| -> Result<(), String> {
        let sysroot = output(Command::new("rustc").current_dir(&project.dir).args(["--print", "sysroot"]))?;
        let std_libraries = Path::new(sysroot.trim()).join(format!("lib/rustlib/{target}/lib"));
        // Link the standard library and the framework dynamically, so that
        // every version of the app shares the one copy that is already loaded.
        let flags = format!("-C prefer-dynamic -C link-arg=-Wl,-rpath,{}", std_libraries.display());
        let hot = Hot {
            project,
            target,
            prepare: &|command| {
                let version = &project.config.ios.deployment_target;
                command.env("RUSTFLAGS", &flags).env("IPHONEOS_DEPLOYMENT_TARGET", version);
                Ok(())
            },
            // Names are two thirds of the library, and it is copied and signed each time.
            link: &["-Wl,-S,-x"],
            name: "-Wl,-install_name,",
            ending: "dylib",
        };
        let Some(source) = hot.compile(is_first)? else {
            return Err("the build failed (see above)".to_string());
        };

        // The loader recognises a library by its path and name, so every
        // version gets its own.
        *generation += 1;
        let library = reload.join(format!("app-{generation}.dylib"));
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

/// Builds the archive, which holds the app and its symbols.
pub fn archive(project: &Project) -> PathBuf {
    builds(project).join("App.xcarchive")
}

/// The app as one file, for the App Store.
pub fn package(project: &Project) -> PathBuf {
    builds(project).join("export")
}

/// The options that let Xcode sign with a key of App Store Connect instead of
/// an account that is signed in, as a CI needs it.
pub fn api_key() -> Result<Vec<String>, String> {
    let read = |name: &str| std::env::var(name).ok().filter(|value| !value.is_empty());
    match (read("UXIDE_APPLE_KEY"), read("UXIDE_APPLE_KEY_ID"), read("UXIDE_APPLE_ISSUER")) {
        (None, None, None) => Ok(Vec::new()),
        (Some(key), Some(id), Some(issuer)) => {
            let key = std::path::absolute(&key).map_err(|error| format!("could not find {key}: {error}"))?;
            if !key.is_file() {
                return Err(format!("UXIDE_APPLE_KEY names {}, which is not a file", key.display()));
            }
            let options = [
                "-authenticationKeyPath",
                &key.display().to_string(),
                "-authenticationKeyID",
                &id,
                "-authenticationKeyIssuerID",
                &issuer,
            ];
            Ok(options.map(str::to_string).to_vec())
        }
        _ => Err("a key of App Store Connect needs all of UXIDE_APPLE_KEY, UXIDE_APPLE_KEY_ID and UXIDE_APPLE_ISSUER"
            .to_string()),
    }
}

/// Keeps the names and lines of the code for `uxide symbolicate`.
pub fn keep_symbols(project: &Project, from: &Path) -> Result<(), String> {
    let app = &project.config.app;
    let shared = from.join("UxideShared.framework.dSYM/Contents/Resources/DWARF/UxideShared");
    let own = from.join(format!("{}.dSYM/Contents/Resources/DWARF/App", bundle(project)));
    let source = if shared.is_file() { shared } else { own };
    if let Ok(contents) = std::fs::read(source) {
        write_if_changed(
            &project.symbols(&app.version, app.build.into()).join(platform(project).name()).join("App"),
            &contents,
        )?;
    }
    Ok(())
}

/// `uxide build ios`: an optimized build for a device, or, as an archive, the
/// signed file for the App Store.
pub fn build(as_archive: bool) -> Result<(), String> {
    let project = Project::find()?;
    let has_team = project.config.ios.team.is_some();
    if as_archive && !has_team {
        return Err("the App Store takes only signed apps: set `team` under [ios] in uxide.toml, \
                    see https://docs.uxide.dev/guide/ship.html#ios"
            .to_string());
    }
    ensure_target(DEVICE_TARGET)?;
    println!("Building for a device (release)…");
    let app = optimized(&project, as_archive)?;
    if as_archive {
        export(&project, "app-store-connect", "export")?;
        println!("Built and signed for the App Store: {}", package(&project).display());
        println!("`uxide submit ios` uploads it.");
        return Ok(());
    }
    println!("Built {} ({})", app.display(), clean::readable(clean::size(&app)));
    if !has_team {
        println!("It is not signed: set `ios.team` in uxide.toml to sign it.");
    }
    println!("For the App Store: `uxide build ios --archive`.");
    Ok(())
}

/// Makes the optimized app, for a phone or for the Mac, and says what is missing in it. Returns
/// where it is.
pub fn optimized(project: &Project, as_archive: bool) -> Result<PathBuf, String> {
    let is_mac = project.is_mac;
    let key = api_key()?;
    let folder = generate(project)?;
    if !compile(project, &folder, if is_mac { "macosx" } else { "iphoneos" }, "release")? {
        return Err("the build failed".to_string());
    }
    let all = modules::all().swift(is_mac);
    let used: Vec<_> = all.iter().filter(|source| is_used(source, &folder)).collect();
    let privacy = &project.config.ios.privacy;
    write_if_changed(&folder.join(PRIVACY), privacy.manifest(&reasons(&used)).as_bytes())?;
    let mut extra: Vec<&str> = Vec::new();
    if is_mac {
        extra.push("ONLY_ACTIVE_ARCH=NO");
    } else if project.config.ios.team.is_none() {
        // Without a team the app cannot be signed; it still builds, for checking.
        extra.push("CODE_SIGNING_ALLOWED=NO");
    }
    let archive = archive(project).display().to_string();
    if as_archive {
        extra.extend(["-archivePath", &archive, "-allowProvisioningUpdates"]);
        extra.extend(key.iter().map(String::as_str));
    }
    let action = if as_archive { "archive" } else { "build" };
    let destination = if is_mac { MAC } else { "generic/platform=iOS" };
    let outcome = try_xcodebuild(project, &folder, "Release", destination, action, &extra);
    if let (Outcome::NoDevice(_), true) = (&outcome, as_archive && !is_mac) {
        println!("The team has registered no iPhone, so the archive has no signature for developers.");
        println!("The file for the App Store does not need it and gets its own.");
        extra.push("CODE_SIGNING_ALLOWED=NO");
        if !xcodebuild(project, &folder, "Release", destination, action, &extra) {
            return Err("the build failed".to_string());
        }
        let app = Path::new(&archive).join("Products/Applications").join(bundle(project));
        keep_entitlements(project, &folder, &app)?;
    } else if !outcome.worked() {
        return Err("the build failed".to_string());
    }
    if !is_mac {
        crate::patch::released(project, Platform::Ios, used.iter().map(|(name, _)| name.clone()).collect())?;
    }
    if let Some(names) = modules::left_out(all, &used) {
        println!("Not used by the app, so not in it: {names}");
    }
    let has = |file: &str| used.iter().any(|(name, _)| *name == file);
    let texts = modules::all().ios_info.iter().filter(|(file, _)| has(file)).flat_map(|(_, texts)| texts);
    let missing: BTreeSet<_> = texts.filter(|text| !project.config.ios.info.contains_key(*text)).collect();
    for text in missing {
        println!("The app asks the user for something: say why with {text} under [ios.info] in uxide.toml.");
    }
    let products =
        derived(project).join("Build/Products").join(if is_mac { "Release-maccatalyst" } else { "Release-iphoneos" });
    let place = if as_archive { Path::new(&archive).join("Products/Applications") } else { products.clone() };
    let built = place.join(bundle(project));
    let mut code = std::fs::read(built.join(if is_mac { "Contents/MacOS/App" } else { "App" })).unwrap_or_default();
    code.extend(std::fs::read(built.join("Frameworks/UxideShared.framework/UxideShared")).unwrap_or_default());
    for (api, name) in privacy.missing(&reasons(&used), &code) {
        println!(
            "The app uses {} ({api}). The App Store wants the reason: say it with {api} under [ios.privacy.reasons] \
             in uxide.toml, see https://docs.uxide.dev/guide/ship.html#what-apple-wants-to-know",
            name.trim_start_matches("_OBJC_CLASS_$_").trim_start_matches('_')
        );
    }
    let symbols = if as_archive { Path::new(&archive).join("dSYMs") } else { products };
    keep_symbols(project, &symbols)?;
    Ok(built)
}

/// Makes the file for the App Store out of the archive, or uploads it.
pub fn export(project: &Project, method: &str, destination: &str) -> Result<(), String> {
    let team = project.config.ios.team.as_deref().unwrap_or_default();
    let options = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\"><dict>\n\
         <key>method</key><string>{method}</string>\n\
         <key>destination</key><string>{destination}</string>\n\
         <key>teamID</key><string>{}</string>\n\
         <key>signingStyle</key><string>automatic</string>\n\
         <key>manageAppVersionAndBuildNumber</key><false/>\n</dict></plist>\n",
        xml(team)
    );
    let file = builds(project).join("export.plist");
    write_if_changed(&file, options.as_bytes())?;
    let mut command = Command::new("xcodebuild");
    command
        .args(["-exportArchive", "-allowProvisioningUpdates", "-archivePath"])
        .arg(archive(project))
        .arg("-exportOptionsPlist")
        .arg(&file)
        .arg("-exportPath")
        .arg(package(project))
        .args(api_key()?);
    if without_noise(&mut command) { Ok(()) } else { Err(format!("the {destination} failed (see above)")) }
}

/// `uxide submit ios`: uploads the archive to App Store Connect, where it
/// appears in TestFlight.
pub fn submit(project: &Project) -> Result<(), String> {
    let info = archive(project).join("Info.plist");
    let read = |key: &str| {
        let place = format!("Print :ApplicationProperties:{key}");
        output(Command::new("/usr/libexec/PlistBuddy").args(["-c", &place]).arg(&info))
    };
    let app = &project.config.app;
    let (Ok(version), Ok(build)) = (read("CFBundleShortVersionString"), read("CFBundleVersion")) else {
        return Err(format!("there is no archive yet: run `uxide build {} --archive` first", platform(project).name()));
    };
    if (version.trim(), build.trim()) != (app.version.as_str(), app.build.to_string().as_str()) {
        return Err(format!(
            "the archive is version {} ({}), but uxide.toml says {} ({}): run `uxide build {} --archive` again",
            version.trim(),
            build.trim(),
            app.version,
            app.build,
            platform(project).name()
        ));
    }
    println!("Uploading version {} ({}) to App Store Connect…", app.version, app.build);
    export(project, "app-store-connect", "upload")?;
    println!("Uploaded. Apple looks at it for some minutes, then it is in TestFlight.");
    Ok(())
}

/// `uxide open ios`: the generated project in Xcode, for signing, archiving
/// and anything the configuration does not cover.
pub fn open() -> Result<(), String> {
    ensure_target(SIMULATOR_TARGET)?;
    open_project(&Project::find()?)
}

pub fn open_project(project: &Project) -> Result<(), String> {
    let folder = generate(project)?;
    // That shows which Swift packages belong into the project. With a mistake in
    // the code it opens as well, and Xcode shows it too.
    compile(project, &folder, if project.is_mac { "macosx" } else { "iphonesimulator" }, "debug")?;
    println!("Opening {}", folder.display());
    println!("This project is regenerated from uxide.toml: keep lasting changes there.");
    output(Command::new("open").arg(folder.join("App.xcodeproj"))).map(|_| ())
}
