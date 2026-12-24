//! Finding the app and reading `uxide.toml`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Deserialize;

use crate::util::output;

/// `uxide.toml`: what the app is called and how it is packaged.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub app: App,
    /// The font files that ship with the app.
    #[serde(default, rename = "font")]
    pub fonts: Vec<Font>,
    #[serde(default)]
    pub ios: Ios,
    #[serde(default)]
    pub android: Android,
    #[serde(default)]
    pub web: Web,
}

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
    /// The app's own link scheme: `notes` for `notes://...`.
    pub scheme: Option<String>,
    /// Domains whose links open in the app instead of the browser.
    #[serde(default)]
    pub domains: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ios {
    #[serde(default = "default_ios_target")]
    pub deployment_target: String,
    /// The Apple developer team id, needed to run on a device or to ship.
    pub team: Option<String>,
    /// Extra `Info.plist` entries, such as permission texts.
    #[serde(default)]
    pub info: BTreeMap<String, toml::Value>,
    /// Extra Xcode build settings.
    #[serde(default)]
    pub build_settings: BTreeMap<String, String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Android {
    #[serde(default = "default_min_sdk")]
    pub min_sdk: u32,
    /// Permissions for the manifest, like `android.permission.CAMERA`.
    #[serde(default)]
    pub permissions: Vec<String>,
    /// Extra Gradle dependencies, like `androidx.camera:camera-core:1.4.0`.
    #[serde(default)]
    pub dependencies: Vec<String>,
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
            deployment_target: default_ios_target(),
            team: None,
            info: BTreeMap::new(),
            build_settings: BTreeMap::new(),
        }
    }
}

impl Default for Android {
    fn default() -> Self {
        Android { min_sdk: default_min_sdk(), permissions: Vec::new(), dependencies: Vec::new() }
    }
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
        let config: Config = toml::from_str(&source).map_err(|error| format!("{}:\n{error}", config_path.display()))?;
        config.check()?;

        Ok(Project {
            dir,
            config,
            package,
            lib,
            target_dir: PathBuf::from(text(&metadata["target_directory"])),
            workspace_root: PathBuf::from(text(&metadata["workspace_root"])),
        })
    }

    /// Where the generated project for a platform lives. It is rebuilt from
    /// `uxide.toml` whenever needed, so nothing in it is edited by hand.
    pub fn generated(&self, platform: &str) -> PathBuf {
        self.target_dir.join("uxide").join(&self.package).join(platform)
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

impl Config {
    fn check(&self) -> Result<(), String> {
        let id = &self.app.id;
        let valid_part = |part: &str| {
            part.chars().next().is_some_and(|first| first.is_ascii_alphabetic())
                && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        };
        if id.split('.').count() < 2 || !id.split('.').all(valid_part) {
            return Err(format!(
                "uxide.toml: `app.id = \"{id}\"` is not a valid id. Use at least two parts of letters, digits and \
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
        if let Some(base) = &self.web.base
            && !(base.starts_with('/') && base.ends_with('/'))
        {
            return Err(format!("uxide.toml: `web.base = \"{base}\"` must start and end with `/`, like `/app/`"));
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
