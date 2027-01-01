//! Finding the app and reading `uxide.toml`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Once, OnceLock};

use serde::Deserialize;

use crate::privacy::Privacy;
use crate::util::{mirror, output, remove_folder};

/// `uxide.toml`: what the app is called and how it is packaged.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub app: App,
    /// The font files that ship with the app.
    #[serde(default, rename = "font")]
    pub fonts: Vec<Font>,
    #[serde(default)]
    pub splash: Splash,
    #[serde(default)]
    pub ios: Ios,
    #[serde(default)]
    pub android: Android,
    #[serde(default)]
    pub web: Web,
    #[serde(default)]
    pub gtk: Gtk,
    #[serde(default)]
    pub mac: Mac,
    #[serde(default)]
    pub windows: Windows,
    /// Where the app gets patches from, and who may make them.
    pub patchable: Option<Patchable>,
    #[serde(default)]
    pub run: Run,
    /// What `app_value!` gives the app: texts, numbers and `true`.
    #[serde(default)]
    pub values: toml::Table,
    /// What is different in another build of the app: `[variant.staging]`.
    #[serde(default, rename = "variant")]
    pub variants: BTreeMap<String, toml::Table>,
}

/// The sections that a variant can change; everything else in it is a key of
/// `[app]`.
const SECTIONS: [&str; 12] =
    ["app", "font", "splash", "ios", "android", "web", "gtk", "mac", "windows", "patchable", "run", "values"];

/// The variant given with `--variant`, or in the environment.
pub static VARIANT: OnceLock<String> = OnceLock::new();

/// `[patchable]` in `uxide.toml`, see `patch.rs`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Patchable {
    /// The address of the folder with the files of `uxide patch`.
    pub url: String,
    /// The public keys: the daily one and the spare one.
    pub keys: Vec<String>,
}

/// For `uxide run` only; nothing of it is in the app that ships.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Run {
    /// What `uxide::env` returns.
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    /// The server that starts with the app, see `server.rs`.
    pub server: Option<crate::server::Wanted>,
}

/// The values given with `--env`; they win over those in `uxide.toml`.
pub static ENV: OnceLock<BTreeMap<String, String>> = OnceLock::new();

/// The port of the inspector, which an Android device needs a way to.
pub static INSPECT: OnceLock<u16> = OnceLock::new();

/// One font file: `[[font]]` in `uxide.toml`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Font {
    /// The family's name as the font file itself states it; the name to
    /// give to `Theme::font`.
    pub family: String,
    /// The file's weight: 400 regular, 500 medium, 600 semibold, 700 bold.
    #[serde(default = "default_weight")]
    pub weight: u32,
    /// A `.ttf` or `.otf` file, relative to `uxide.toml`.
    pub file: PathBuf,
}

fn default_weight() -> u32 {
    400
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Ios,
    Android,
    Web,
    Gtk,
    Windows,
    Mac,
}

impl Platform {
    pub fn name(self) -> &'static str {
        match self {
            Platform::Ios => "ios",
            Platform::Android => "android",
            Platform::Web => "web",
            Platform::Gtk => "gtk",
            Platform::Windows => "windows",
            Platform::Mac => "mac",
        }
    }
}

/// An app names the others itself: they want their tools on the computer, and more of a layout for a
/// window than a small screen.
fn all_platforms() -> Vec<Platform> {
    vec![Platform::Ios, Platform::Android, Platform::Web]
}

/// `[gtk]` in `uxide.toml`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(dead_code, reason = "the sizes are checked here, and `#[uxide::main]` reads them")]
pub struct Gtk {
    /// The processors that `uxide build gtk` builds for; that of the computer without it.
    pub architectures: Option<Vec<crate::gtk::Processor>>,
    /// Where the app stands in the menu, such as `Office`; see the list of freedesktop.org.
    #[serde(default = "default_categories")]
    pub categories: Vec<String>,
    /// One line about the app, for shops.
    pub summary: Option<String>,
    /// More about it.
    pub description: Option<String>,
    /// The license of the app, such as `MIT` or `LicenseRef-proprietary`.
    pub license: Option<String>,
    pub developer: Option<String>,
    pub homepage: Option<String>,
    /// The version of GNOME's runtime for the Flatpak.
    pub gnome: Option<String>,
    /// What the Flatpak may do besides, such as `--filesystem=xdg-music:ro`.
    #[serde(default)]
    pub flatpak_permissions: Vec<String>,
    /// How large the window is at the first start, in points.
    #[serde(default = "default_width")]
    pub width: u32,
    #[serde(default = "default_height")]
    pub height: u32,
    /// How small people can make the window, in points.
    #[serde(default = "default_min_width")]
    pub min_width: u32,
    #[serde(default = "default_min_height")]
    pub min_height: u32,
}

impl Default for Gtk {
    fn default() -> Self {
        toml::from_str("").expect("every key has a default")
    }
}

/// `[mac]` in `uxide.toml`. What an app for the Mac shares with the one for the iPhone, such as its
/// Swift packages and the texts for permissions, stands under `[ios]`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mac {
    /// The bundle id, if it is not the one for the iPhone.
    pub id: Option<String>,
    /// Where the App Store and the Finder sort the app in, such as `public.app-category.productivity`.
    pub category: Option<String>,
    /// `Info.plist` entries beside those of `[ios.info]`, or in their place.
    #[serde(default)]
    pub info: BTreeMap<String, toml::Value>,
    /// What the app may use of the system, beside what Uxide sets.
    #[serde(default)]
    pub entitlements: BTreeMap<String, toml::Value>,
    /// How large the window is at the first start, in points.
    #[serde(default = "default_width")]
    pub width: u32,
    #[serde(default = "default_height")]
    pub height: u32,
    /// How small people can make the window, in points.
    #[serde(default = "default_min_width")]
    pub min_width: u32,
    #[serde(default = "default_min_height")]
    pub min_height: u32,
}

impl Default for Mac {
    fn default() -> Self {
        toml::from_str("").expect("every key has a default")
    }
}

/// `[windows]` in `uxide.toml`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(dead_code, reason = "the sizes are checked here, and `#[uxide::main]` reads them")]
pub struct Windows {
    /// Who makes the app, for the details that Windows shows of the program.
    pub developer: Option<String>,
    /// How large the window is at the first start, in points.
    #[serde(default = "default_width")]
    pub width: u32,
    #[serde(default = "default_height")]
    pub height: u32,
    /// How small people can make the window, in points.
    #[serde(default = "default_min_width")]
    pub min_width: u32,
    #[serde(default = "default_min_height")]
    pub min_height: u32,
}

impl Default for Windows {
    fn default() -> Self {
        toml::from_str("").expect("every key has a default")
    }
}

fn default_width() -> u32 {
    1000
}

fn default_height() -> u32 {
    720
}

fn default_min_width() -> u32 {
    360
}

fn default_min_height() -> u32 {
    300
}

fn default_categories() -> Vec<String> {
    vec!["Utility".to_string()]
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct App {
    /// The name shown under the icon and in the title bar.
    pub name: String,
    /// The app's unique id, like `com.example.notes`.
    pub id: String,
    #[serde(default = "default_version")]
    pub version: String,
    /// A number that grows with every upload to a store.
    #[serde(default = "default_build")]
    pub build: u32,
    /// One square image; every icon size is made from it.
    pub icon: Option<PathBuf>,
    /// The platforms the app is for; all of them by default.
    #[serde(default = "all_platforms")]
    pub platforms: Vec<Platform>,
    /// The app's own link scheme: `notes` for `notes://...`.
    pub scheme: Option<String>,
    /// Domains whose links open in the app instead of the browser.
    #[serde(default)]
    pub domains: Vec<String>,
    /// The languages the app has texts in, such as `pl`, the usual one first.
    #[serde(default)]
    pub languages: Vec<String>,
    /// A folder whose files ship with the app, for `uxide::asset`.
    pub assets: Option<PathBuf>,
    /// How a phone may be held.
    #[serde(default)]
    pub orientation: Orientation,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Orientation {
    #[default]
    Any,
    Portrait,
    Landscape,
}

/// `[splash]` in `uxide.toml`: what is seen until the first screen is there.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Splash {
    /// The app's icon without one.
    pub image: Option<PathBuf>,
    pub dark_image: Option<PathBuf>,
    /// Colors like `#1a73e8`.
    pub background: Option<String>,
    pub dark_background: Option<String>,
    /// The longer side of the picture, in points.
    pub size: u32,
}

impl Default for Splash {
    fn default() -> Self {
        Splash { image: None, dark_image: None, background: None, dark_background: None, size: 128 }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ios {
    /// The bundle id, if it is not `app.id`: for an app that is in the store.
    pub id: Option<String>,
    #[serde(default = "default_ios_target")]
    pub deployment_target: String,
    /// The Apple developer team id, needed to run on a device or to ship.
    pub team: Option<String>,
    /// What the app is made for; the App Store wants pictures of each.
    #[serde(default = "all_devices")]
    pub devices: Vec<Device>,
    /// Extra `Info.plist` entries, such as permission texts. A table named like a language has
    /// the texts in it.
    #[serde(default)]
    pub info: BTreeMap<String, toml::Value>,
    /// Extra Xcode build settings.
    #[serde(default)]
    pub build_settings: BTreeMap<String, String>,
    /// What the app may use of the system, such as Apple Pay; Apple checks it.
    #[serde(default)]
    pub entitlements: BTreeMap<String, toml::Value>,
    /// Frameworks of the system to link, like `CallKit`.
    #[serde(default)]
    pub frameworks: Vec<String>,
    /// What Apple wants to know about the app.
    #[serde(default)]
    pub privacy: Privacy,
    /// Swift packages.
    #[serde(default, rename = "package")]
    pub packages: Vec<SwiftPackage>,
    /// Compiled frameworks that are in the project.
    #[serde(default, rename = "xcframework")]
    pub xcframeworks: Vec<Xcframework>,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Device {
    Iphone,
    Ipad,
}

fn all_devices() -> Vec<Device> {
    vec![Device::Iphone, Device::Ipad]
}

/// What Uxide finds the app by, and what its own Swift is written for.
const OWN_BUILD_SETTINGS: [&str; 5] =
    ["PRODUCT_NAME", "PRODUCT_MODULE_NAME", "EXECUTABLE_NAME", "INFOPLIST_FILE", "SWIFT_VERSION"];

/// Whether an entry of `[ios.info]` is a table with texts in a language, such as `pl` or
/// `pt-BR`. Nothing in an `Info.plist` has such a name.
fn is_language(key: &str, value: &toml::Value) -> bool {
    let first = key.split('-').next().unwrap_or_default();
    value.is_table() && matches!(first.len(), 2 | 3) && first.chars().all(|c| c.is_ascii_lowercase())
}

/// A Swift package: `[[ios.package]]` in `uxide.toml`. It has a `url` with one
/// of the four ways to choose a version, or a `path`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SwiftPackage {
    pub url: Option<String>,
    /// A package on this computer, relative to the file that names it.
    pub path: Option<PathBuf>,
    /// This version, or a later one that is compatible.
    pub version: Option<String>,
    /// Exactly this version.
    pub exact: Option<String>,
    pub branch: Option<String>,
    pub revision: Option<String>,
    /// The libraries of it that the app uses.
    pub products: Vec<String>,
}

/// A compiled framework: `[[ios.xcframework]]` in `uxide.toml`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Xcframework {
    /// Relative to the file that names it.
    pub path: PathBuf,
    /// Whether it goes into the app; not for a static one, which becomes a part
    /// of the app itself.
    #[serde(default = "yes")]
    pub embed: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Android {
    /// The application id, if it is not `app.id`: for an app that is in the store.
    pub id: Option<String>,
    #[serde(default = "default_min_sdk")]
    pub min_sdk: u32,
    /// Permissions for the manifest, like `android.permission.CAMERA`.
    #[serde(default)]
    pub permissions: Vec<String>,
    /// Extra Gradle dependencies, like `androidx.camera:camera-core:1.4.0`.
    #[serde(default)]
    pub dependencies: Vec<String>,
    /// Whether the app may use the network.
    #[serde(default = "yes")]
    pub internet: bool,
    /// Extra XML for `<application>` in the manifest.
    #[serde(default)]
    pub manifest: String,
    /// The key that signs a release.
    pub signing: Option<Signing>,
    /// Signs a release with the key for debug builds, to try it: `--test-key`.
    #[serde(skip)]
    pub test_key: bool,
    /// The `google-services.json` of a Firebase project, for messages of a server.
    pub google_services: Option<PathBuf>,
}

/// `[android.signing]` in `uxide.toml`. The passwords stay out of the file.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Signing {
    /// The file with the key, relative to `uxide.toml`.
    pub keystore: PathBuf,
    /// The name of the key in it.
    pub alias: String,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Web {
    /// The page title; the app's name by default.
    pub title: Option<String>,
    /// The browser's toolbar color.
    pub theme_color: Option<String>,
    /// The page's language code.
    pub lang: Option<String>,
    /// The folder the site is served from; `/` by default.
    pub base: Option<String>,
    /// The widest the app gets, in pixels; it is centered in a wider window.
    pub max_width: Option<u32>,
    /// Extra HTML for `<head>`, such as analytics or meta tags.
    pub head: Option<String>,
    /// A file with HTML to show while the app loads, instead of `[splash]`.
    pub splash: Option<PathBuf>,
    /// The public key of the server that sends messages (VAPID), in base64url.
    pub push_key: Option<String>,
}

fn default_version() -> String {
    "1.0.0".to_string()
}

fn default_build() -> u32 {
    1
}

fn default_ios_target() -> String {
    "18.0".to_string()
}

fn default_min_sdk() -> u32 {
    26
}

impl Default for Ios {
    fn default() -> Self {
        Ios {
            id: None,
            deployment_target: default_ios_target(),
            team: None,
            devices: all_devices(),
            info: BTreeMap::new(),
            build_settings: BTreeMap::new(),
            entitlements: BTreeMap::new(),
            frameworks: Vec::new(),
            privacy: Privacy::default(),
            packages: Vec::new(),
            xcframeworks: Vec::new(),
        }
    }
}

impl Default for Android {
    fn default() -> Self {
        Android {
            id: None,
            min_sdk: default_min_sdk(),
            permissions: Vec::new(),
            dependencies: Vec::new(),
            internet: true,
            manifest: String::new(),
            signing: None,
            test_key: false,
            google_services: None,
        }
    }
}

/// What a package with native modules asks for, in its Cargo.toml under
/// `[package.metadata.uxide]`.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct ModuleNeeds {
    /// Permissions for the Android manifest.
    #[serde(default)]
    pub android_permissions: Vec<String>,
    /// Gradle dependencies.
    #[serde(default)]
    pub android_dependencies: Vec<String>,
    /// `Info.plist` entries; the app's own win.
    #[serde(default)]
    pub ios_info: BTreeMap<String, toml::Value>,
    #[serde(default)]
    pub ios_entitlements: BTreeMap<String, toml::Value>,
    #[serde(default)]
    pub ios_frameworks: Vec<String>,
    #[serde(default)]
    pub ios_privacy: Privacy,
    #[serde(default, rename = "ios-package")]
    pub ios_packages: Vec<SwiftPackage>,
    #[serde(default, rename = "ios-xcframework")]
    pub ios_xcframeworks: Vec<Xcframework>,
}

/// A package the app depends on that brings native code, in the folders
/// `ios`, `android` and `web` next to its Cargo.toml.
pub struct ModulePackage {
    pub name: String,
    pub dir: PathBuf,
}

/// An app: its folder, its configuration and its place in the Cargo workspace.
pub struct Project {
    /// The folder with `uxide.toml` and the app's `Cargo.toml`.
    pub dir: PathBuf,
    pub config: Config,
    /// The Cargo package name.
    pub package: String,
    /// The library's name as files use it (`my_app`).
    pub lib: String,
    pub target_dir: PathBuf,
    pub workspace_root: PathBuf,
    /// Dependencies with native code of their own.
    pub modules: Vec<ModulePackage>,
    /// Whether some of its components are in packages, which a patch can replace.
    pub is_patchable: bool,
    /// The variant that is built, if it is not the usual app.
    pub variant: Option<String>,
    /// Whether the app is built with its tests, for `uxide test`.
    pub is_test: bool,
    /// Whether the Xcode project is the one for the Mac; see [`Project::for_mac`].
    pub is_mac: bool,
}

impl Project {
    /// Finds the app from the current folder: here, above, or the one app in
    /// the workspace.
    pub fn find() -> Result<Project, String> {
        let metadata = output(Command::new("cargo").args(["metadata", "--format-version", "1", "--no-deps"])).map_err(
            |error| format!("this is not inside a Cargo project ({error}). Create an app with `uxide new <name>`."),
        )?;
        let metadata: serde_json::Value =
            serde_json::from_str(&metadata).map_err(|error| format!("could not read `cargo metadata`: {error}"))?;
        let text = |value: &serde_json::Value| value.as_str().unwrap_or_default().to_string();

        // Every workspace package that has a uxide.toml next to its Cargo.toml.
        let mut apps = Vec::new();
        for package in metadata["packages"].as_array().into_iter().flatten() {
            let manifest = PathBuf::from(text(&package["manifest_path"]));
            let Some(dir) = manifest.parent() else { continue };
            if !dir.join("uxide.toml").is_file() {
                continue;
            }
            let lib = package["targets"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|target| {
                    target["kind"].as_array().is_some_and(|kinds| {
                        kinds.iter().any(|kind| {
                            matches!(kind.as_str(), Some("lib" | "rlib" | "staticlib" | "cdylib" | "dylib"))
                        })
                    })
                })
                .map(|target| text(&target["name"]).replace('-', "_"));
            apps.push((dir.to_path_buf(), text(&package["name"]), lib));
        }

        let here = std::env::current_dir().map_err(|error| error.to_string())?;
        let chosen = match apps
            .iter()
            .filter(|(dir, _, _)| here.starts_with(dir))
            .max_by_key(|(dir, _, _)| dir.as_os_str().len())
        {
            Some(app) => app,
            None => match apps.as_slice() {
                [only] => only,
                [] => {
                    return Err(
                        "no `uxide.toml` found next to a Cargo.toml here. Create an app with `uxide new <name>`."
                            .to_string(),
                    );
                }
                many => {
                    let names: Vec<_> = many.iter().map(|(_, name, _)| name.as_str()).collect();
                    return Err(format!(
                        "several apps in this workspace ({}); run the command inside one of them",
                        names.join(", ")
                    ));
                }
            },
        };
        let (dir, package, lib) = chosen.clone();
        let lib =
            lib.ok_or_else(|| format!("the package `{package}` has no library: its code must be in `src/lib.rs`"))?;

        let config_path = dir.join("uxide.toml");
        let source = std::fs::read_to_string(&config_path)
            .map_err(|error| format!("could not read {}: {error}", config_path.display()))?;
        let variant = VARIANT.get().cloned();
        let local = std::fs::read_to_string(dir.join(LOCAL)).ok();
        let mut config = Config::read_with(&source, local.as_deref(), variant.as_deref())
            .map_err(|error| format!("{}:\n{error}", config_path.display()))?;
        if let Some(team) = std::env::var("UXIDE_TEAM").ok().filter(|team| !team.is_empty()) {
            config.ios.team = Some(team);
        }
        for package in &mut config.ios.packages {
            package.path = package.path.as_ref().map(|path| dir.join(path));
        }
        for framework in &mut config.ios.xcframeworks {
            framework.path = dir.join(&framework.path);
        }
        let (modules, is_patchable) = module_packages(&dir, &package, &mut config)?;

        let project = Project {
            dir,
            config,
            package,
            lib,
            target_dir: PathBuf::from(text(&metadata["target_directory"])),
            workspace_root: PathBuf::from(text(&metadata["workspace_root"])),
            modules,
            is_patchable,
            variant,
            is_test: false,
            is_mac: false,
        };
        // Said once, also when `--watch` reads everything again.
        static SAID_LOCAL: Once = Once::new();
        if let Some(local) = &local {
            SAID_LOCAL.call_once(|| about_local(&project.dir, local));
        }
        static SAID: Once = Once::new();
        if let Err(warning) = crate::doctor::versions(&project) {
            SAID.call_once(|| eprintln!("warning: {warning}"));
        }
        Ok(project)
    }

    /// The values that `uxide::env` returns in the running app.
    pub fn env(&self) -> BTreeMap<String, String> {
        let mut values = self.config.run.env.clone();
        values.extend(ENV.get().cloned().unwrap_or_default());
        values.values_mut().for_each(crate::server::follow);
        values
    }

    /// The same app with its tests in it. It has an id of its own, so that it does
    /// not touch the app that may be on the device already.
    pub fn with_tests(mut self) -> Project {
        self.is_test = true;
        let Config { app, ios, android, mac, .. } = &mut self.config;
        let ids = [Some(&mut app.id), ios.id.as_mut(), android.id.as_mut(), mac.id.as_mut()];
        ids.into_iter().flatten().for_each(|id| id.push_str(".uxidetest"));
        self.config.app.name.push_str(" (test)");
        self
    }

    /// The same app for the Mac. Its Xcode project is made like the one for the iPhone, so what
    /// `[mac]` says takes the place of what `[ios]` does.
    pub fn for_mac(mut self) -> Project {
        self.is_mac = true;
        // A patch is made for the phones.
        self.is_patchable = false;
        let Config { ios, mac, .. } = &mut self.config;
        if mac.id.is_some() {
            ios.id = mac.id.clone();
        }
        // Texts and settings that mean something else on a phone can be said again.
        for (key, value) in std::mem::take(&mut mac.info) {
            match (ios.info.get_mut(&key), value) {
                // One text in another language, and not all of them.
                (Some(toml::Value::Table(texts)), toml::Value::Table(own))
                    if is_language(&key, &own.clone().into()) =>
                {
                    texts.extend(own);
                }
                (_, value) => {
                    ios.info.insert(key, value);
                }
            }
        }
        // A Mac is another device than those of `devices`.
        ios.build_settings.remove("TARGETED_DEVICE_FAMILY");
        // Those of the iPhone are other rights, which Apple gives out one by one.
        ios.entitlements = std::mem::take(&mut mac.entitlements);
        self
    }

    /// For hot reload, which changes the compiled code: a package would hide that.
    pub fn without_packages(mut self) -> Project {
        self.is_patchable = false;
        self
    }

    /// What the compiler is told about this kind of build.
    pub fn build_env(&self) -> Vec<(&'static str, String)> {
        // Always there: the one of the shell must not decide it by itself.
        let variant = ("UXIDE_VARIANT", self.variant.clone().unwrap_or_default());
        let packages = self.packages().map(|file| file.display().to_string()).unwrap_or_default();
        let packages = ("UXIDE_PACKAGES", packages);
        // Cargo sees when that file changes, but not that there is one now.
        let local = ("UXIDE_LOCAL", if self.dir.join(LOCAL).is_file() { "1" } else { "" }.to_string());
        self.is_test.then(|| ("UXIDE_TESTS", "1".to_string())).into_iter().chain([variant, packages, local]).collect()
    }

    /// The file about the packages that the app carries, if it has any.
    pub fn packages(&self) -> Option<PathBuf> {
        self.is_patchable.then(|| self.generated("packages").join("carried.rs"))
    }

    /// Where the names and lines of a release are kept, for `uxide symbolicate`.
    pub fn symbols(&self, version: &str, build: u64) -> PathBuf {
        self.generated("symbols").join(format!("{version}-{build}"))
    }

    /// Stops a command for a platform the app is not for.
    pub fn require(&self, platform: Platform) -> Result<(), String> {
        if self.config.app.platforms.contains(&platform) {
            return Ok(());
        }
        let name = platform.name();
        Err(format!("this app is not for {name}: add \"{name}\" to `app.platforms` in uxide.toml"))
    }

    /// Copies the native sources for a platform: the app's own, and those of
    /// the packages it depends on. Returns the paths they got inside `to`.
    pub fn copy_native(&self, platform: Platform, to: &Path, extensions: &[&str]) -> Result<Vec<String>, String> {
        let mut copied = Vec::new();
        for module in &self.modules {
            // Kotlin finds files by their package's folders, the others may clash.
            let folder = if platform == Platform::Android { PathBuf::new() } else { PathBuf::from(&module.name) };
            let files = crate::util::copy_native(&module.dir, platform, &to.join(&folder), extensions)?;
            copied.extend(files.into_iter().map(|file| folder.join(file).display().to_string()));
        }
        copied.extend(crate::util::copy_native(&self.dir, platform, to, extensions)?);
        // The folder can have files of Uxide too, so only a list knows which ones have gone.
        forget_gone(to, &self.generated(platform.name()).join("native-files.txt"), &copied)?;
        Ok(copied)
    }

    /// Where the generated project for a platform lives. It is rebuilt from
    /// `uxide.toml` whenever needed, so nothing in it is edited by hand.
    pub fn generated(&self, platform: &str) -> PathBuf {
        let mut package = self.package.clone();
        for part in self.variant.as_deref().into_iter().chain(self.is_test.then_some("test")) {
            package.push_str(&format!("-{part}"));
        }
        self.target_dir.join("uxide").join(package).join(platform)
    }

    /// Says so when another `uxide` has written the project for this platform last. Two of them on one computer
    /// take turns with their templates, and what goes wrong then looks like a mistake of Xcode or Gradle.
    pub fn sign(&self, platform: &str) -> Result<(), String> {
        let file = self.generated(platform).join("written-by.txt");
        let before = std::fs::read_to_string(&file).unwrap_or_default();
        if let Some(note) = other_writer(before.trim(), VERSION) {
            println!("{note}");
        }
        crate::util::write_if_changed(&file, VERSION.as_bytes())
    }

    /// Tools Uxide installs for itself: shared by every project, so a new
    /// project does not install them again.
    pub fn tools(&self) -> PathBuf {
        match std::env::var_os("HOME") {
            Some(home) => PathBuf::from(home).join(".uxide").join("tools"),
            None => self.target_dir.join("uxide").join("tools"),
        }
    }

    /// Whether `path` is the app's own code, as opposed to the framework or
    /// the configuration.
    pub fn is_app_code(&self, path: &Path) -> bool {
        path.starts_with(self.dir.join("src"))
    }
}

/// What one person or one computer says about the app, beside `uxide.toml` and not in the repository.
pub const LOCAL: &str = "uxide.local.toml";

/// This command, with the commit if it was not built from what crates.io has: see `build.rs`.
pub const VERSION: &str = env!("UXIDE_VERSION");

fn other_writer(before: &str, now: &str) -> Option<String> {
    (!before.is_empty() && before != now).then(|| {
        format!(
            "uxide {before} wrote this project last, and uxide {now} writes it anew. If you have not changed the \
             version yourself, there are two on this computer: `which -a uxide`."
        )
    })
}

/// What is good to know about `uxide.local.toml`.
fn about_local(dir: &Path, local: &str) {
    // 1 is "no", and anything else that there is no repository.
    let asked = Command::new("git").current_dir(dir).args(["check-ignore", "-q", LOCAL]).output();
    if asked.is_ok_and(|answer| answer.status.code() == Some(1)) {
        eprintln!("warning: {LOCAL} is for this computer alone: add it to .gitignore");
    }
    // A release with the server of this computer would be found out late.
    if std::env::args().nth(1).is_some_and(|command| command == "build" || command == "submit") {
        let table: toml::Table = local.parse().unwrap_or_default();
        println!("{LOCAL} changes {}", names(&table, "").join(", "));
    }
}

/// The whole names of all values, such as `ios.team`.
fn names(table: &toml::Table, before: &str) -> Vec<String> {
    let of = |(key, value): (&String, &toml::Value)| match value {
        toml::Value::Table(table) => names(table, &format!("{before}{key}.")),
        _ => vec![format!("{before}{key}")],
    };
    table.iter().flat_map(of).collect()
}

/// A command that is older than the app's `uxide` does not know everything that is
/// in it. What it says then is about the difference and not about a mistake.
fn with_versions(error: String, of_app: &str) -> String {
    let own = env!("CARGO_PKG_VERSION");
    if of_app == own {
        return error;
    }
    format!(
        "{error}\n\nThe app has `uxide` {of_app}, but this command is {own}. Install the same version: `cargo install \
         uxide-cli --version {of_app}`, or let `uxide upgrade` raise both."
    )
}

/// Finds the packages with native modules among the app's dependencies, and
/// adds what they need to the app's configuration.
fn module_packages(dir: &Path, app: &str, config: &mut Config) -> Result<(Vec<ModulePackage>, bool), String> {
    let metadata = output(Command::new("cargo").current_dir(dir).args(["metadata", "--format-version", "1"]))?;
    let metadata: serde_json::Value =
        serde_json::from_str(&metadata).map_err(|error| format!("could not read `cargo metadata`: {error}"))?;
    let list = |value: &serde_json::Value| value.as_array().cloned().unwrap_or_default();
    let packages = list(&metadata["packages"]);
    let nodes = list(&metadata["resolve"]["nodes"]);

    // Everything the app depends on, directly or not.
    let mut waiting: Vec<serde_json::Value> =
        packages.iter().filter(|package| package["name"] == app).map(|package| package["id"].clone()).collect();
    let mut used = Vec::new();
    while let Some(id) = waiting.pop() {
        if used.contains(&id) {
            continue;
        }
        if let Some(node) = nodes.iter().find(|node| node["id"] == id) {
            waiting.extend(list(&node["dependencies"]));
        }
        used.push(id);
    }

    let mut modules = Vec::new();
    let mut is_patchable = false;
    for package in packages.iter().filter(|package| used.contains(&package["id"]) && package["name"] != app) {
        let manifest = PathBuf::from(package["manifest_path"].as_str().unwrap_or_default());
        let own = manifest.parent().map(Path::to_path_buf).unwrap_or_default();
        if package["name"] == "uxide" {
            let version = package["version"].as_str().unwrap_or_default();
            crate::template::modules::load(&own).map_err(|error| with_versions(error, version))?;
            let features = nodes.iter().find(|node| node["id"] == package["id"]).map(|node| list(&node["features"]));
            let has = |wanted: &str| features.as_ref().is_some_and(|all| all.iter().any(|feature| feature == wanted));
            // The app that shows others has no component of its own that a patch replaces.
            is_patchable = has("patchable") && !has("preview");
        }
        let needs = &package["metadata"]["uxide"];
        if needs.is_null() {
            continue;
        }
        let name = package["name"].as_str().unwrap_or_default().to_string();
        let needs: ModuleNeeds = serde_json::from_value(needs.clone())
            .map_err(|error| format!("the package `{name}` has a wrong [package.metadata.uxide]: {error}"))?;
        for permission in needs.android_permissions {
            if !config.android.permissions.contains(&permission) {
                config.android.permissions.push(permission);
            }
        }
        for dependency in needs.android_dependencies {
            if !config.android.dependencies.contains(&dependency) {
                config.android.dependencies.push(dependency);
            }
        }
        for (key, value) in needs.ios_info {
            config.ios.info.entry(key).or_insert(value);
        }
        for (key, value) in needs.ios_entitlements {
            config.ios.entitlements.entry(key).or_insert(value);
        }
        config.ios.frameworks.extend(needs.ios_frameworks);
        config.ios.privacy.add(needs.ios_privacy);
        for mut wanted in needs.ios_packages {
            wanted.path = wanted.path.map(|path| own.join(path));
            add_package(&mut config.ios.packages, wanted, &name)?;
        }
        for mut wanted in needs.ios_xcframeworks {
            wanted.path = own.join(wanted.path);
            config.ios.xcframeworks.push(wanted);
        }
        modules.push(ModulePackage { name, dir: own });
    }
    Ok((modules, is_patchable))
}

impl SwiftPackage {
    fn is_same(&self, other: &SwiftPackage) -> bool {
        let name = |url: &str| url.trim_end_matches('/').trim_end_matches(".git").to_lowercase();
        match (&self.url, &other.url) {
            (Some(own), Some(other)) => name(own) == name(other),
            _ => self.path.is_some() && self.path == other.path,
        }
    }
}

/// The Swift packages of the app with those that modules of Uxide are written for.
/// The app may have one of them already: then its version is taken.
pub fn with_packages<'a>(
    own: &[SwiftPackage],
    wanted: impl IntoIterator<Item = &'a SwiftPackage>,
) -> Vec<SwiftPackage> {
    let mut packages = own.to_vec();
    for wanted in wanted {
        match packages.iter_mut().find(|own| own.is_same(wanted)) {
            Some(own) => {
                let missing = wanted.products.iter().filter(|product| !own.products.contains(product));
                let missing: Vec<_> = missing.cloned().collect();
                own.products.extend(missing);
            }
            None => packages.push(wanted.clone()),
        }
    }
    packages
}

/// The same for Gradle dependencies, like `com.squareup.okio:okio:1.17.6`.
pub fn with_dependencies<'a>(own: &[String], wanted: impl IntoIterator<Item = &'a String>) -> Vec<String> {
    let library = |name: &str| name.split(':').take(2).map(str::to_string).collect::<Vec<_>>();
    let mut dependencies = own.to_vec();
    for wanted in wanted {
        if !dependencies.iter().any(|own| library(own) == library(wanted)) {
            dependencies.push(wanted.clone());
        }
    }
    dependencies
}

/// Adds a Swift package that a module needs. Two of them may use the same one,
/// but in one version.
fn add_package(packages: &mut Vec<SwiftPackage>, wanted: SwiftPackage, module: &str) -> Result<(), String> {
    let Some(own) = packages.iter_mut().find(|own| own.is_same(&wanted)) else {
        packages.push(wanted);
        return Ok(());
    };
    let version = |package: &SwiftPackage| {
        let SwiftPackage { version, exact, branch, revision, .. } = package.clone();
        (version, exact, branch, revision)
    };
    if version(own) != version(&wanted) {
        return Err(format!(
            "the module `{module}` wants the Swift package {} in another version than uxide.toml or another module: \
             {:?} and {:?}",
            wanted.url.clone().unwrap_or_default(),
            version(&wanted),
            version(own),
        ));
    }
    for product in wanted.products {
        if !own.products.contains(&product) {
            own.products.push(product);
        }
    }
    Ok(())
}

/// Puts the values of one table over those of another.
fn cover(base: &mut toml::Table, changes: &toml::Table) {
    for (key, change) in changes {
        match (base.get_mut(key), change) {
            (Some(toml::Value::Table(base)), toml::Value::Table(change)) => cover(base, change),
            _ => {
                base.insert(key.clone(), change.clone());
            }
        }
    }
}

/// Says where the keys of a section went that older versions had.
fn with_new_names(error: String) -> String {
    if !error.contains("unknown field `desktop`") {
        return error;
    }
    format!(
        "{error}\nThere is no [desktop] any more: its keys, such as `width` and `min_width`, stand under each target that \
         has a window: [gtk], [mac] and [windows]."
    )
}

impl Config {
    #[cfg(test)]
    fn read(source: &str, wanted: Option<&str>) -> Result<Config, String> {
        Self::read_with(source, None, wanted)
    }

    /// Reads `uxide.toml`, as it is for a variant if one is wanted. All of them
    /// are looked at, so that a mistake does not wait for the day of a release. What stands in the local file counts
    /// as if it stood in this one.
    fn read_with(source: &str, local: Option<&str>, wanted: Option<&str>) -> Result<Config, String> {
        // By itself too: somebody else has no local one.
        let mut base: Config = toml::from_str(source).map_err(|error| with_new_names(error.to_string()))?;
        base.check()?;
        let mut whole: toml::Table = source.parse().map_err(|error: toml::de::Error| error.to_string())?;
        if let Some(local) = local {
            let in_local = |error: String| format!("with {LOCAL}: {}", error.trim_start_matches("uxide.toml: "));
            let changes: toml::Table = local.parse().map_err(|error: toml::de::Error| in_local(error.to_string()))?;
            cover(&mut whole, &changes);
            base = Config::deserialize(whole.clone()).map_err(|error| in_local(error.to_string()))?;
            base.check().map_err(in_local)?;
        }
        let mut chosen = None;
        for (name, changes) in &base.variants {
            if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
                return Err(format!("the variant `{name}` needs a name of letters, digits, `-` and `_`"));
            }
            let mut table = whole.clone();
            table.remove("variant");
            if changes.contains_key("id") {
                // It is for every platform, unless the variant has others too.
                for platform in ["ios", "android", "mac"] {
                    if let Some(toml::Value::Table(own)) = table.get_mut(platform) {
                        own.remove("id");
                    }
                }
            }
            let mut sections = toml::Table::new();
            let mut app = toml::Table::new();
            for (key, change) in changes {
                let target = if SECTIONS.contains(&key.as_str()) { &mut sections } else { &mut app };
                target.insert(key.clone(), change.clone());
            }
            cover(&mut table, &toml::Table::from_iter([("app".to_string(), app.into())]));
            cover(&mut table, &sections);
            let config = Config::deserialize(table)
                .map_err(|error| error.to_string())
                .and_then(|config| config.check().map(|()| config))
                .map_err(|error| format!("in [variant.{name}]: {}", error.trim_start_matches("uxide.toml: ")))?;
            if Some(name.as_str()) == wanted {
                chosen = Some(config);
            }
        }
        match wanted {
            None => Ok(base),
            Some(wanted) => chosen.ok_or_else(|| {
                let names: Vec<_> = base.variants.keys().map(String::as_str).collect();
                let known = if names.is_empty() { "has none".to_string() } else { format!("has {}", names.join(", ")) };
                format!("there is no variant `{wanted}`: uxide.toml {known}. Add it as [variant.{wanted}].")
            }),
        }
    }

    /// What the App Store knows the app by.
    pub fn ios_id(&self) -> &str {
        self.ios.id.as_deref().unwrap_or(&self.app.id)
    }

    /// What Google Play knows the app by.
    pub fn android_id(&self) -> &str {
        self.android.id.as_deref().unwrap_or(&self.app.id)
    }

    /// The entries for `Info.plist`, and the texts of `[ios.info.pl]` by their languages.
    pub fn ios_info(&self) -> (BTreeMap<String, toml::Value>, BTreeMap<String, toml::Table>) {
        let (mut entries, mut languages) = (BTreeMap::new(), BTreeMap::new());
        for (key, value) in self.ios.info.clone() {
            match value {
                toml::Value::Table(texts) if is_language(&key, &texts.clone().into()) => {
                    languages.insert(key, texts);
                }
                value => {
                    entries.insert(key, value);
                }
            }
        }
        (entries, languages)
    }

    /// A text that lacks a translation would show up in the wrong language, in a question of
    /// the system that nobody of the developers sees again.
    fn check_translations(&self) -> Result<(), String> {
        let (usual, translated) = self.ios_info();
        for (language, texts) in &translated {
            if !self.app.languages.contains(language) {
                return Err(format!(
                    "uxide.toml: [ios.info.{language}] is for a language that `app.languages` does not name"
                ));
            }
            if let Some((key, _)) = texts.iter().find(|(_, text)| !text.is_str()) {
                return Err(format!("uxide.toml: `{key}` under [ios.info.{language}] must be a text"));
            }
        }
        let keys: BTreeSet<&String> = translated.values().flat_map(|texts| texts.keys()).collect();
        for key in keys {
            // Without one of its own the app is called as in `[app]`.
            if !usual.contains_key(key) && key != "CFBundleDisplayName" {
                return Err(format!(
                    "uxide.toml: `{key}` has a translation and no text under [ios.info], which all other languages get"
                ));
            }
            let lacks = |language: &&String| translated.get(*language).is_none_or(|texts| !texts.contains_key(key));
            if let Some(language) = self.app.languages.iter().skip(1).find(lacks) {
                return Err(format!(
                    "uxide.toml: `{key}` has no text in `{language}`: write it under [ios.info.{language}]"
                ));
            }
        }
        Ok(())
    }

    fn check(&self) -> Result<(), String> {
        self.check_translations()?;
        if self.ios.devices.is_empty() {
            return Err("uxide.toml: `ios.devices` is empty; name `iphone`, `ipad` or both".to_string());
        }
        if let Some(name) = OWN_BUILD_SETTINGS.iter().find(|name| self.ios.build_settings.contains_key(**name)) {
            return Err(format!(
                "uxide.toml: `{name}` under [ios.build_settings] belongs to Uxide, which would not work with another value"
            ));
        }
        // Apple allows a `-` too, as in the ids of some older apps.
        if let Some(id) = &self.ios.id
            && !(id.contains('.') && id.chars().all(|c| c.is_ascii_alphanumeric() || ".-".contains(c)))
        {
            return Err(format!("uxide.toml: `ios.id = \"{id}\"` is not a valid id, like `com.example.notes`."));
        }
        let (key, id) = match &self.android.id {
            Some(id) => ("android.id", id),
            None => ("app.id", &self.app.id),
        };
        let valid_part = |part: &str| {
            part.chars().next().is_some_and(|first| first.is_ascii_alphabetic())
                && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        };
        if id.split('.').count() < 2 || !id.split('.').all(valid_part) {
            return Err(format!(
                "uxide.toml: `{key} = \"{id}\"` is not a valid id. Use at least two parts of letters, digits and \
                 underscores, each starting with a letter, like `com.example.notes`."
            ));
        }
        if let Some(scheme) = &self.app.scheme {
            let valid = scheme.starts_with(|c: char| c.is_ascii_lowercase())
                && scheme.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "+.-".contains(c));
            if !valid || matches!(scheme.as_str(), "http" | "https") {
                return Err(format!(
                    "uxide.toml: `app.scheme = \"{scheme}\"` is not a scheme of your own. Use small letters and digits, \
                     like `notes`, for links like `notes://...`."
                ));
            }
        }
        if let Some(domain) =
            self.app.domains.iter().find(|domain| domain.contains(['/', ':']) || !domain.contains('.'))
        {
            return Err(format!("uxide.toml: `{domain}` in `app.domains` is not a plain domain, like `example.com`"));
        }
        if let Some(Patchable { url, keys }) = &self.patchable {
            // Phones load nothing else in a release, but a test on this computer may.
            if !(url.starts_with("https://") || url.starts_with("http://localhost")) {
                return Err(format!(
                    "uxide.toml: `patchable.url = \"{url}\"` is not an address, like `https://example.com/patches`"
                ));
            }
            // The public key on the curve P-256, in the only form that the phones read.
            if keys.is_empty()
                || keys.iter().any(|key| key.len() != 124 || !key.starts_with("MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAE"))
            {
                return Err("uxide.toml: `patchable.keys` has to be a list of the keys that `uxide patch keys` prints"
                    .to_string());
            }
        }
        if let Some(base) = &self.web.base
            && !(base.starts_with('/') && base.ends_with('/'))
        {
            return Err(format!("uxide.toml: `web.base = \"{base}\"` must start and end with `/`, like `/app/`"));
        }
        if let Some(key) = &self.web.push_key {
            // A point on the curve P-256: 65 bytes, of which the first is a 4.
            let is_plain = key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
            if !(is_plain && key.len() == 87 && key.starts_with('B')) {
                return Err("uxide.toml: `web.push_key` is not a public key for Web Push (VAPID). It has 87 letters, \
                            digits, `-` and `_`, and starts with a `B`. The private one belongs only on your server."
                    .to_string());
            }
        }
        for package in &self.ios.packages {
            let name = package.url.as_deref().unwrap_or("a Swift package");
            let versions = [&package.version, &package.exact, &package.branch, &package.revision];
            let chosen = versions.into_iter().flatten().count();
            if package.url.is_some() == package.path.is_some() || package.url.is_some() != (chosen == 1) {
                return Err(format!(
                    "uxide.toml: {name} under [[ios.package]] needs a `url` with one of `version`, `exact`, `branch` or \
                     `revision`, or a `path`"
                ));
            }
        }
        if let Some((name, _)) =
            self.values.iter().find(|(_, value)| value.is_table() || value.is_array() || value.is_datetime())
        {
            return Err(format!("uxide.toml: `{name}` in [values] must be a text, a number, `true` or `false`"));
        }
        let splash = &self.splash;
        let colors = [("splash.background", &splash.background), ("splash.dark_background", &splash.dark_background)];
        for (key, color) in colors {
            if let Some(color) = color.as_ref().filter(|color| !crate::splash::is_color(color)) {
                return Err(format!("uxide.toml: `{key} = \"{color}\"` is not a color like `#1a73e8`"));
            }
        }
        // Android shows a circle of 192 points and nothing around it.
        if !(16..=192).contains(&splash.size) {
            return Err(format!("uxide.toml: `splash.size = {}` must be between 16 and 192", splash.size));
        }
        if self.app.platforms.is_empty() {
            return Err("uxide.toml: `app.platforms` is empty; name at least one of ios, android, web".to_string());
        }
        if self.app.name.trim().is_empty() {
            return Err("uxide.toml: `app.name` is empty".to_string());
        }
        Ok(())
    }
}

/// A font file ready to be copied into a platform project.
pub struct FontFile<'a> {
    pub font: &'a Font,
    /// The file's name, without folders.
    pub name: String,
    pub contents: Vec<u8>,
}

impl Project {
    /// Makes `to` hold the files of `app.assets`, and nothing else. The icon and
    /// the fonts are left out: they ship in a form of their own.
    pub fn copy_assets(&self, to: &Path) -> Result<(), String> {
        let Some(folder) = &self.config.app.assets else {
            return remove_folder(to);
        };
        let from = self.dir.join(folder);
        if !from.is_dir() {
            return Err(format!("uxide.toml: there is no folder {} for `app.assets`", from.display()));
        }
        let mut left_out: Vec<PathBuf> = self.config.fonts.iter().map(|font| self.dir.join(&font.file)).collect();
        left_out.extend(self.config.app.icon.iter().map(|icon| self.dir.join(icon)));
        mirror(&from, to, &left_out)
    }

    /// Reads the font files that `uxide.toml` lists.
    pub fn fonts(&self) -> Result<Vec<FontFile<'_>>, String> {
        self.config
            .fonts
            .iter()
            .map(|font| {
                let path = self.dir.join(&font.file);
                let extension =
                    path.extension().and_then(|extension| extension.to_str()).unwrap_or_default().to_lowercase();
                if !matches!(extension.as_str(), "ttf" | "otf") {
                    return Err(format!("uxide.toml: the font {} must be a .ttf or .otf file", font.file.display()));
                }
                let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default().to_string();
                let contents = std::fs::read(&path)
                    .map_err(|error| format!("uxide.toml: could not read the font {}: {error}", path.display()))?;
                Ok(FontFile { font, name, contents })
            })
            .collect()
    }
}

/// Deletes what an earlier build has copied to `folder` and this one has not. `list` keeps the names.
fn forget_gone(folder: &Path, list: &Path, copied: &[String]) -> Result<(), String> {
    let before = std::fs::read_to_string(list).unwrap_or_default();
    for gone in before.lines().filter(|name| !copied.iter().any(|copied| copied == name)) {
        crate::util::remove(&folder.join(gone))?;
    }
    crate::util::write_if_changed(list, copied.join("\n").as_bytes())
}

impl Signing {
    /// The key for this build. The environment wins, so that a CI can use another one than
    /// `uxide.toml` names.
    pub fn choose(
        own: Option<&Signing>,
        keystore: Option<String>,
        alias: Option<String>,
    ) -> Result<Option<Signing>, String> {
        let set = |value: Option<String>| value.filter(|value| !value.is_empty());
        let (keystore, alias) = (set(keystore), set(alias));
        if keystore.is_none() && alias.is_none() {
            return Ok(own.cloned());
        }
        let keystore = keystore.map(PathBuf::from).or_else(|| own.map(|own| own.keystore.clone()));
        let alias = alias.or_else(|| own.map(|own| own.alias.clone()));
        match (keystore, alias) {
            (Some(keystore), Some(alias)) => Ok(Some(Signing { keystore, alias })),
            _ => {
                Err("a key needs both UXIDE_KEYSTORE and UXIDE_KEY_ALIAS, or [android.signing] in uxide.toml"
                    .to_string())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Config, Signing, SwiftPackage, forget_gone, with_dependencies, with_packages};

    const SOURCE: &str = r##"
[app]
name = "Shop"
id = "com.example.shop"
icon = "icon.png"

[android]
id = "com.example.shop.old"
min_sdk = 28

[values]
server = "https://example.com"
retries = 3

[variant.staging]
id = "com.example.shop.staging"
name = "Shop (staging)"
values = { server = "https://staging.example.com" }

[variant.beta.android]
id = "com.example.shop.beta"
"##;

    #[test]
    fn a_variant_changes_what_it_names_and_keeps_the_rest() {
        let usual = Config::read(SOURCE, None).unwrap();
        assert_eq!((usual.ios_id(), usual.android_id()), ("com.example.shop", "com.example.shop.old"));

        let staging = Config::read(SOURCE, Some("staging")).unwrap();
        assert_eq!(staging.app.name, "Shop (staging)");
        assert_eq!((staging.ios_id(), staging.android_id()), ("com.example.shop.staging", "com.example.shop.staging"));
        assert_eq!(staging.android.min_sdk, 28);
        assert_eq!(staging.values["server"].as_str(), Some("https://staging.example.com"));
        assert_eq!(staging.values["retries"].as_integer(), Some(3));
        assert!(staging.app.icon.is_some());

        let beta = Config::read(SOURCE, Some("beta")).unwrap();
        assert_eq!((beta.ios_id(), beta.android_id()), ("com.example.shop", "com.example.shop.beta"));
    }

    #[test]
    fn a_local_file_counts_as_if_its_lines_stood_in_the_other_one() {
        let local =
            "[ios]\nteam = \"ABCDE12345\"\n[values]\nserver = \"http://10.0.0.2\"\n[variant.mine]\nname = \"Mine\"";
        let read = |variant| Config::read_with(SOURCE, Some(local), variant).unwrap();
        let usual = read(None);
        assert_eq!(usual.ios.team.as_deref(), Some("ABCDE12345"));
        assert_eq!(usual.values["server"].as_str(), Some("http://10.0.0.2"));
        assert_eq!(usual.values["retries"].as_integer(), Some(3));
        let staging = read(Some("staging"));
        assert_eq!(staging.ios.team.as_deref(), Some("ABCDE12345"));
        assert_eq!(staging.values["server"].as_str(), Some("https://staging.example.com"));
        assert_eq!(read(Some("mine")).app.name, "Mine");
        let wrong = Config::read_with(SOURCE, Some("[ios]\nteem = \"A\""), None).unwrap_err();
        assert!(wrong.starts_with("with uxide.local.toml:") && wrong.contains("teem"), "{wrong}");
        assert_eq!(super::names(&local.parse().unwrap(), ""), ["ios.team", "values.server", "variant.mine.name"]);
    }

    #[test]
    fn another_command_that_wrote_the_project_is_named() {
        assert_eq!(super::other_writer("", "0.11.0"), None);
        assert_eq!(super::other_writer("0.11.0", "0.11.0"), None);
        let note = super::other_writer("0.11.0", "0.11.0+20a09b0").unwrap();
        assert!(note.starts_with("uxide 0.11.0 wrote this project last, and uxide 0.11.0+20a09b0 writes it anew."));
    }

    #[test]
    fn the_app_decides_the_version_of_a_library_that_a_module_needs_too() {
        let package = |url: &str, exact: &str, product: &str| SwiftPackage {
            url: Some(url.to_string()),
            path: None,
            version: None,
            exact: Some(exact.to_string()),
            branch: None,
            revision: None,
            products: vec![product.to_string()],
        };
        let own = [package("https://example.com/moves.git", "2.0.0", "MovesUI")];
        let wanted =
            [package("https://example.com/Moves", "1.0.0", "Moves"), package("https://example.com/b", "1.0.0", "B")];
        let all = with_packages(&own, &wanted);
        assert_eq!(all.len(), 2);
        assert_eq!((all[0].exact.as_deref(), all[0].products.join(" ")), (Some("2.0.0"), "MovesUI Moves".to_string()));

        let own = ["com.example:moves:2.0.0".to_string()];
        let wanted = ["com.example:moves:1.0.0@aar".to_string(), "com.example:moves-core:1.0.0".to_string()];
        assert_eq!(with_dependencies(&own, &wanted), ["com.example:moves:2.0.0", "com.example:moves-core:1.0.0"]);
    }

    #[test]
    fn the_environment_can_name_another_key() {
        let own = Signing { keystore: "own.jks".into(), alias: "own".into() };
        let choose = |own, keystore: Option<&str>, alias: Option<&str>| {
            let chosen = Signing::choose(own, keystore.map(str::to_string), alias.map(str::to_string));
            chosen.map(|key| key.map(|key| (key.keystore.display().to_string(), key.alias)))
        };
        let pair = |keystore: &str, alias: &str| Ok(Some((keystore.to_string(), alias.to_string())));
        assert_eq!(choose(None, None, Some("")), Ok(None));
        assert_eq!(choose(Some(&own), None, None), pair("own.jks", "own"));
        assert_eq!(choose(Some(&own), Some("ci.jks"), None), pair("ci.jks", "own"));
        assert_eq!(choose(None, Some("ci.jks"), Some("upload")), pair("ci.jks", "upload"));
        assert!(choose(None, Some("ci.jks"), None).is_err());
    }

    #[test]
    fn a_native_file_that_has_gone_leaves_the_generated_project() {
        let base = std::env::temp_dir().join(format!("uxide-gone-{}", std::process::id()));
        let (folder, list) = (base.join("java"), base.join("native-files.txt"));
        std::fs::create_dir_all(folder.join("com")).unwrap();
        for name in ["com/Old.kt", "com/Words.kt", "Bridge.kt"] {
            std::fs::write(folder.join(name), "").unwrap();
        }
        forget_gone(&folder, &list, &["com/Old.kt".to_string(), "com/Words.kt".to_string()]).unwrap();
        forget_gone(&folder, &list, &["com/Words.kt".to_string()]).unwrap();
        // Uxide's own file is on no list.
        let left = ["com/Old.kt", "com/Words.kt", "Bridge.kt"].map(|name| folder.join(name).exists());
        assert_eq!(left, [false, true, true]);
        std::fs::remove_dir_all(base).unwrap();
    }

    /// The names that serde offers when it meets one it does not know.
    fn keys(header: &str) -> Vec<String> {
        let source = format!("{header}\nno_such_key = 1");
        let error = toml::from_str::<Config>(&source).unwrap_err().to_string();
        let (_, known) = error.split_once(", expected ").unwrap_or_else(|| panic!("{header}: {error}"));
        known.split('`').skip(1).step_by(2).map(str::to_string).collect()
    }

    #[test]
    fn the_quick_reference_has_every_key() {
        let quick = include_str!("../../../docs/src/reference/quick.md");
        for header in [
            "[app]",
            "[[font]]",
            "[splash]",
            "[ios]",
            "[ios.privacy]",
            "[[ios.privacy.collected]]",
            "[[ios.package]]",
            "[[ios.xcframework]]",
            "[android]",
            "[android.signing]",
            "[web]",
            "[gtk]",
            "[mac]",
            "[windows]",
            "[patchable]",
            "[run]",
        ] {
            let (_, part) = quick.split_once(&format!("### {header}\n")).unwrap_or_else(|| panic!("no part {header}"));
            let part = part.split("\n#").next().unwrap_or_default();
            let rows = part.lines().filter(|line| line.starts_with("| `")).filter_map(|line| line.split(" | ").next());
            let mut shown: Vec<_> = rows.flat_map(|names| names.split('`').skip(1).step_by(2)).collect();
            let keys = keys(header);
            let mut expected: Vec<_> = keys.iter().map(String::as_str).collect();
            shown.sort_unstable();
            expected.sort_unstable();
            assert_eq!(shown, expected, "{header} in quick.md");
        }
        for section in keys("") {
            assert!(
                quick.contains(&format!("### [{section}")) || quick.contains(&format!("### [[{section}]]")),
                "{section}"
            );
        }
    }

    #[test]
    fn a_permission_text_has_a_translation_in_every_language_or_in_none() {
        let read = |languages: &str, texts: &str| {
            let source = SOURCE.replace("icon = \"icon.png\"", &format!("languages = {languages}"));
            Config::read(&format!("{source}\n[ios.info]\nNSCameraUsageDescription = \"Scan\"\n{texts}"), None)
        };
        let polish = "[ios.info.pl]\nNSCameraUsageDescription = \"Skanuj\"";
        let (usual, translated) = read("[\"en\", \"pl\"]", polish).unwrap().ios_info();
        assert_eq!(usual.keys().collect::<Vec<_>>(), ["NSCameraUsageDescription"]);
        assert_eq!(translated["pl"]["NSCameraUsageDescription"].as_str(), Some("Skanuj"));
        // Without any translation nothing is asked for.
        assert!(read("[\"en\", \"pl\"]", "").is_ok());
        // Tables that iOS knows are no languages.
        let scenes = read("[\"en\"]", "[ios.info.UIApplicationSceneManifest]\na = 1").unwrap().ios_info();
        assert!(scenes.0.contains_key("UIApplicationSceneManifest") && scenes.1.is_empty());

        let error = |languages, texts| read(languages, texts).unwrap_err();
        assert!(error("[\"en\"]", polish).contains("`app.languages` does not name"));
        assert!(error("[\"en\", \"pl\", \"de\"]", polish).contains("no text in `de`"));
        let other = "[ios.info.pl]\nNSCameraUsageDescription = \"a\"\nNSFaceIDUsageDescription = \"b\"";
        assert!(error("[\"en\", \"pl\"]", other).contains("no text under [ios.info]"));
        assert!(error("[\"en\", \"pl\"]", "[ios.info.pl]\nNSCameraUsageDescription = 1").contains("must be a text"));
    }

    #[test]
    fn a_setting_that_uxide_finds_the_app_by_is_refused() {
        let with = |setting: &str| Config::read(&format!("{SOURCE}\n[ios.build_settings]\n{setting}"), None);
        assert!(with("TARGETED_DEVICE_FAMILY = \"1\"").is_ok());
        assert!(with("PRODUCT_NAME = \"Shop\"").unwrap_err().contains("belongs to Uxide"));
        assert!(Config::read(&format!("{SOURCE}\n[ios]\ndevices = []"), None).unwrap_err().contains("is empty"));
    }

    #[test]
    fn the_section_of_older_versions_is_explained() {
        let error = Config::read(&format!("{SOURCE}\n[desktop]\nwidth = 420"), None).unwrap_err();
        assert!(error.contains("stand under each target"), "{error}");
    }

    #[test]
    fn each_target_with_a_window_has_its_own_size() {
        let config = Config::read(&format!("{SOURCE}\n[gtk]\nwidth = 420\n[windows]\nmin_height = 90"), None).unwrap();
        assert_eq!((config.gtk.width, config.windows.width, config.mac.width), (420, 1000, 1000));
        assert_eq!((config.gtk.min_height, config.windows.min_height, config.mac.min_height), (300, 90, 300));
    }

    #[test]
    fn an_error_that_comes_from_another_version_says_so() {
        assert_eq!(super::with_versions("unknown field".into(), env!("CARGO_PKG_VERSION")), "unknown field");
        assert!(super::with_versions("unknown field".into(), "9.1.0").contains("--version 9.1.0"));
    }

    #[test]
    fn only_a_public_key_is_taken_for_messages() {
        let with = |key: &str| Config::read(&format!("{SOURCE}\n[web]\npush_key = \"{key}\""), None);
        assert!(with(&format!("B{}", "a-_9".repeat(22).split_at(86).0)).is_ok());
        assert!(with(&"a".repeat(43)).unwrap_err().contains("belongs only on your server"));
    }

    #[test]
    fn a_mistake_in_a_variant_is_found_in_every_build() {
        let wrong = format!("{SOURCE}\n[variant.dev]\nnmae = \"Dev\"");
        assert!(Config::read(&wrong, None).unwrap_err().contains("in [variant.dev]"));
        let wrong = format!("{SOURCE}\n[variant.dev]\nid = \"dev\"");
        assert!(Config::read(&wrong, None).unwrap_err().contains("in [variant.dev]: `app.id = \"dev\"`"));
        let unknown = Config::read(SOURCE, Some("stagin")).unwrap_err();
        assert!(unknown.contains("no variant `stagin`") && unknown.contains("beta, staging"), "{unknown}");
    }
}
