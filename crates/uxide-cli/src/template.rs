//! The platform projects Uxide generates, built into the binary.

use std::collections::BTreeMap;
use std::path::Path;

use crate::util::write_if_changed;

pub struct File {
    /// Path inside the generated project.
    pub path: &'static str,
    pub contents: &'static [u8],
    /// Whether `{{name}}` placeholders are filled in.
    pub text: bool,
    pub executable: bool,
}

macro_rules! file {
    ($folder:literal, $path:literal) => {
        File {
            path: $path,
            contents: include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/templates/", $folder, "/", $path)),
            text: true,
            executable: false,
        }
    };
    ($folder:literal, $path:literal, executable) => {
        File { executable: true, ..file!($folder, $path) }
    };
    ($folder:literal, $path:literal, binary) => {
        File { text: false, ..file!($folder, $path) }
    };
}

pub const IOS: &[File] = &[
    file!("ios", "App.xcodeproj/project.pbxproj"),
    file!("ios", "App/App.swift"),
    file!("ios", "App/ContentView.swift"),
    file!("ios", "App/RustView.swift"),
    file!("ios", "App/UxideModules.swift"),
    file!("ios", "App/UxideStart.swift"),
    file!("ios", "App/App-Bridging-Header.h"),
    file!("ios", "App/Assets.xcassets/Contents.json"),
    file!("ios", "App/Assets.xcassets/AccentColor.colorset/Contents.json"),
    file!("ios", "App/Assets.xcassets/AppIcon.appiconset/Contents.json"),
    file!("ios", "include/uxide.h"),
    file!("ios", "Info.plist"),
    file!("ios", "build-rust.sh", executable),
];

/// The app that touches the screen for `uxide test ios`.
pub const IOS_TEST: &[File] =
    &[file!("ios-test", "Touch.xcodeproj/project.pbxproj", binary), file!("ios-test", "Touch/Touch.swift", binary)];

pub const WEB: &[File] = &[
    file!("web", "index.html"),
    file!("web", "app.js"),
    file!("web", "uxide.js"),
    file!("web", "manifest.webmanifest"),
];

pub const ANDROID: &[File] = &[
    file!("android", "settings.gradle.kts"),
    file!("android", "build.gradle.kts"),
    file!("android", "gradle.properties"),
    file!("android", "gradlew", executable),
    file!("android", "gradlew.bat"),
    file!("android", "gradle/wrapper/gradle-wrapper.jar", binary),
    file!("android", "gradle/wrapper/gradle-wrapper.properties"),
    file!("android", "app/build.gradle.kts"),
    file!("android", "app/src/main/AndroidManifest.xml"),
    file!("android", "app/src/debug/AndroidManifest.xml"),
    file!("android", "app/src/main/res/values/strings.xml"),
    file!("android", "app/src/main/res/values/themes.xml"),
    file!("android", "app/src/main/res/values-v31/themes.xml"),
    file!("android", "app/src/main/res/drawable/uxide_start.xml"),
    file!("android", "app/src/main/res/mipmap-anydpi-v26/ic_launcher.xml"),
    file!("android", "app/src/main/java/dev/uxide/BoxView.kt"),
    file!("android", "app/src/main/java/dev/uxide/Bridge.kt"),
    file!("android", "app/src/main/java/dev/uxide/Modules.kt"),
    file!("android", "app/src/main/java/dev/uxide/Gestures.kt"),
    file!("android", "app/src/main/java/dev/uxide/Motion.kt"),
    file!("android", "app/src/main/java/dev/uxide/Pictures.kt"),
    file!("android", "app/src/main/java/dev/uxide/host/MainActivity.kt"),
];

/// The native half of the modules that come with Uxide: `Camera`, `Database`…
/// Each has a folder in `modules/` of the package `uxide`, from where it is read
/// in the version that the app uses.
///
/// The first line of each file names the modules that need it. A module the
/// app never calls stays out of the app, together with its permissions: the
/// compiler has dropped the calls, so its name is not in the compiled code.
pub mod modules {
    use std::collections::{BTreeMap, BTreeSet};
    use std::path::{Path, PathBuf};
    use std::sync::OnceLock;

    use serde::Deserialize;

    use crate::privacy::Reason;
    use crate::project::SwiftPackage;

    /// The name of a file, and what is in it.
    pub type Source = (String, String);

    #[derive(Default)]
    pub struct Modules {
        pub ios: Vec<Source>,
        pub android: Vec<Source>,
        pub web: Vec<Source>,
        /// The module that a file belongs to.
        pub folder_of: BTreeMap<String, String>,
        /// The files for the resources of an Android app.
        pub drawables: Vec<Source>,
        /// The names of the texts for `Info.plist` that iOS wants for a file.
        pub ios_info: Vec<(String, Vec<String>)>,
        /// Why a file uses parts of the system that Apple wants a reason for.
        pub ios_privacy: Vec<(String, Vec<Reason>)>,
        /// The Swift packages of others that a file is built on.
        pub ios_packages: Vec<(String, Vec<SwiftPackage>)>,
        /// Libraries of the system that are linked before those packages.
        pub ios_libraries: Vec<(String, Vec<String>)>,
        /// The permissions a file needs by itself.
        pub android_permissions: Vec<(String, Vec<String>)>,
        /// What a file adds to the manifest, inside `<application>`.
        pub android_manifest: Vec<(String, String)>,
        /// The Gradle dependencies that a file is built on.
        pub android_dependencies: Vec<(String, Vec<String>)>,
        /// What `Permission` asks for, by the names in the compiled code.
        pub asked_on_android: Vec<String>,
    }

    /// `module.toml`: what the files of a module need, by their names.
    #[derive(Default, Deserialize)]
    #[serde(deny_unknown_fields, default)]
    struct Needs {
        ios: Ios,
        android: Android,
    }

    #[derive(Default, Deserialize)]
    #[serde(deny_unknown_fields, default)]
    struct Ios {
        info: BTreeMap<String, Vec<String>>,
        privacy: BTreeMap<String, Vec<Reason>>,
        packages: BTreeMap<String, Vec<SwiftPackage>>,
        libraries: BTreeMap<String, Vec<String>>,
    }

    #[derive(Default, Deserialize)]
    #[serde(deny_unknown_fields, default)]
    struct Android {
        permissions: BTreeMap<String, Vec<String>>,
        manifest: BTreeMap<String, String>,
        dependencies: BTreeMap<String, Vec<String>>,
        asked: Vec<String>,
    }

    static LOADED: OnceLock<Modules> = OnceLock::new();

    /// Reads the modules of the package `uxide` in this folder. Once is enough.
    pub fn load(package: &Path) -> Result<(), String> {
        if LOADED.get().is_none() {
            let _ = LOADED.set(read(&package.join("modules"))?);
        }
        Ok(())
    }

    pub fn all() -> &'static Modules {
        LOADED.get_or_init(Modules::default)
    }

    fn read(folder: &Path) -> Result<Modules, String> {
        let mut all = Modules::default();
        for module in files(folder)? {
            for (platform, extension, sources) in [
                ("ios", "swift", &mut all.ios),
                ("android", "kt", &mut all.android),
                ("android", "xml", &mut all.drawables),
                ("web", "js", &mut all.web),
            ] {
                let own = module.join(platform);
                if !module.join("mod.rs").is_file() || !own.is_dir() {
                    continue;
                }
                for file in files(&own)?.into_iter().filter(|file| file.extension().is_some_and(|own| own == extension))
                {
                    let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    let folder = module.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    all.folder_of.insert(name.clone(), folder);
                    sources.push((name, text(&file)?));
                }
            }
            let needs = module.join("module.toml");
            if needs.is_file() {
                let needs: Needs =
                    toml::from_str(&text(&needs)?).map_err(|error| format!("{}:\n{error}", needs.display()))?;
                all.ios_info.extend(needs.ios.info);
                all.ios_privacy.extend(needs.ios.privacy);
                all.ios_packages.extend(needs.ios.packages);
                all.ios_libraries.extend(needs.ios.libraries);
                all.android_permissions.extend(needs.android.permissions);
                all.android_manifest.extend(needs.android.manifest);
                all.android_dependencies.extend(needs.android.dependencies);
                all.asked_on_android.extend(needs.android.asked);
            }
        }
        for sources in [&mut all.ios, &mut all.android, &mut all.web] {
            sources.sort();
        }
        Ok(all)
    }

    /// What is in a folder, always in the same order.
    fn files(folder: &Path) -> Result<Vec<PathBuf>, String> {
        let entries = std::fs::read_dir(folder).map_err(|error| {
            format!("{}: {error}. This command needs `uxide` {}", folder.display(), env!("CARGO_PKG_VERSION"))
        })?;
        let mut paths: Vec<_> = entries.filter_map(|entry| entry.ok().map(|entry| entry.path())).collect();
        paths.sort();
        Ok(paths)
    }

    fn text(file: &Path) -> Result<String, String> {
        std::fs::read_to_string(file).map_err(|error| format!("could not read {}: {error}", file.display()))
    }

    /// The modules that need a file, as its first line names them.
    fn needed_by(source: &Source) -> impl Iterator<Item = &str> {
        let first = source.1.lines().next().unwrap_or_default();
        first.trim_start_matches("// For:").split_whitespace()
    }

    /// The files an app needs, by the code the compiler has made of it.
    pub fn used<'a>(all: &'a [Source], compiled: &[Vec<u8>]) -> Vec<&'a Source> {
        let mut missing: Vec<&str> = all.iter().flat_map(needed_by).collect();
        let mut found = Vec::new();
        for code in compiled {
            // One way through: this may be 30 MB.
            for (at, byte) in code.iter().enumerate() {
                // All of them start with "dev.uxide." or "Uxide".
                if (*byte == b'd' || *byte == b'U')
                    && missing.iter().any(|name| code[at..].starts_with(name.as_bytes()))
                {
                    let (now, later) = missing.into_iter().partition(|name| code[at..].starts_with(name.as_bytes()));
                    missing = later;
                    found.extend::<Vec<_>>(now);
                }
            }
        }
        all.iter().filter(|source| needed_by(source).any(|name| found.contains(&name))).collect()
    }

    /// The names of the modules that stay out, for telling the user.
    pub fn left_out(sources: &[Source], used: &[&Source]) -> Option<String> {
        // These two are for development, and `permissions` is more than one.
        const UNSAID: [&str; 3] = ["inspect", "permissions", "testing"];
        let folder = |source: &Source| all().folder_of.get(&source.0).map(String::as_str);
        let stays: BTreeSet<_> = used.iter().filter_map(|source| folder(source)).chain(UNSAID).collect();
        let names: BTreeSet<_> = sources.iter().filter_map(folder).filter(|name| !stays.contains(name)).collect();
        (!names.is_empty()).then(|| names.into_iter().collect::<Vec<_>>().join(", "))
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn own() -> Modules {
            read(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../modules")).unwrap()
        }

        #[test]
        fn only_modules_named_in_the_code_are_used() {
            let own = own();
            let names = |code: &str| {
                let used = used(&own.android, &[code.as_bytes().to_vec()]);
                used.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>()
            };
            assert!(names("Files, Camera and other words").is_empty());
            // Strings lie next to each other in compiled code.
            assert_eq!(names("..dev.uxide.Datesdev.uxide.Database.."), ["Database.kt", "Dates.kt", "Sqlite.kt"]);
            assert_eq!(names("dev.uxide.Camera"), ["Camera.kt", "Photos.kt", "Picking.kt"]);
            assert_eq!(names("dev.uxide.Files"), ["Files.kt", "Picking.kt"]);
            assert_eq!(names("dev.uxide.Scanner"), ["Codes.kt", "Scanner.kt"]);
        }

        #[test]
        fn every_file_says_who_needs_it() {
            let Modules { ios, android, web, .. } = own();
            for source in ios.iter().chain(&android).chain(&web) {
                assert!(source.1.starts_with("// For: ") && needed_by(source).count() > 0, "{}", source.0);
            }
        }

        #[test]
        fn a_library_of_others_comes_in_one_exact_version() {
            let own = own();
            assert!(own.ios_packages.iter().flat_map(|(_, all)| all).all(|package| package.exact.is_some()));
            let is_exact = |dependency: &String| {
                let version = dependency.split(':').nth(2).unwrap_or_default();
                version.starts_with(|c: char| c.is_ascii_digit()) && !version.contains(['+', '[', ','])
            };
            assert!(own.android_dependencies.iter().flat_map(|(_, all)| all).all(is_exact));
        }

        #[test]
        fn a_module_asks_only_for_files_it_has() {
            let own = own();
            let has = |sources: &[Source], file: &str| sources.iter().any(|(name, _)| name == file);
            assert!(own.ios_info.iter().all(|(file, _)| has(&own.ios, file)));
            assert!(own.ios_privacy.iter().all(|(file, _)| has(&own.ios, file)));
            assert!(own.android_permissions.iter().all(|(file, _)| has(&own.android, file)));
            assert!(own.android_manifest.iter().all(|(file, _)| has(&own.android, file)));
            assert!(own.ios_packages.iter().all(|(file, _)| has(&own.ios, file)));
            assert!(own.ios_libraries.iter().all(|(file, _)| has(&own.ios, file)));
            assert!(own.android_dependencies.iter().all(|(file, _)| has(&own.android, file)));
            assert_eq!((own.ios_info.len(), own.android_manifest.len(), own.asked_on_android.len()), (13, 4, 7));
        }
    }
}

/// The icon used when `uxide.toml` names none.
pub const DEFAULT_ICON: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/templates/icon.png"));

pub type Values = BTreeMap<&'static str, String>;

/// Writes `files` into `folder`, filling in the placeholders.
pub fn write(files: &[File], folder: &Path, values: &Values) -> Result<(), String> {
    write_some(files, folder, values, |_| true)
}

/// Writes those of the `files` that are `wanted`, by their path.
pub fn write_some(files: &[File], folder: &Path, values: &Values, wanted: impl Fn(&str) -> bool) -> Result<(), String> {
    for file in files.iter().filter(|file| wanted(file.path)) {
        let path = folder.join(file.path);
        if file.text {
            let mut text = String::from_utf8_lossy(file.contents).into_owned();
            for (name, value) in values {
                text = text.replace(&format!("{{{{{name}}}}}"), value);
            }
            if let Some(start) = text.find("{{") {
                let placeholder: String = text[start..].chars().take(40).collect();
                return Err(format!(
                    "internal error: `{}` has an unfilled placeholder near `{placeholder}`",
                    file.path
                ));
            }
            write_if_changed(&path, text.as_bytes())?;
        } else {
            write_if_changed(&path, file.contents)?;
        }
        #[cfg(unix)]
        if file.executable {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755));
        }
    }
    Ok(())
}
