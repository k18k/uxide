//! Android: generate the Gradle project, build the library with the NDK,
//! run on an emulator or a connected device.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use crate::clean;
use crate::doctor::version;
use crate::elf;
use crate::firebase;
use crate::hot::Hot;
use crate::icons;
use crate::project::{INSPECT, Orientation, Platform, Project, Signing, with_dependencies};
use crate::settings::{self, Build};
use crate::splash;
use crate::template::{self, Values, modules};
use crate::util::{
    VERBOSE, ensure_target, output, relative, remove, snapshot, succeeds, wait_for_change, write_if_changed, xml,
};

/// A CPU architecture Android runs on: the Rust target and Android's name for it.
#[derive(Clone, Copy)]
struct Abi {
    triple: &'static str,
    name: &'static str,
    /// The NDK's compiler prefix for it.
    clang: &'static str,
}

/// The target `uxide check` compiles for: that of nearly every phone.
pub const CHECK_TARGET: &str = "aarch64-linux-android";

const ARM64: Abi = Abi { triple: "aarch64-linux-android", name: "arm64-v8a", clang: "aarch64-linux-android" };
const ARM32: Abi = Abi { triple: "armv7-linux-androideabi", name: "armeabi-v7a", clang: "armv7a-linux-androideabi" };
const X86_64: Abi = Abi { triple: "x86_64-linux-android", name: "x86_64", clang: "x86_64-linux-android" };

/// The Rust targets of all of them.
pub const TARGETS: [&str; 3] = [ARM64.triple, ARM32.triple, X86_64.triple];

/// Reads what stands behind `--arch`: Android's names, or those that `build gtk` has.
fn read_abis(names: &str) -> Result<Vec<Abi>, String> {
    let read = |name: &str| match name.trim() {
        "arm64-v8a" | "aarch64" => Ok(vec![ARM64]),
        "armeabi-v7a" | "armv7" => Ok(vec![ARM32]),
        "x86_64" => Ok(vec![X86_64]),
        "all" => Ok(RELEASE_ABIS.to_vec()),
        other => Err(format!("`{other}` is not an architecture of Android: arm64-v8a, armeabi-v7a, x86_64 or all")),
    };
    names.split(',').map(read).collect::<Result<Vec<_>, _>>().map(|all| all.concat())
}

/// The architecture of emulators on this computer.
fn local_abi() -> Abi {
    if cfg!(target_arch = "aarch64") { ARM64 } else { X86_64 }
}

/// The Android SDK folder.
pub fn sdk() -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    ["ANDROID_HOME", "ANDROID_SDK_ROOT"]
        .iter()
        .filter_map(|name| std::env::var_os(name).map(PathBuf::from))
        .chain([home.join("Library/Android/sdk"), home.join("Android/Sdk")])
        .find(|folder| folder.join("platform-tools").is_dir())
        .ok_or_else(|| {
            "the Android SDK was not found. Install Android Studio, or set ANDROID_HOME to the SDK folder.".to_string()
        })
}

/// The newest NDK that is installed.
pub fn ndk(sdk: &Path) -> Result<PathBuf, String> {
    let missing = || {
        "the Android NDK was not found. Install it in Android Studio: Settings > Languages & Frameworks > \
         Android SDK > SDK Tools > NDK."
            .to_string()
    };
    let mut versions: Vec<PathBuf> =
        std::fs::read_dir(sdk.join("ndk")).map_err(|_| missing())?.flatten().map(|entry| entry.path()).collect();
    // As numbers: 100 comes after 27.
    versions.sort_by_key(|path| version(&path.file_name().unwrap_or_default().to_string_lossy()));
    versions.pop().ok_or_else(missing)
}

/// The folder with the NDK's compilers.
pub fn ndk_tools(sdk: &Path) -> Result<PathBuf, String> {
    let host = if cfg!(target_os = "macos") {
        "darwin-x86_64"
    } else if cfg!(target_os = "windows") {
        "windows-x86_64"
    } else {
        "linux-x86_64"
    };
    Ok(ndk(sdk)?.join("toolchains/llvm/prebuilt").join(host).join("bin"))
}

/// Tells Cargo which linker it takes for this architecture, and the build scripts of crates with C
/// code which compiler: SQLite, or the encryption of a connection. What the user has set stays.
fn aim(build: &mut Command, project: &Project, tools: &Path, abi: &Abi) -> Result<(), String> {
    let min_sdk = project.config.android.min_sdk;
    let clang = tools.join(format!("{}{min_sdk}-clang", abi.clang));
    if !clang.is_file() {
        return Err(format!("the NDK has no compiler for Android {min_sdk} ({})", clang.display()));
    }
    let name = abi.triple.replace('-', "_");
    build.env(format!("CARGO_TARGET_{}_LINKER", name.to_uppercase()), &clang);
    let compilers = [
        ("CC", clang),
        ("CXX", tools.join(format!("{}{min_sdk}-clang++", abi.clang))),
        ("AR", tools.join("llvm-ar")),
        ("RANLIB", tools.join("llvm-ranlib")),
    ];
    for (tool, path) in compilers {
        let is_set = |name: String| std::env::var_os(name).is_some();
        if !is_set(format!("{tool}_{name}")) && !is_set(format!("{tool}_{}", abi.triple)) {
            build.env(format!("{tool}_{name}"), path);
        }
    }
    Ok(())
}

/// The same for `uxide check`, which needs a compiler only for crates with C code. So it goes on
/// without the NDK.
pub fn aim_check(build: &mut Command, project: &Project) {
    if let Ok(tools) = sdk().and_then(|sdk| ndk_tools(&sdk)) {
        let _ = aim(build, project, &tools, &ARM64);
    }
}

/// The NDK's tool that finds the line of an address.
pub fn symbolizer() -> Result<PathBuf, String> {
    Ok(ndk_tools(&sdk()?)?.join("llvm-symbolizer"))
}

fn adb(sdk: &Path) -> Command {
    Command::new(sdk.join("platform-tools/adb"))
}

/// A manifest entry for links that open the app.
fn link_filter(attributes: &str, data: &str) -> String {
    let indent = "            ";
    format!(
        "{indent}<intent-filter{attributes}>\n\
         {indent}    <action android:name=\"android.intent.action.VIEW\" />\n\
         {indent}    <category android:name=\"android.intent.category.DEFAULT\" />\n\
         {indent}    <category android:name=\"android.intent.category.BROWSABLE\" />\n\
         {indent}    {data}\n\
         {indent}</intent-filter>\n"
    )
}

fn packed_library(folder: &Path, abi: &Abi) -> PathBuf {
    folder.join("app/src/main/jniLibs").join(abi.name).join("libuxideapp.so")
}

/// The modules of Uxide that the compiled app calls. Before the first build,
/// and for code that will be replaced while the app runs, all of them, but not
/// those that would bring a library of others along for nothing.
fn used_modules(compiled: &[Vec<u8>], hot: bool) -> Vec<&'static modules::Source> {
    let modules::Modules { android, android_dependencies, .. } = modules::all();
    let called = modules::used(android, compiled);
    if !hot && !compiled.is_empty() {
        return called;
    }
    let light = modules::without_library(android, android_dependencies);
    android.iter().filter(|source| light.contains(source) || called.contains(source)).collect()
}

fn compiled(folder: &Path, abis: &[Abi]) -> Vec<Vec<u8>> {
    abis.iter().filter_map(|abi| std::fs::read(packed_library(folder, abi)).ok()).collect()
}

/// The permissions that the app asks for in Rust.
fn asked_for(compiled: &[Vec<u8>]) -> impl Iterator<Item = &'static str> {
    let is_named = |name: &&str| {
        let name = name.as_bytes();
        compiled.iter().any(|code| code.windows(name.len()).any(|part| part == name))
    };
    modules::all().asked_on_android.iter().map(String::as_str).filter(is_named)
}

/// Writes the Gradle project for this app and returns its folder.
/// Compile the app first: that tells which modules it needs.
/// With `hot` the framework is a library of its own, which holds all modules.
fn generate(project: &Project, sdk: &Path, abis: &[Abi], hot: bool) -> Result<PathBuf, String> {
    let folder = project.generated("android");
    project.sign("android")?;
    let compiled = compiled(&folder, abis);
    let used = used_modules(&compiled, hot);
    let config = &project.config;
    let icon = icons::load(project)?;

    let mut values = Values::new();
    values.insert("id", config.android_id().to_string());
    values.insert("version", config.app.version.clone());
    values.insert("build", config.app.build.to_string());
    values.insert("name_xml", xml(&config.app.name).replace('\'', "\\'"));
    values.insert("android_min_sdk", config.android.min_sdk.to_string());
    values.insert("android_abis", abis.iter().map(|abi| format!("\"{}\"", abi.name)).collect::<Vec<_>>().join(", "));
    let is_used = |file: &str| used.iter().any(|(name, _)| *name == file);
    let of_modules = modules::all().android_dependencies.iter().filter(|(file, _)| is_used(file));
    let dependencies = with_dependencies(&config.android.dependencies, of_modules.flat_map(|(_, all)| all));
    values.insert(
        "android_dependencies",
        dependencies
            .iter()
            .map(|dependency| match dependency.ends_with(".jar") || dependency.ends_with(".aar") {
                true => format!("    implementation(files(\"{}\"))\n", project.dir.join(dependency).display()),
                false => format!("    implementation(\"{dependency}\")\n"),
            })
            .collect(),
    );
    let signing = config.android.signing.as_ref();
    // The passwords are read during the build and are written nowhere.
    let key = signing.map(|signing| {
        let text = |text: &str| text.replace('\\', "\\\\").replace('"', "\\\"").replace('$', "\\$");
        let keystore = text(&project.dir.join(&signing.keystore).display().to_string());
        format!(
            "    signingConfigs {{\n        create(\"release\") {{\n            storeFile = file(\"{keystore}\")\n            \
             storePassword = System.getenv(\"UXIDE_KEYSTORE_PASSWORD\")\n            keyAlias = \"{}\"\n            \
             keyPassword = System.getenv(\"UXIDE_KEY_PASSWORD\") ?: storePassword\n        }}\n    }}\n\n",
            text(&signing.alias)
        )
    });
    values.insert("android_signing", key.unwrap_or_default());
    // Gradle makes the key for debug builds if this computer has none yet.
    let key = if config.android.test_key { Some("debug") } else { signing.map(|_| "release") };
    let uses_key = key.map(|key| format!("            signingConfig = signingConfigs.getByName(\"{key}\")\n"));
    values.insert("android_release", uses_key.unwrap_or_default());
    let internet = "android.permission.INTERNET".to_string();
    let asked = asked_for(&compiled).filter(|_| is_used("Access.kt"));
    let own: BTreeSet<_> = modules::all()
        .android_permissions
        .iter()
        .filter(|(file, _)| is_used(file))
        .flat_map(|(_, permissions)| permissions.iter().map(String::as_str))
        .chain(asked)
        .filter(|permission| !config.android.permissions.iter().any(|own| own == permission))
        .map(str::to_string)
        .collect();
    values.insert(
        "android_permissions",
        config
            .android
            .internet
            .then_some(&internet)
            .into_iter()
            .chain(config.android.permissions.iter().filter(|permission| **permission != internet))
            .chain(&own)
            .map(|permission| {
                let entry = format!("    <uses-permission android:name=\"{}\" />\n", xml(permission));
                // What it was called before Android 13.
                let before = "    <uses-permission android:name=\"android.permission.READ_EXTERNAL_STORAGE\" android:maxSdkVersion=\"32\" />\n";
                // Otherwise Google Play hides the app from devices without a camera.
                let optional = ["camera", "camera.autofocus"].map(|part| {
                    format!("    <uses-feature android:name=\"android.hardware.{part}\" android:required=\"false\" />\n")
                });
                match permission.as_str() {
                    "android.permission.READ_MEDIA_IMAGES" => entry + before,
                    "android.permission.CAMERA" => entry + &optional.concat(),
                    _ => entry,
                }
            })
            .collect(),
    );
    let orientation = match config.app.orientation {
        Orientation::Any => "",
        Orientation::Portrait => "\n            android:screenOrientation=\"portrait\"",
        Orientation::Landscape => "\n            android:screenOrientation=\"sensorLandscape\"",
    };
    values.insert("android_orientation", orientation.to_string());
    // Lets the user choose one of them for this app in the settings.
    let languages = &config.app.languages;
    let list: String =
        languages.iter().map(|code| format!("    <locale android:name=\"{}\" />\n", xml(code))).collect();
    let list = format!(
        "<locale-config xmlns:android=\"http://schemas.android.com/apk/res/android\">\n{list}</locale-config>\n"
    );
    write_if_changed(&folder.join("app/src/main/res/xml/languages.xml"), list.as_bytes())?;
    let chosen = if languages.is_empty() { "" } else { "\n        android:localeConfig=\"@xml/languages\"" };
    values.insert("android_languages", chosen.to_string());
    let extra = config.android.manifest.trim_end();
    values.insert("android_manifest", if extra.is_empty() { String::new() } else { format!("{extra}\n") });
    // Links that open the app: its own scheme, and its addresses on the web.
    let mut links = String::new();
    if let Some(scheme) = &config.app.scheme {
        links.push_str(&link_filter("", &format!("<data android:scheme=\"{}\" />", xml(scheme))));
    }
    for domain in &config.app.domains {
        links.push_str(&link_filter(
            " android:autoVerify=\"true\"",
            &format!("<data android:scheme=\"https\" android:host=\"{}\" />", xml(domain)),
        ));
    }
    values.insert("android_links", links);
    let entries = modules::all().android_manifest.iter().filter(|(file, _)| is_used(file));
    values.insert("android_modules", entries.map(|(_, entry)| entry.as_str()).collect());
    values.insert("android_icon_background", icons::corner_color(&icon));
    template::write(template::ANDROID, &folder, &values)?;
    let code = folder.join("app/src/main/java/dev/uxide");
    for (name, contents) in &modules::all().android {
        if is_used(name) { write_if_changed(&code.join(name), contents.as_bytes())? } else { remove(&code.join(name))? }
    }
    // Names from before 0.1.2.
    remove(&code.join("Device.kt"))?;
    remove(&code.join("Network.kt"))?;
    // The only one so far is the icon of notifications.
    for (name, contents) in &modules::all().drawables {
        let file = folder.join("app/src/main/res/drawable").join(name);
        if is_used("Shown.kt") { write_if_changed(&file, contents.as_bytes())? } else { remove(&file)? }
    }
    firebase::write(project, &folder, is_used(firebase::MODULE))?;
    write_if_changed(
        &folder.join("local.properties"),
        format!("sdk.dir={}\n", sdk.display().to_string().replace('\\', "\\\\")).as_bytes(),
    )?;

    // Launcher icons for every screen density: the plain icon, and the
    // smaller drawing Android crops into a circle or a rounded square.
    let resources = folder.join("app/src/main/res");
    for (density, scale) in [("mdpi", 1.0), ("hdpi", 1.5), ("xhdpi", 2.0), ("xxhdpi", 3.0), ("xxxhdpi", 4.0)] {
        let folder = resources.join(format!("mipmap-{density}"));
        icons::write(&icon, (48.0 * scale) as u32, &folder.join("ic_launcher.png"))?;
        icons::write_padded(&icon, (108.0 * scale) as u32, 0.62, &folder.join("ic_launcher_foreground.png"))?;
    }

    splash::load(project)?.write_android(&resources)?;

    // Fonts, and a list that says which file is which family and weight.
    let fonts = project.fonts()?;
    let mut index = String::new();
    for font in &fonts {
        write_if_changed(&folder.join("app/src/main/assets/fonts").join(&font.name), &font.contents)?;
        index.push_str(&format!("{}\t{}\t{}\n", font.font.family, font.font.weight, font.name));
    }
    write_if_changed(&folder.join("app/src/main/assets/fonts/index.tsv"), index.as_bytes())?;

    project.copy_assets(&folder.join("app/src/main/assets/app"))?;

    // Kotlin and Java written for the app's own native elements.
    project.copy_native(Platform::Android, &folder.join("app/src/main/java"), &["kt", "java"])?;
    Ok(folder)
}

/// Compiles the app for each architecture into the project's `jniLibs`.
/// Returns whether it worked.
fn compile(project: &Project, tools: &Path, abis: &[Abi], release: bool) -> Result<bool, String> {
    project.require(Platform::Android)?;
    crate::patch::prepare(project, release)?;
    let folder = &project.generated("android");
    for abi in abis {
        ensure_target(abi.triple)?;
        let mut build = Command::new("cargo");
        build
            .current_dir(&project.dir)
            .args(["rustc", "-p", &project.package, "--lib", "--crate-type", "cdylib", "--target", abi.triple])
            .arg("--config")
            .arg(settings::write(project, Build::new(release))?);
        aim(&mut build, project, tools, abi)?;
        if release {
            build.arg("--release");
        }
        // Phones with 32 bits have small pages only.
        if abi.name != ARM32.name {
            build.arg("--").args(elf::LINK_ARGS.iter().flat_map(|flag| ["-C".to_string(), format!("link-arg={flag}")]));
        }
        build.envs(project.build_env());
        if !succeeds(&mut build) {
            return Ok(false);
        }
        let profile = if release { "release" } else { "debug" };
        let library = project.target_dir.join(abi.triple).join(profile).join(format!("lib{}.so", project.lib));
        let packed = packed_library(folder, abi);
        if release {
            keep_symbols(project, abi, &library)?;
        }
        // More than half of it are names, which only a debugger reads.
        let small = library.with_extension("small.so");
        output(Command::new(tools.join("llvm-strip")).arg("--strip-all").arg("-o").arg(&small).arg(&library))?;
        pack(&packed, &small, &[])?;
    }
    Ok(true)
}

/// Puts the app's library into the project, with those it needs beside it, and
/// takes away what is left of another kind of build.
fn pack(packed: &Path, library: &Path, others: &[PathBuf]) -> Result<(), String> {
    let folder = packed.parent().ok_or("the library has no folder")?.to_path_buf();
    let mut wanted = vec![(packed.to_path_buf(), library)];
    wanted.extend(others.iter().map(|other| (folder.join(other.file_name().unwrap_or_default()), other.as_path())));
    for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
        if !wanted.iter().any(|(path, _)| *path == entry.path()) {
            std::fs::remove_file(entry.path()).map_err(|error| error.to_string())?;
        }
    }
    for (path, source) in wanted {
        let contents =
            std::fs::read(source).map_err(|error| format!("could not read {}: {error}", source.display()))?;
        write_if_changed(&path, &contents)?;
    }
    Ok(())
}

/// Compiles the app's code as a library that shares the framework and the
/// standard library with every other version of it. Returns it with the ones it
/// needs, or `None` if the code has a mistake.
fn compile_hot(project: &Project, tools: &Path, is_first: bool) -> Result<Option<(PathBuf, Vec<PathBuf>)>, String> {
    project.require(Platform::Android)?;
    let abi = local_abi();
    ensure_target(abi.triple)?;
    let flags = elf::LINK_ARGS.iter().map(|flag| format!(" -C link-arg={flag}")).collect::<String>();
    let hot = Hot {
        project,
        target: abi.triple,
        prepare: &|command| {
            command.env("RUSTFLAGS", format!("-C prefer-dynamic{flags}"));
            aim(command, project, tools, &abi)
        },
        link: &[],
        name: "-Wl,-soname,",
        ending: "so",
    };
    let Some(whole) = hot.compile(is_first)? else { return Ok(None) };
    let built = hot.built();
    // Without the names of functions it is a small part of the size, and it goes to the device each time.
    let library = built.join(format!("lib{}.small.so", project.lib));
    output(Command::new(tools.join("llvm-strip")).arg("--strip-all").arg("-o").arg(&library).arg(whole))?;
    let sysroot = output(Command::new("rustc").current_dir(&project.dir).args(["--print", "sysroot"]))?;
    let standard = Path::new(sysroot.trim()).join("lib/rustlib").join(abi.triple).join("lib");
    let mut needed = Vec::new();
    // They are in the app from the first time on, and looking for them takes a while.
    let mut waiting = if is_first { vec![library.clone()] } else { Vec::new() };
    while let Some(next) = waiting.pop() {
        let names = output(Command::new(tools.join("llvm-readelf")).arg("--needed-libs").arg(&next))?;
        for name in names.lines().map(str::trim).filter(|name| name.ends_with(".so")) {
            // The others belong to the system.
            let found = [&standard, &built].into_iter().find_map(|folder| newest(folder, name));
            if let Some(path) = found
                && !needed.contains(&path)
            {
                waiting.push(path.clone());
                needed.push(path);
            }
        }
    }
    Ok(Some((library, needed)))
}

/// The newest file with this name in a folder or below it.
fn newest(folder: &Path, name: &str) -> Option<PathBuf> {
    let mut waiting = vec![folder.to_path_buf()];
    let mut found: Vec<PathBuf> = Vec::new();
    while let Some(folder) = waiting.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => waiting.push(entry.path()),
                Ok(_) if entry.file_name() == name => found.push(entry.path()),
                _ => {}
            }
        }
    }
    found.into_iter().max_by_key(|path| path.metadata().and_then(|about| about.modified()).ok())
}

/// Keeps the library with the names and lines of the code, for crash reports.
fn keep_symbols(project: &Project, abi: &Abi, library: &Path) -> Result<(), String> {
    let app = &project.config.app;
    let kept = project.symbols(&app.version, app.build.into()).join("android").join(format!("{}.so", abi.name));
    let contents = std::fs::read(library).map_err(|error| format!("could not read {}: {error}", library.display()))?;
    write_if_changed(&kept, &contents)
}

fn gradle(folder: &Path, sdk: &Path, task: &str) -> bool {
    succeeds(
        Command::new(folder.join("gradlew"))
            .current_dir(folder)
            .args([task, "--console=plain"])
            .args((!VERBOSE.load(Ordering::Relaxed)).then_some("--quiet"))
            .env("ANDROID_HOME", sdk),
    )
}

/// The serials in the output of `adb devices` that are ready to use.
fn ready_devices(listing: &str) -> Vec<String> {
    let ready = |line: &str| {
        let mut parts = line.split_whitespace();
        match (parts.next(), parts.next()) {
            (Some(serial), Some("device")) => Some(serial.to_string()),
            _ => None,
        }
    };
    listing.lines().skip(1).filter_map(ready).collect()
}

/// The device to use: the one asked for, else the only one. It does not
/// choose between several, because one may be a phone with the released app.
fn pick_device(ready: &[String], wanted: Option<&str>) -> Result<Option<String>, String> {
    let list = || ready.iter().map(|serial| format!("\n  {serial}")).collect::<String>();
    match (wanted, ready) {
        (Some(wanted), _) if ready.iter().any(|serial| serial == wanted) => Ok(Some(wanted.to_string())),
        (Some(wanted), []) => Err(format!("`{wanted}` is not connected, and nothing else is")),
        (Some(wanted), _) => Err(format!("`{wanted}` is not connected. Connected:{}", list())),
        (None, []) => Ok(None),
        (None, [only]) => Ok(Some(only.clone())),
        (None, _) => Err(format!("several devices are connected, choose one with `--device <serial>`:{}", list())),
    }
}

/// Whether there is something to run on: a device or an emulator.
pub fn has_device(sdk: &Path) -> bool {
    let is_connected = !ready_devices(&output(adb(sdk).arg("devices")).unwrap_or_default()).is_empty();
    let emulators = || output(Command::new(sdk.join("emulator/emulator")).arg("-list-avds")).unwrap_or_default();
    is_connected || !emulators().trim().is_empty()
}

/// The serial of a device that is ready, starting an emulator if none is.
fn device(sdk: &Path, wanted: Option<&str>) -> Result<String, String> {
    let ready = || ready_devices(&output(adb(sdk).arg("devices")).unwrap_or_default());
    if let Some(serial) = pick_device(&ready(), wanted)? {
        return Ok(serial);
    }

    let emulator = sdk.join("emulator/emulator");
    let virtual_devices = output(Command::new(&emulator).arg("-list-avds")).unwrap_or_default();
    let name = virtual_devices
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.contains(' '))
        .ok_or("no Android device is connected and no emulator exists. Create one in Android Studio's Device Manager.")?
        .to_string();
    println!("Starting the emulator {name}…");
    Command::new(&emulator)
        .args(["-avd", &name])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("could not start the emulator: {error}"))?;

    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(240) {
        std::thread::sleep(Duration::from_secs(2));
        if let Some(serial) = ready().into_iter().next() {
            let booted =
                output(adb(sdk).args(["-s", &serial, "shell", "getprop", "sys.boot_completed"])).unwrap_or_default();
            if booted.trim() == "1" {
                return Ok(serial);
            }
        }
    }
    Err("the emulator did not finish starting in four minutes".to_string())
}

/// A device, with the tools to reach it and to build for it.
pub struct Target {
    sdk: PathBuf,
    tools: PathBuf,
    pub serial: String,
}

impl Target {
    pub fn find(wanted: Option<&str>) -> Result<Target, String> {
        let sdk = sdk()?;
        let tools = ndk_tools(&sdk)?;
        let serial = device(&sdk, wanted)?;
        Ok(Target { sdk, tools, serial })
    }

    /// `adb` for this device.
    pub fn adb(&self) -> Command {
        let mut adb = adb(&self.sdk);
        adb.args(["-s", &self.serial]);
        adb
    }

    /// Builds the app and installs it. Returns whether it worked.
    pub fn install(&self, project: &Project) -> Result<bool, String> {
        let abis = [local_abi()];
        if !compile(project, &self.tools, &abis, false)? {
            return Ok(false);
        }
        self.package(project, false)
    }

    /// Packs what was compiled into an app and installs it.
    fn package(&self, project: &Project, hot: bool) -> Result<bool, String> {
        let folder = generate(project, &self.sdk, &[local_abi()], hot)?;
        if !gradle(&folder, &self.sdk, ":app:assembleDebug") {
            return Ok(false);
        }
        let package = folder.join("app/build/outputs/apk/debug/app-debug.apk");
        // Android 17 opens an app again that was replaced while it was in front, at
        // the same time as `launch` and without its `--env`.
        let _ = output(self.adb().args(["shell", "am", "force-stop", project.config.android_id()]));
        output(self.adb().args(["install", "-r"]).arg(&package))?;
        Ok(true)
    }

    /// Builds the app so that its code can be replaced while it runs, installs it
    /// and launches it. Returns whether it worked.
    fn start_hot(&self, project: &Project) -> Result<bool, String> {
        let Some((library, needed)) = compile_hot(project, &self.tools, true)? else { return Ok(false) };
        pack(&packed_library(&project.generated("android"), &local_abi()), &library, &needed)?;
        if !self.package(project, true)? {
            return Ok(false);
        }
        let id = project.config.android_id();
        // What an earlier `--hot` has left there.
        let _ = output(self.adb().args(["shell", "run-as", id, "rm", "-rf", "files/uxide-hot"]));
        self.launch(id, &project.env()).map(|()| true)
    }

    /// Hands new code to the running app. Returns whether it worked.
    fn reload(&self, project: &Project, generation: usize) -> Result<bool, String> {
        let Some((library, _)) = compile_hot(project, &self.tools, false)? else { return Ok(false) };
        let id = project.config.android_id();
        let on_the_way = format!("/data/local/tmp/uxide-{id}.so");
        output(self.adb().args(["push"]).arg(&library).arg(&on_the_way))?;
        // An app may load code only from its own folder, and only what it cannot
        // change. The loader knows a library by its path, so each has its own.
        let place = format!("files/uxide-hot/{generation}.so");
        let copy = format!("mkdir -p files/uxide-hot && cp {on_the_way} {place} && chmod 500 {place}");
        output(self.adb().args(["shell", "run-as", id, "sh", "-c", &format!("'{copy}'")]))?;
        let _ = output(self.adb().args(["shell", "rm", &on_the_way]));
        let code = format!("uxide-hot/{generation}.so");
        let activity = format!("{id}/dev.uxide.host.MainActivity");
        output(self.adb().args(["shell", "am", "start", "-n", &activity, "--es", "uxide.hot", &code])).map(|_| true)
    }

    /// Starts the installed app, replacing a running copy.
    pub fn launch(&self, id: &str, env: &BTreeMap<String, String>) -> Result<(), String> {
        // Fails before Android 17, which does not know this permission.
        let _ = output(self.adb().args(["shell", "pm", "grant", id, "android.permission.ACCESS_LOCAL_NETWORK"]));
        let _ = output(self.adb().args(["shell", "am", "force-stop", id]));
        if let Some(port) = INSPECT.get() {
            // The port of the device leads to this computer.
            output(self.adb().args(["reverse", &format!("tcp:{port}"), &format!("tcp:{port}")]))?;
        }
        // So does that of a server on this computer: an address with `localhost` works everywhere.
        for port in crate::server::ports(env) {
            let _ = output(self.adb().args(["reverse", &format!("tcp:{port}"), &format!("tcp:{port}")]));
        }
        let mut start = self.adb();
        start.args(["shell", "am", "start", "-n", &format!("{id}/dev.uxide.host.MainActivity")]);
        if !env.is_empty() {
            // A shell on the device reads this once more.
            let values = serde_json::json!(env).to_string().replace('\'', r"'\''");
            start.args(["--es", "uxide.env", &format!("'{values}'")]);
        }
        output(&mut start).map(|_| ())
    }
}

fn build_and_launch(project: &Project, target: &Target) {
    let started = Instant::now();
    println!("Building…");
    let result = target.install(project).and_then(|built| {
        if built {
            target.launch(project.config.android_id(), &project.env())?;
        }
        Ok(built)
    });
    match result {
        Ok(true) => println!("Running ({:.1} s).", started.elapsed().as_secs_f32()),
        Ok(false) => println!("Build failed (see above)."),
        Err(error) => println!("error: {error}"),
    }
}

/// `uxide run android`: build, install, launch; with `watch`, again after every change.
pub fn run(wanted: Option<&str>, watch: bool) -> Result<(), String> {
    let mut project = Project::find()?;
    let target = Target::find(wanted)?;
    println!("Device: {}", target.serial);
    let mut seen = snapshot(&project.workspace_root);
    build_and_launch(&project, &target);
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
        match Project::find() {
            Ok(fresh) => project = fresh,
            Err(error) => {
                println!("error: {error}");
                continue;
            }
        }
        build_and_launch(&project, &target);
    }
}

/// `uxide run android --hot`: loads changes of the app's code into the running app.
pub fn run_hot(wanted: Option<&str>) -> Result<(), String> {
    let mut project = Project::find()?.without_packages();
    let target = Target::find(wanted)?;
    println!("Device: {}", target.serial);
    let start = |project: &Project| {
        println!("Building…");
        let started = Instant::now();
        match target.start_hot(project) {
            Ok(true) => {
                println!("Running ({:.1} s).", started.elapsed().as_secs_f32());
                return true;
            }
            Ok(false) => println!("Build failed (see above)."),
            Err(error) => println!("error: {error}"),
        }
        false
    };
    let mut seen = snapshot(&project.workspace_root);
    let mut is_running = start(&project);
    println!("Hot reload is on. Edit the app's `src/`. Press Ctrl-C to stop.");
    let mut generation = 0;
    loop {
        let changed = wait_for_change(&project.workspace_root, &mut seen);
        let name = changed.as_ref().map_or("a file".to_string(), |path| relative(path, &project.workspace_root));
        println!("\nChanged: {name}");
        // Only the app's own code can be swapped; anything else needs a restart.
        let is_app_code = changed.as_ref().is_some_and(|path| project.is_app_code(path));
        if is_running && is_app_code {
            let started = Instant::now();
            generation += 1;
            match target.reload(&project, generation) {
                Ok(true) => println!("Reloaded ({:.1} s).", started.elapsed().as_secs_f32()),
                Ok(false) => println!("Could not reload: the build failed (see above). Waiting for the next change."),
                Err(error) => println!("Could not reload: {error}. Waiting for the next change."),
            }
            continue;
        }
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
        is_running = start(&project);
    }
}

/// Every phone, and the emulators on Intel computers.
const RELEASE_ABIS: [Abi; 3] = [ARM64, ARM32, X86_64];

/// Where a signed bundle is after a build.
pub fn bundle(project: &Project) -> PathBuf {
    project.generated("android").join("app/build/outputs/bundle/release/app-release.aab")
}

/// Checks the key before anything is compiled.
fn check_signing(project: &Project) -> Result<(), String> {
    let Some(signing) = &project.config.android.signing else {
        return Ok(());
    };
    let keystore = project.dir.join(&signing.keystore);
    if !keystore.is_file() {
        return Err(format!("the keystore {} is not there", keystore.display()));
    }
    if std::env::var_os("UXIDE_KEYSTORE_PASSWORD").is_none() {
        return Err("the password of the keystore is not known: set UXIDE_KEYSTORE_PASSWORD".to_string());
    }
    Ok(())
}

/// `uxide build android`: an optimized build for every phone architecture, as an
/// APK, or as the bundle that Google Play wants. With `test_key` an APK for trying it on a phone.
pub fn build(as_bundle: bool, test_key: bool, architectures: Option<&str>) -> Result<(), String> {
    if as_bundle && architectures.is_some() {
        return Err(
            "`--arch` is for an APK: out of a bundle, Google Play gives every phone only its own part".to_string()
        );
    }
    let abis = architectures.map_or(Ok(RELEASE_ABIS.to_vec()), read_abis)?;
    if as_bundle && test_key {
        return Err("`--test-key` is for an APK that you try on a phone, and `--bundle` for Google Play".to_string());
    }
    let mut project = Project::find()?;
    let signing = &mut project.config.android.signing;
    if test_key {
        *signing = None;
        project.config.android.test_key = true;
    } else {
        let read = |name: &str| std::env::var(name).ok();
        *signing = Signing::choose(signing.as_ref(), read("UXIDE_KEYSTORE"), read("UXIDE_KEY_ALIAS"))?;
    }
    let is_signed = project.config.android.signing.is_some();
    check_signing(&project)?;
    if as_bundle && !is_signed {
        return Err("Google Play takes only signed bundles: name your key under [android.signing] in uxide.toml, \
                    see https://docs.uxide.dev/guide/ship.html#android"
            .to_string());
    }
    let sdk = sdk()?;
    let tools = ndk_tools(&sdk)?;
    println!("Building for Android (release)…");
    if !compile(&project, &tools, &abis, true)? {
        return Err("the build failed".to_string());
    }
    let folder = generate(&project, &sdk, &abis, false)?;
    if !gradle(&folder, &sdk, if as_bundle { ":app:bundleRelease" } else { ":app:assembleRelease" }) {
        return Err("the build failed".to_string());
    }
    let used = used_modules(&compiled(&folder, &abis), false);
    crate::patch::released(&project, Platform::Android, used.iter().map(|(name, _)| name.clone()).collect())?;
    if let Some(names) = modules::left_out(&modules::all().android, &used) {
        println!("Not used by the app, so not in it: {names}");
    }
    check_pages(&folder)?;
    if as_bundle {
        // For `uxide submit`, which must not send an old one.
        write_if_changed(&bundle(&project).with_extension("build"), project.config.app.build.to_string().as_bytes())?;
        let app = bundle(&project);
        println!("Built and signed {} ({})", app.display(), clean::readable(clean::size(&app)));
        println!("`uxide submit android` uploads it to Google Play.");
        return Ok(());
    }
    let outputs = folder.join("app/build/outputs/apk/release");
    if test_key {
        // The name says what it is, so that nobody publishes it by mistake.
        let app = outputs.join("app-release-test.apk");
        std::fs::rename(outputs.join("app-release.apk"), &app)
            .map_err(|error| format!("{}: {error}", app.display()))?;
        println!("Built {} ({})", app.display(), clean::readable(clean::size(&app)));
        println!("Signed with the debug key of this computer: for trying it on a phone, not for publishing.");
        println!(
            "A phone that has the app with another key refuses it. Do not remove that app to get around this: its"
        );
        println!("data goes with it. Another `id` puts both beside each other, see");
        println!("https://docs.uxide.dev/guide/ship.html#try-a-release-build-on-a-phone");
        return Ok(());
    }
    let name = if is_signed { "app-release.apk" } else { "app-release-unsigned.apk" };
    let app = outputs.join(name);
    println!("Built {} ({})", app.display(), clean::readable(clean::size(&app)));
    if !is_signed {
        println!("It is not signed, so no phone installs it.");
        println!("To try it on a phone: `uxide build android --test-key`");
        println!(
            "To publish it: name your key under [android.signing] in uxide.toml, see \
             https://docs.uxide.dev/guide/ship.html#android"
        );
    }
    println!("For Google Play make a bundle: `uxide build android --bundle`.");
    Ok(())
}

/// Looks at every library in the app, also those of its Gradle dependencies:
/// Google Play refuses an app if one of them does not work with pages of 16 KB.
fn check_pages(folder: &Path) -> Result<(), String> {
    let mut waiting = vec![folder.join("app/build/intermediates/merged_native_libs/release")];
    while let Some(folder) = waiting.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                waiting.push(path);
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let library =
                std::fs::read(&path).map_err(|error| format!("could not read {}: {error}", path.display()))?;
            match elf::problem(&library) {
                Some(problem) if name == "libuxideapp.so" => {
                    return Err(format!(
                        "the app's code would not start on phones with memory pages of 16 KB, because {problem}. Does \
                         your Cargo configuration set `max-page-size`?"
                    ));
                }
                // From somebody else: only a newer version of it helps.
                Some(problem) => println!(
                    "{name} does not work on phones with memory pages of 16 KB, because {problem}. Google Play refuses \
                     updates like that from February 2027. It comes from one of your Gradle dependencies: look for a \
                     newer version."
                ),
                None => {}
            }
        }
    }
    Ok(())
}

/// `uxide open android`: the generated project in Android Studio.
pub fn open() -> Result<(), String> {
    let project = Project::find()?;
    let sdk = sdk()?;
    // With the code for every phone, since a release may be made from there.
    if !compile(&project, &ndk_tools(&sdk)?, &RELEASE_ABIS, true)? {
        return Err("the build failed".to_string());
    }
    let folder = generate(&project, &sdk, &RELEASE_ABIS, false)?;
    let used = used_modules(&compiled(&folder, &RELEASE_ABIS), false);
    crate::patch::released(&project, Platform::Android, used.iter().map(|(name, _)| name.clone()).collect())?;
    println!("Opening {}", folder.display());
    println!("This project is regenerated from uxide.toml: keep lasting changes there.");
    output(Command::new("open").args(["-a", "Android Studio"]).arg(&folder)).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::{pick_device, read_abis, ready_devices};

    const LISTING: &str = "List of devices attached\nR5CT\tdevice\nemulator-5554\tdevice\nZX1\tunauthorized\n\n";

    #[test]
    fn architectures_have_the_names_of_android_and_those_of_rust() {
        let names = |text| read_abis(text).map(|abis| abis.iter().map(|abi| abi.name).collect::<Vec<_>>());
        assert_eq!(names("arm64-v8a"), Ok(vec!["arm64-v8a"]));
        assert_eq!(names("aarch64, armv7"), Ok(vec!["arm64-v8a", "armeabi-v7a"]));
        assert_eq!(names("all").map(|all| all.len()), Ok(3));
        assert!(names("mips").is_err_and(|error| error.contains("x86_64")));
    }

    #[test]
    fn a_device_is_never_chosen_from_several() {
        let ready = ready_devices(LISTING);
        assert_eq!(ready, ["R5CT", "emulator-5554"]);
        assert!(pick_device(&ready, None).is_err_and(|error| error.contains("emulator-5554")));
        assert_eq!(pick_device(&ready, Some("emulator-5554")), Ok(Some("emulator-5554".to_string())));
        assert!(pick_device(&ready, Some("ZX1")).is_err());
        assert_eq!(pick_device(&ready[..1], None), Ok(Some("R5CT".to_string())));
        assert_eq!(pick_device(&[], None), Ok(None));
    }
}
