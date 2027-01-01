//! `uxide run --preview`: the app in another app that is on the phone already, from a QR code,
//! without Xcode and without the Android SDK. And `uxide preview install`, which puts that
//! other app on a phone.

use std::io::Read;
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde_json::json;

use crate::project::Project;
#[cfg(test)]
use crate::template::modules;
use crate::util::{output, relative, snapshot, wait_for_change, write_if_changed};
use crate::{android, ios, patch, web};

/// How long a phone waits for an answer about new code. Then it asks again, so that a
/// connection which has broken is noticed.
const PATIENCE: Duration = Duration::from_secs(25);

/// What a phone can have now.
#[derive(Default)]
struct Served {
    /// Counts the versions of the code.
    version: usize,
    about: Vec<u8>,
    package: Arc<Vec<u8>>,
}

struct Desk {
    /// The first part of every address. It is random, so that others in the network do not
    /// find the app by trying. Whoever sees the terminal may have it.
    start: String,
    served: Mutex<Served>,
    has_changed: Condvar,
    assets: Mutex<Option<PathBuf>>,
}

/// `uxide run --preview`: serves the app as a package, and new code after every change.
pub fn run(port: Option<u16>) -> Result<(), String> {
    let mut project = Project::find()?;
    let own = web::own_address().ok_or("this computer is in no network, so a phone cannot reach it")?;
    let start = start(&project)?;
    let (listener, port) = listen(port)?;
    let place = format!("http://{own}:{port}/{start}/");
    let mut seen = snapshot(&project.workspace_root);
    let desk = Arc::new(Desk {
        start,
        served: Mutex::default(),
        has_changed: Condvar::new(),
        assets: Mutex::new(assets(&project)),
    });
    build(&project, &desk, &place);
    let table = desk.clone();
    std::thread::spawn(move || {
        for connection in listener.incoming().flatten() {
            let desk = table.clone();
            std::thread::spawn(move || serve(connection, &desk));
        }
    });
    println!("Scan this with the app Uxide Preview, on a phone in the same network:");
    for line in crate::qr::lines(&place).unwrap_or_default() {
        println!("{line}");
    }
    println!("{place}");
    println!("No Uxide Preview on your phone yet? `uxide preview install ios` or `android` puts it there.");
    println!("Changes load by themselves. Press Ctrl-C to stop.");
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
        *desk.assets.lock().unwrap_or_else(PoisonError::into_inner) = assets(&project);
        build(&project, &desk, &place);
    }
}

fn assets(project: &Project) -> Option<PathBuf> {
    project.config.app.assets.as_ref().map(|folder| project.dir.join(folder))
}

/// The same for as long as the project stays, so that a phone finds it again.
fn start(project: &Project) -> Result<String, String> {
    use std::hash::{BuildHasher, RandomState};
    let file = project.generated("preview").join("address");
    if let Ok(known) = std::fs::read_to_string(&file)
        && known.len() == 16
    {
        return Ok(known);
    }
    // The standard library asks the system for the seed.
    let start = format!("{:016x}", RandomState::new().hash_one(std::process::id()));
    write_if_changed(&file, start.as_bytes())?;
    Ok(start)
}

/// The usual port, or the next free one.
fn listen(wanted: Option<u16>) -> Result<(TcpListener, u16), String> {
    if let Some(port) = wanted {
        let listener = TcpListener::bind(("0.0.0.0", port));
        return listener
            .map(|listener| (listener, port))
            .map_err(|error| format!("could not listen on port {port}: {error}"));
    }
    (4747..4797)
        .find_map(|port| TcpListener::bind(("0.0.0.0", port)).ok().map(|listener| (listener, port)))
        .ok_or("no port between 4747 and 4796 is free: name one with `--port`".to_string())
}

fn build(project: &Project, desk: &Desk, place: &str) {
    println!("Building…");
    let started = Instant::now();
    match patch::build_whole(project) {
        Ok(Some(package)) => {
            let size = package.len() as f64 / 1e6;
            let mut served = desk.served.lock().unwrap_or_else(PoisonError::into_inner);
            served.version += 1;
            served.about = about(project, place, served.version).into_bytes();
            served.package = Arc::new(package);
            drop(served);
            desk.has_changed.notify_all();
            println!("Built ({:.1} s, {size:.1} MB).", started.elapsed().as_secs_f32());
        }
        Ok(None) => println!("Build failed (see above)."),
        Err(error) => println!("error: {error}"),
    }
}

/// What the app on the phone has to know before it loads the package.
fn about(project: &Project, place: &str, version: usize) -> String {
    let app = &project.config.app;
    json!({
        "version": version,
        "uxide": env!("CARGO_PKG_VERSION"),
        "app": {
            "name": app.name,
            "id": app.id,
            "version": app.version,
            "build": app.build,
            "variant": project.variant,
            "assets": format!("{place}assets/"),
            "env": web::env_for_a_phone(project),
        },
    })
    .to_string()
}

/// What an address asks for.
#[derive(Debug, PartialEq)]
enum Asked<'a> {
    Page,
    About,
    Package,
    /// An answer as soon as there is another version than this one.
    Changed(usize),
    Asset(&'a str),
    Nothing,
}

fn read<'a>(path: &'a str, start: &str) -> Asked<'a> {
    let Some(rest) = path.strip_prefix('/').and_then(|path| path.strip_prefix(start)) else { return Asked::Nothing };
    let (rest, query) = rest.split_once('?').unwrap_or((rest, ""));
    match rest {
        "" | "/" => Asked::Page,
        "/app.json" => Asked::About,
        "/app.wasm" => Asked::Package,
        "/changed" => Asked::Changed(query.strip_prefix("after=").and_then(|seen| seen.parse().ok()).unwrap_or(0)),
        _ => rest.strip_prefix("/assets/").map_or(Asked::Nothing, Asked::Asset),
    }
}

const PAGE: &str = "<!doctype html><meta name=viewport content='width=device-width'><title>Uxide Preview</title>\
<body style='font:17px system-ui;margin:2rem;max-width:32rem'><h1>Almost</h1>\
<p>This code is for the app <b>Uxide Preview</b>. Open it and scan the code there.</p>\
<p>It is not on this phone yet? <code>uxide preview install ios</code> or <code>uxide preview install android</code> \
puts it there, from the computer that shows the code.</p>";

fn serve(mut connection: TcpStream, desk: &Desk) {
    let mut request = [0_u8; 4096];
    let _ = connection.set_read_timeout(Some(Duration::from_secs(10)));
    let Ok(length) = connection.read(&mut request) else { return };
    let request = String::from_utf8_lossy(&request[..length]).into_owned();
    let path = request.split_whitespace().nth(1).unwrap_or("/");
    let served = || desk.served.lock().unwrap_or_else(PoisonError::into_inner);
    let (json, bytes) = ("application/json", "application/octet-stream");
    match read(path, &desk.start) {
        Asked::Page => web::answer(&mut connection, "200 OK", "text/html; charset=utf-8", PAGE.as_bytes()),
        Asked::About => {
            let about = served().about.clone();
            // The first build may have failed, or not be done.
            let status = if about.is_empty() { "503 Service Unavailable" } else { "200 OK" };
            web::answer(&mut connection, status, json, &about);
        }
        Asked::Package => {
            let package = served().package.clone();
            web::answer(&mut connection, "200 OK", "application/wasm", &package);
        }
        Asked::Changed(seen) => {
            let is_same = |served: &mut Served| served.version == seen;
            let waited = desk.has_changed.wait_timeout_while(served(), PATIENCE, is_same);
            let version = waited.unwrap_or_else(PoisonError::into_inner).0.version;
            web::answer(&mut connection, "200 OK", json, version.to_string().as_bytes());
        }
        Asked::Asset(name) => {
            let name = web::decode(name);
            let folder = desk.assets.lock().unwrap_or_else(PoisonError::into_inner).clone();
            let found =
                folder.filter(|_| web::is_inside(&name)).and_then(|folder| std::fs::read(folder.join(name)).ok());
            match found {
                Some(body) => web::answer(&mut connection, "200 OK", bytes, &body),
                None => web::answer(&mut connection, "404 Not Found", "text/plain", b"Not found"),
            }
        }
        Asked::Nothing => web::answer(&mut connection, "404 Not Found", "text/plain", b"Not found"),
    }
}

/// The app that shows others, as it is in this command.
const APP: &[(&str, &str)] = &[
    ("uxide.toml", include_str!("../templates/preview/uxide.toml")),
    ("src/lib.rs", include_str!("../templates/preview/src/lib.rs")),
    ("src/modules.txt", include_str!("../templates/preview/src/modules.txt")),
    ("ios/Handle.swift", include_str!("../templates/preview/ios/Handle.swift")),
    ("android/modules/Handle.kt", include_str!("../templates/preview/android/modules/Handle.kt")),
];

/// Where the app is generated and built, once for every version of Uxide.
fn folder() -> Result<PathBuf, String> {
    let cache = std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from).filter(|path| path.is_absolute());
    let home = || std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from);
    let cache = cache.or_else(|| Some(home()?.join(".cache"))).ok_or("there is no home folder")?;
    Ok(cache.join("uxide").join(format!("preview-{}", env!("CARGO_PKG_VERSION"))))
}

/// `uxide preview install ios|android`.
pub fn install(platform: &str, device: Option<&str>) -> Result<(), String> {
    let folder = folder()?;
    // An app on a real iPhone is signed by somebody: the one who has the project here.
    let team = Project::find().ok().and_then(|project| project.config.ios.team);
    for (name, contents) in APP {
        let mut contents = (*contents).to_string();
        if *name == "uxide.toml"
            && let Some(team) = &team
        {
            contents = contents.replacen("[ios]\n", &format!("[ios]\nteam = {team:?}\n"), 1);
        }
        write_if_changed(&folder.join(name), contents.as_bytes())?;
    }
    write_if_changed(&folder.join("Cargo.toml"), manifest(&crate::new::dependency(&["preview"])).as_bytes())?;
    std::env::set_current_dir(&folder).map_err(|error| format!("could not open {}: {error}", folder.display()))?;
    println!("Uxide Preview has every module of Uxide, so the first build takes some minutes.");
    match platform {
        "android" => android::run(device, false),
        "ios" => match iphone().filter(|_| device.is_none()) {
            Some(phone) => on_an_iphone(&phone, team.is_some()),
            None => {
                if device.is_none() {
                    println!("No iPhone is connected, so it goes into a simulator.");
                }
                ios::run(device, false)
            }
        },
        other => Err(format!("Uxide Preview is for `ios` and `android`, not for `{other}`")),
    }
}

/// `serde` is what the app reads the description of a project with.
fn manifest(uxide: &str) -> String {
    format!(
        "[package]\nname = \"uxide-preview\"\nversion = \"0.1.0\"\nedition = \"2024\"\npublish = false\n\n[dependencies]\n\
         uxide = {uxide}\nserde = {{ version = \"1\", features = [\"derive\"] }}\n\n[workspace]\n\n\
         # The interpreter is slow without.\n[profile.dev]\nopt-level = 1\n[profile.dev.package.\"*\"]\nopt-level = 3\n"
    )
}

/// The id of an iPhone that is connected to this Mac.
fn iphone() -> Option<String> {
    let file = std::env::temp_dir().join(format!("uxide-devices-{}.json", std::process::id()));
    output(Command::new("xcrun").args(["devicectl", "list", "devices", "--quiet", "--json-output"]).arg(&file)).ok()?;
    let text = std::fs::read_to_string(&file).ok()?;
    connected(&serde_json::from_str(&text).ok()?)
}

fn connected(devices: &serde_json::Value) -> Option<String> {
    let all = devices["result"]["devices"].as_array()?;
    let is_here = |device: &&serde_json::Value| {
        device["hardwareProperties"]["platform"] == "iOS"
            && device["connectionProperties"]["pairingState"] == "paired"
            && device["connectionProperties"]["tunnelState"] != "unavailable"
    };
    Some(all.iter().find(is_here)?["identifier"].as_str()?.to_string())
}

fn on_an_iphone(phone: &str, has_team: bool) -> Result<(), String> {
    if !has_team {
        return Err("an app on an iPhone has to be signed: set `team` under [ios] in the uxide.toml of your app, and \
                    run this in its folder"
            .to_string());
    }
    let app = ios::optimized(&Project::find()?, false)?;
    println!("Installing…");
    output(Command::new("xcrun").args(["devicectl", "device", "install", "app", "--device", phone]).arg(&app))?;
    println!("Uxide Preview is on the iPhone.");
    Ok(())
}

/// The names of all native modules that the app takes along. Named in its code, they are
/// like modules that it calls.
#[cfg(test)]
fn all_modules() -> String {
    let all = modules::all();
    let needs_an_account = |file: &str| all.ios_entitlements.iter().any(|(own, _)| own == file);
    // Tests, the inspector and patches are about the app around them.
    let is_own = |name: &&str| {
        ![
            "Testing",
            "Inspecting",
            "Patches",
            "Push",
            "Waking",
            "Ringing",
            "CallSound",
            "CameraVideo",
            "ScreenVideo",
            "VideoFrames",
            "AccessTracking",
            "AppleSignIn",
        ]
        .iter()
        .any(|own| name.ends_with(own))
    };
    let names = |sources: &'static [modules::Source]| {
        sources.iter().filter(|(file, _)| !needs_an_account(file)).flat_map(modules::needed_by)
    };
    let mut names: Vec<&str> = names(&all.ios).chain(names(&all.android)).filter(is_own).collect();
    names.extend(all.asked_on_android.iter().map(String::as_str));
    names.sort_unstable();
    names.dedup();
    names.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn root() -> &'static Path {
        Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
    }

    #[test]
    fn the_preview_app_names_every_module_that_needs_no_account() {
        modules::load(root()).expect("the modules are in this repository");
        let file = root().join("crates/uxide-cli/templates/preview/src/modules.txt");
        let now = all_modules();
        if std::env::var_os("UXIDE_WRITE").is_some() {
            std::fs::write(&file, &now).expect("the folder is there");
        }
        let written = std::fs::read_to_string(&file).unwrap_or_default();
        assert_eq!(written, now, "run this test once with UXIDE_WRITE=1");
    }

    #[test]
    fn only_who_knows_the_address_gets_an_answer() {
        assert_eq!(read("/abc/", "abc"), Asked::Page);
        assert_eq!(read("/abc/app.wasm?2", "abc"), Asked::Package);
        assert_eq!(read("/abc/changed?after=3", "abc"), Asked::Changed(3));
        assert_eq!(read("/abc/assets/a%20b.png", "abc"), Asked::Asset("a%20b.png"));
        for path in ["/", "/app.wasm", "/abd/app.wasm", "/abcd/app.wasm", "/abc/secret", "abc/"] {
            assert_eq!(read(path, "abc"), Asked::Nothing, "{path}");
        }
    }

    #[test]
    fn an_iphone_counts_only_when_it_is_connected() {
        let device = |platform: &str, state: &str| {
            json!({
                "identifier": format!("{platform}-{state}"),
                "hardwareProperties": { "platform": platform },
                "connectionProperties": { "pairingState": "paired", "tunnelState": state },
            })
        };
        let list = |devices: &[serde_json::Value]| json!({ "result": { "devices": devices } });
        assert_eq!(connected(&list(&[device("iOS", "unavailable"), device("watchOS", "connected")])), None);
        assert_eq!(
            connected(&list(&[device("iOS", "unavailable"), device("iOS", "disconnected")])).as_deref(),
            Some("iOS-disconnected")
        );
    }

    #[test]
    fn the_app_is_a_valid_project() {
        for (name, contents) in APP {
            assert!(!contents.is_empty(), "{name}");
        }
        let manifest: toml::Table = manifest("\"0.5\"").parse().expect("it is TOML");
        assert_eq!(manifest["package"]["name"].as_str(), Some("uxide-preview"));
        assert!(APP[0].1.contains("[ios]\n"), "the team of the user goes there");
    }
}
