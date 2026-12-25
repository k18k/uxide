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
    file!("ios", "App/UxideDevice.swift"),
    file!("ios", "App/UxideNetwork.swift"),
    file!("ios", "App/App-Bridging-Header.h"),
    file!("ios", "App/Assets.xcassets/Contents.json"),
    file!("ios", "App/Assets.xcassets/AccentColor.colorset/Contents.json"),
    file!("ios", "App/Assets.xcassets/AppIcon.appiconset/Contents.json"),
    file!("ios", "include/uxide.h"),
    file!("ios", "Info.plist"),
    file!("ios", "build-rust.sh", executable),
];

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
    file!("android", "app/src/main/res/drawable/uxide_notification.xml"),
    file!("android", "app/src/main/res/mipmap-anydpi-v26/ic_launcher.xml"),
    file!("android", "app/src/main/java/dev/uxide/BoxView.kt"),
    file!("android", "app/src/main/java/dev/uxide/Bridge.kt"),
    file!("android", "app/src/main/java/dev/uxide/Modules.kt"),
    file!("android", "app/src/main/java/dev/uxide/Device.kt"),
    file!("android", "app/src/main/java/dev/uxide/Gestures.kt"),
    file!("android", "app/src/main/java/dev/uxide/Motion.kt"),
    file!("android", "app/src/main/java/dev/uxide/Network.kt"),
    file!("android", "app/src/main/java/dev/uxide/Pictures.kt"),
    file!("android", "app/src/main/java/dev/uxide/host/MainActivity.kt"),
];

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
