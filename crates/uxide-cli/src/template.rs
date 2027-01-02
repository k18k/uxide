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
    #[cfg_attr(windows, allow(dead_code, reason = "Windows knows programs by their names"))]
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
        /// All that an app for the Mac may need: those for iOS, and what the folder `mac` has beside
        /// them or in their place.
        pub mac: Vec<Source>,
        pub android: Vec<Source>,
        pub web: Vec<Source>,
        /// Service workers, which a browser wants in files of their own.
        pub web_workers: Vec<Source>,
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
        /// What a file may use of the system only if the app is signed with it.
        pub ios_entitlements: Vec<(String, BTreeMap<String, toml::Value>)>,
        /// What a file may do in the sandbox of a Mac only if the app is signed with it.
        pub mac_entitlements: Vec<(String, BTreeMap<String, toml::Value>)>,
        /// The permissions a file needs by itself.
        pub android_permissions: Vec<(String, Vec<String>)>,
        /// What a file adds to the manifest, inside `<application>`.
        pub android_manifest: Vec<(String, String)>,
        /// The Gradle dependencies that a file is built on.
        pub android_dependencies: Vec<(String, Vec<String>)>,
        /// Scripts that a file loads by itself when it needs them. They lie next to
        /// the page, and are not a part of what every visitor loads first.
        pub web_files: Vec<(String, Vec<Source>)>,
        /// What `Permission` asks for, by the names in the compiled code.
        pub asked_on_android: Vec<String>,
    }

    /// `module.toml`: what the files of a module need, by their names.
    #[derive(Default, Deserialize)]
    #[serde(deny_unknown_fields, default)]
    struct Needs {
        ios: Ios,
        mac: Mac,
        android: Android,
        web: Web,
    }

    #[derive(Default, Deserialize)]
    #[serde(deny_unknown_fields, default)]
    struct Mac {
        entitlements: BTreeMap<String, BTreeMap<String, toml::Value>>,
    }

    #[derive(Default, Deserialize)]
    #[serde(deny_unknown_fields, default)]
    struct Ios {
        info: BTreeMap<String, Vec<String>>,
        privacy: BTreeMap<String, Vec<Reason>>,
        packages: BTreeMap<String, Vec<SwiftPackage>>,
        libraries: BTreeMap<String, Vec<String>>,
        entitlements: BTreeMap<String, BTreeMap<String, toml::Value>>,
    }

    #[derive(Default, Deserialize)]
    #[serde(deny_unknown_fields, default)]
    struct Android {
        permissions: BTreeMap<String, Vec<String>>,
        manifest: BTreeMap<String, String>,
        dependencies: BTreeMap<String, Vec<String>>,
        asked: Vec<String>,
    }

    #[derive(Default, Deserialize)]
    #[serde(deny_unknown_fields, default)]
    struct Web {
        files: BTreeMap<String, Vec<String>>,
    }

    /// How the name of a service worker ends.
    const WORKER: &str = ".worker.js";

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

    impl Modules {
        /// Whether a Swift file changes the Xcode project, so that it is in one only
        /// if the app is seen to call it, in a debug build too.
        pub fn changes_project(&self, file: &str, is_mac: bool) -> bool {
            self.ios_packages.iter().any(|(own, _)| own == file)
                || self.entitlements(is_mac).iter().any(|(own, _)| own == file)
        }

        pub fn swift(&self, is_mac: bool) -> &[Source] {
            if is_mac { &self.mac } else { &self.ios }
        }

        /// What the files need the app to be signed with.
        pub fn entitlements(&self, is_mac: bool) -> &[(String, BTreeMap<String, toml::Value>)] {
            if is_mac { &self.mac_entitlements } else { &self.ios_entitlements }
        }
    }

    fn read(folder: &Path) -> Result<Modules, String> {
        let mut all = Modules::default();
        for module in files(folder)? {
            let needs = module.join("module.toml");
            let needs: Needs = if needs.is_file() {
                toml::from_str(&text(&needs)?).map_err(|error| format!("{}:\n{error}", needs.display()))?
            } else {
                Needs::default()
            };
            for (platform, extension, sources) in [
                ("ios", ".swift", &mut all.ios),
                ("mac", ".swift", &mut all.mac),
                ("android", ".kt", &mut all.android),
                ("android", ".xml", &mut all.drawables),
                ("web", WORKER, &mut all.web_workers),
                ("web", ".js", &mut all.web),
            ] {
                let own = module.join(platform);
                if !module.join("mod.rs").is_file() || !own.is_dir() {
                    continue;
                }
                for file in files(&own)? {
                    let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    let is_worker = name.ends_with(WORKER);
                    if !name.ends_with(extension) || is_worker != (extension == WORKER) {
                        continue;
                    }
                    if platform == "web" && needs.web.files.values().flatten().any(|own| *own == name) {
                        continue;
                    }
                    let folder = module.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    all.folder_of.insert(name.clone(), folder);
                    sources.push((name, text(&file)?));
                }
            }
            for (script, names) in needs.web.files {
                let read = |name: String| text(&module.join("web").join(&name)).map(|contents| (name, contents));
                all.web_files.push((script, names.into_iter().map(read).collect::<Result<_, _>>()?));
            }
            all.ios_info.extend(needs.ios.info);
            all.ios_privacy.extend(needs.ios.privacy);
            all.ios_packages.extend(needs.ios.packages);
            all.ios_libraries.extend(needs.ios.libraries);
            all.ios_entitlements.extend(needs.ios.entitlements);
            all.mac_entitlements.extend(needs.mac.entitlements);
            all.android_permissions.extend(needs.android.permissions);
            all.android_manifest.extend(needs.android.manifest);
            all.android_dependencies.extend(needs.android.dependencies);
            all.asked_on_android.extend(needs.android.asked);
        }
        let shared = all.ios.iter().filter(|(name, _)| !all.mac.iter().any(|(own, _)| own == name));
        let shared: Vec<_> = shared.cloned().collect();
        all.mac.extend(shared);
        for sources in [&mut all.ios, &mut all.mac, &mut all.android, &mut all.web, &mut all.web_workers] {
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
    pub fn needed_by(source: &Source) -> impl Iterator<Item = &str> {
        let first = source.1.lines().next().unwrap_or_default();
        first.trim_start_matches("// For:").split_whitespace()
    }

    /// Whether one of these files names this picture.
    pub fn shows(files: &[&Source], picture: &str) -> bool {
        let name = format!("\"{}\"", picture.trim_end_matches(".xml"));
        files.iter().any(|(_, contents)| contents.contains(&name))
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

    /// The files that work without a library of others. A file beside one with a
    /// library, for the same module, does not: it calls that one.
    pub fn without_library<'a>(all: &'a [Source], libraries: &[(String, Vec<String>)]) -> Vec<&'a Source> {
        let has_library = |source: &&Source| libraries.iter().any(|(file, _)| *file == source.0);
        let heavy: BTreeSet<&str> = all.iter().filter(has_library).flat_map(needed_by).collect();
        all.iter().filter(|source| needed_by(source).any(|name| !heavy.contains(name))).collect()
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
            // A film without controls has no small window.
            assert_eq!(names("dev.uxide.Players"), ["Players.kt"]);
        }

        #[test]
        fn an_app_that_plans_notifications_has_nothing_for_those_of_a_server() {
            let own = own();
            let names = |all: &[Source], code: &str| {
                let used = used(all, &[code.as_bytes().to_vec()]);
                used.iter().map(|(name, _)| name.clone()).collect::<Vec<_>>()
            };
            assert_eq!(names(&own.android, "dev.uxide.Notifications"), ["Notifications.kt", "Shown.kt"]);
            assert_eq!(names(&own.android, "dev.uxide.Push"), ["Push.kt", "Shown.kt"]);
            assert_eq!(
                names(&own.ios, "UxideNotifications"),
                ["UxideNotificationCenter.swift", "UxideNotifications.swift"]
            );
            assert_eq!(names(&own.ios, "UxidePush"), ["UxideNotificationCenter.swift", "UxidePush.swift"]);
            assert_eq!(names(&own.web, "UxidePush"), ["push.js"]);
            assert_eq!(names(&own.web_workers, "UxidePush"), ["uxide-push.worker.js"]);
            assert!(own.changes_project("UxidePush.swift", false));
            assert!(!own.changes_project("UxideNotifications.swift", false));
        }

        #[test]
        fn every_file_says_who_needs_it() {
            let Modules { ios, android, web, web_workers, .. } = own();
            for source in ios.iter().chain(&android).chain(&web).chain(&web_workers) {
                assert!(source.1.starts_with("// For: ") && needed_by(source).count() > 0, "{}", source.0);
            }
        }

        #[test]
        fn a_function_of_a_module_does_not_take_the_place_of_one_of_the_browser() {
            let code = include_str!("../templates/web/uxide.js");
            let first = code.lines().find(|line| !line.is_empty() && !line.starts_with("//"));
            assert_eq!(first, Some("\"use strict\";"));
            assert!(code.find("{{web_modules}}").is_some(), "the modules are in another script, which needs it too");
        }

        #[test]
        fn a_file_that_calls_one_with_a_library_waits_together_with_it() {
            let own = own();
            let light = without_library(&own.android, &own.android_dependencies);
            let has = |file: &str| light.iter().any(|(name, _)| name == file);
            assert!(["Codes.kt", "Scanner.kt", "EncryptedDatabase.kt"].iter().all(|file| !has(file)));
            assert!(["Database.kt", "Sqlite.kt", "Camera.kt"].iter().all(|file| has(file)));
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
        fn a_script_that_is_loaded_late_is_not_a_part_of_the_first_one() {
            let own = own();
            for (script, files) in &own.web_files {
                let (_, code) = own.web.iter().find(|(name, _)| name == script).unwrap();
                for (name, _) in files {
                    assert!(own.web.iter().all(|(other, _)| other != name), "{name} is in what every visitor loads");
                    assert!(code.contains(&format!("\"file:{name}\"")), "{script} does not say where it loads {name}");
                }
            }
        }

        #[test]
        fn an_app_has_the_pictures_of_the_files_it_uses_and_no_others() {
            let own = own();
            let pictures = |name: &str| -> Vec<&str> {
                let used = used(&own.android, &[name.as_bytes().to_vec()]);
                own.drawables.iter().map(|(file, _)| &**file).filter(|file| shows(&used, file)).collect()
            };
            assert_eq!(pictures("dev.uxide.Ringing"), ["uxide_notification.xml", "uxide_call.xml"]);
            assert_eq!(pictures("dev.uxide.Push"), ["uxide_notification.xml"]);
            assert!(pictures("dev.uxide.Haptics").is_empty());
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
            assert!(own.ios_entitlements.iter().all(|(file, _)| has(&own.ios, file)));
            assert!(own.android_dependencies.iter().all(|(file, _)| has(&own.android, file)));
            assert_eq!((own.ios_info.len(), own.android_manifest.len(), own.asked_on_android.len()), (15, 10, 7));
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
