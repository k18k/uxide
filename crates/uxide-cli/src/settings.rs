//! How Cargo compiles an app for a phone, as far as the app does not say it itself.
//!
//! Cargo's own defaults are for programs on a computer. In an app with large libraries they
//! make hundreds of megabytes, which are copied to a device after every change.

use std::path::PathBuf;

use crate::project::Project;
use crate::util::write_if_changed;

#[derive(Clone, Copy, PartialEq)]
pub enum Build {
    /// For `run` and `test`.
    Debug,
    /// The names and lines stay in the library, for `uxide symbolicate`. They are taken out of the app later.
    Release,
    /// The names go too: nothing reads them in a browser.
    Web,
}

impl Build {
    pub fn new(release: bool) -> Build {
        if release { Build::Release } else { Build::Debug }
    }

    fn settings(self) -> &'static [(&'static str, &'static str)] {
        match self {
            // A panic says its file and line without this. It is for stepping through the code by line.
            Build::Debug => &[("debug", "\"line-tables-only\"")],
            Build::Release => &[
                ("codegen-units", "1"),
                ("debug", "\"line-tables-only\""),
                ("lto", "\"fat\""),
                ("opt-level", "\"s\""),
                ("strip", "\"none\""),
            ],
            Build::Web => &[("codegen-units", "1"), ("lto", "\"fat\""), ("opt-level", "\"s\""), ("strip", "true")],
        }
    }

    /// Those of the dependencies: they are compiled once, so optimizing them costs little, and it
    /// makes them a third of the size and the app faster.
    fn of_dependencies(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Build::Debug => &[("codegen-units", "1"), ("debug", "false"), ("opt-level", "\"s\"")],
            Build::Release | Build::Web => &[],
        }
    }

    fn profile(self) -> &'static str {
        if self == Build::Debug { "dev" } else { "release" }
    }

    fn name(self) -> &'static str {
        match self {
            Build::Debug => "debug.toml",
            Build::Release => "release.toml",
            Build::Web => "web.toml",
        }
    }

    /// A configuration for Cargo with what `manifest`, the `Cargo.toml` of the workspace, leaves open.
    fn configuration(self, manifest: &str) -> String {
        let manifest: toml::Table = manifest.parse().unwrap_or_default();
        let own = manifest.get("profile").and_then(|all| all.get(self.profile()));
        let of_all = own.and_then(|own| own.get("package")).and_then(|packages| packages.get("*"));
        let has = |place: Option<&toml::Value>, name: &str| place.is_some_and(|place| place.get(name).is_some());
        let lines = |settings: &[(&str, &str)], is_taken: &dyn Fn(&str) -> bool| {
            let free = settings.iter().filter(|(name, _)| !is_taken(name));
            free.map(|(name, value)| format!("{name} = {value}\n")).collect::<String>()
        };
        let profile = self.profile();
        let whole = lines(self.settings(), &|name| has(own, name));
        // What an app says for everything is meant for its dependencies too.
        let dependencies = lines(self.of_dependencies(), &|name| has(own, name) || has(of_all, name));
        format!("[profile.{profile}]\n{whole}\n[profile.{profile}.package.\"*\"]\n{dependencies}")
    }
}

/// Writes the configuration and returns where it is, for `cargo --config`.
pub fn write(project: &Project, build: Build) -> Result<PathBuf, String> {
    let manifest = std::fs::read_to_string(project.workspace_root.join("Cargo.toml")).unwrap_or_default();
    let file = project.generated("cargo").join(build.name());
    write_if_changed(&file, build.configuration(&manifest).as_bytes())?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(build: Build, manifest: &str) -> toml::Table {
        build.configuration(manifest).parse().unwrap()
    }

    #[test]
    fn an_app_without_settings_gets_small_builds() {
        let debug = read(Build::Debug, "[package]\nname = \"app\"");
        assert_eq!(debug["profile"]["dev"]["debug"].as_str(), Some("line-tables-only"));
        assert_eq!(debug["profile"]["dev"]["package"]["*"]["opt-level"].as_str(), Some("s"));
        let release = read(Build::Release, "");
        assert_eq!(release["profile"]["release"]["lto"].as_str(), Some("fat"));
        // `uxide symbolicate` needs the names.
        assert_eq!(release["profile"]["release"]["strip"].as_str(), Some("none"));
        assert_eq!(read(Build::Web, "")["profile"]["release"]["strip"].as_bool(), Some(true));
    }

    #[test]
    fn what_the_app_says_itself_wins() {
        let release = read(Build::Release, "[profile.release]\nopt-level = 3\n");
        assert!(release["profile"]["release"].get("opt-level").is_none());
        assert!(release["profile"]["release"].get("lto").is_some());
        // For everything, so for the dependencies too.
        let debug = read(Build::Debug, "[profile.dev]\ndebug = true\n");
        assert!(debug["profile"]["dev"].get("debug").is_none());
        assert!(debug["profile"]["dev"]["package"]["*"].get("debug").is_none());
        let debug = read(Build::Debug, "[profile.dev.package.\"*\"]\nopt-level = 3\n");
        assert!(debug["profile"]["dev"]["package"]["*"].get("opt-level").is_none());
        assert!(debug["profile"]["dev"]["package"]["*"].get("debug").is_some());
    }
}
