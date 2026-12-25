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
///
/// The first line of each file names the modules that need it. A module the
/// app never calls stays out of the app, together with its permissions: the
/// compiler has dropped the calls, so its name is not in the compiled code.
pub mod modules {
    macro_rules! modules {
        ($folder:literal, $($name:literal),+ $(,)?) => {
            &[$(($name, include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/templates/", $folder, "/", $name)))),+]
        };
    }

    /// The name of a file, and what is in it.
    pub type Source = (&'static str, &'static str);

    pub const IOS: &[Source] = modules!(
        "ios/Modules",
        "UxideAccessCamera.swift",
        "UxideAccessContacts.swift",
        "UxideAccessLocation.swift",
        "UxideAccessMicrophone.swift",
        "UxideAccessNotifications.swift",
        "UxideAccessPhotos.swift",
        "UxideBiometrics.swift",
        "UxideCamera.swift",
        "UxideCrashes.swift",
        "UxideDatabase.swift",
        "UxideDates.swift",
        "UxideExports.swift",
        "UxideFiles.swift",
        "UxideFormats.swift",
        "UxideGuardedSecrets.swift",
        "UxideInspecting.swift",
        "UxideNotifications.swift",
        "UxidePhotos.swift",
        "UxidePicking.swift",
        "UxideSecrets.swift",
        "UxideSockets.swift",
        "UxideTesting.swift",
        "UxideTransfers.swift",
        "UxideWebView.swift",
    );

    pub const ANDROID: &[Source] = modules!(
        "android/modules",
        "Access.kt",
        "Biometrics.kt",
        "Camera.kt",
        "Crashes.kt",
        "Database.kt",
        "Dates.kt",
        "Exports.kt",
        "Files.kt",
        "Formats.kt",
        "GuardedSecrets.kt",
        "Inspecting.kt",
        "Notifications.kt",
        "Photos.kt",
        "Picking.kt",
        "Secrets.kt",
        "Sockets.kt",
        "Testing.kt",
        "Transfers.kt",
        "WebViews.kt",
    );

    /// What a module of Android adds to the manifest, inside `<application>`.
    pub const ANDROID_MANIFEST: &[(&str, &str)] = &[
        (
            "Notifications.kt",
            r#"        <!-- Shows notifications planned for later. -->
        <receiver
            android:name="dev.uxide.NotificationReceiver"
            android:exported="false" />
"#,
        ),
        (
            "Camera.kt",
            r#"        <!-- Lets the camera write a photo into the app's cache. -->
        <provider
            android:name="dev.uxide.CameraFiles"
            android:authorities="${applicationId}.uxide.camera"
            android:exported="false"
            android:grantUriPermissions="true" />
"#,
        ),
        (
            "Exports.kt",
            r#"        <!-- Lets another app read a file that the user shares with it. -->
        <provider
            android:name="dev.uxide.SharedFiles"
            android:authorities="${applicationId}.uxide.shared"
            android:exported="false"
            android:grantUriPermissions="true" />
"#,
        ),
    ];

    /// The permissions a module of Android needs by itself.
    pub const ANDROID_PERMISSIONS: &[(&str, &str)] = &[
        ("Notifications.kt", "android.permission.POST_NOTIFICATIONS"),
        ("Biometrics.kt", "android.permission.USE_BIOMETRIC"),
    ];

    /// What `Permission` asks for, by the names in the compiled code.
    pub const ASKED_ON_ANDROID: &[&str] = &[
        "android.permission.CAMERA",
        "android.permission.RECORD_AUDIO",
        "android.permission.ACCESS_FINE_LOCATION",
        "android.permission.ACCESS_COARSE_LOCATION",
        "android.permission.READ_CONTACTS",
        "android.permission.READ_MEDIA_IMAGES",
        "android.permission.POST_NOTIFICATIONS",
    ];

    /// The texts for `Info.plist` that iOS wants for a module.
    pub const IOS_TEXTS: &[(&str, &str)] = &[
        ("UxideCamera.swift", "NSCameraUsageDescription"),
        ("UxideAccessCamera.swift", "NSCameraUsageDescription"),
        ("UxideAccessMicrophone.swift", "NSMicrophoneUsageDescription"),
        ("UxideAccessLocation.swift", "NSLocationWhenInUseUsageDescription"),
        ("UxideAccessContacts.swift", "NSContactsUsageDescription"),
        ("UxideAccessPhotos.swift", "NSPhotoLibraryUsageDescription"),
        ("UxideBiometrics.swift", "NSFaceIDUsageDescription"),
        ("UxideGuardedSecrets.swift", "NSFaceIDUsageDescription"),
    ];

    /// The icon of notifications.
    pub const ANDROID_NOTIFICATION_ICON: &[u8] =
        include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/templates/android/modules/uxide_notification.xml"));

    pub const WEB: &[Source] = modules!(
        "web/modules",
        "access.js",
        "biometrics.js",
        "camera.js",
        "dates.js",
        "exports.js",
        "files.js",
        "formats.js",
        "inspecting.js",
        "photos.js",
        "picking.js",
        "secrets.js",
        "sockets.js",
        "testing.js",
        "transfers.js",
        "web_view.js",
    );

    /// The modules that need a file, as its first line names them.
    fn needed_by(source: &Source) -> impl Iterator<Item = &'static str> {
        let first = source.1.lines().next().unwrap_or_default();
        first.trim_start_matches("// For:").split_whitespace()
    }

    /// The files an app needs, by the code the compiler has made of it.
    pub fn used(all: &'static [Source], compiled: &[Vec<u8>]) -> Vec<Source> {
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
        all.iter().copied().filter(|source| needed_by(source).any(|name| found.contains(&name))).collect()
    }

    /// The names of the modules that stay out, for telling the user.
    pub fn left_out(all: &'static [Source], used: &[Source]) -> Option<String> {
        let name = |file: &str| {
            let name = file.split('.').next().unwrap_or(file).trim_start_matches("Uxide").to_lowercase();
            (!["picking", "testing", "inspecting"].contains(&name.as_str()) && !name.starts_with("access"))
                .then_some(name)
        };
        let names: Vec<_> =
            all.iter().filter(|source| !used.contains(source)).filter_map(|(file, _)| name(file)).collect();
        (!names.is_empty()).then(|| names.join(", "))
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn only_modules_named_in_the_code_are_used() {
            let names = |code: &str| {
                let used = used(ANDROID, &[code.as_bytes().to_vec()]);
                used.iter().map(|(name, _)| *name).collect::<Vec<_>>()
            };
            assert!(names("Files, Camera and other words").is_empty());
            // Strings lie next to each other in compiled code.
            assert_eq!(names("..dev.uxide.Datesdev.uxide.Database.."), ["Database.kt", "Dates.kt"]);
            assert_eq!(names("dev.uxide.Camera"), ["Camera.kt", "Photos.kt", "Picking.kt"]);
            assert_eq!(names("dev.uxide.Files"), ["Files.kt", "Picking.kt"]);
        }

        #[test]
        fn every_file_says_who_needs_it() {
            for source in [IOS, ANDROID, WEB].into_iter().flatten() {
                assert!(source.1.starts_with("// For: ") && needed_by(source).count() > 0, "{}", source.0);
            }
        }
    }
}

/// The icon used when `uxide.toml` names none.
pub const DEFAULT_ICON: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/templates/icon.png"));

pub type Values = BTreeMap<&'static str, String>;

/// Writes `files` into `folder`, filling in the placeholders.
pub fn write(files: &[File], folder: &Path, values: &Values) -> Result<(), String> {
    for file in files {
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
