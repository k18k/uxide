//! `uxide test`: runs the tests of an app on its real views.
//!
//! The app is built with its tests in it, under an id of its own. It runs one
//! test per start and asks this command for whatever only happens from
//! outside, such as a touch.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::project::{Platform, Project};
use crate::util::{VERBOSE, output, relative, remove_folder};
use crate::{android, ios, mac, template, web};

/// Where the app reports to.
const PLACE: &str = "/__uxide_test";
/// How long one test may take.
const PATIENCE: Duration = Duration::from_secs(120);

/// Something that runs the app and can be touched.
trait Device: Send {
    /// Starts the app anew with these variables.
    fn start(&mut self, env: &BTreeMap<String, String>) -> Result<(), String>;
    /// Does something from outside the app: `{"act": "tap", "x": 10, "y": 20}`.
    fn act(&mut self, order: &Value) -> Result<(), String>;
    /// Ends whatever still runs.
    fn stop(&mut self);
    /// How the app reaches this command.
    fn address(&self, port: u16) -> String {
        format!("http://localhost:{port}{PLACE}")
    }
    /// The pages for a browser.
    fn page(&self) -> Option<Arc<web::Page>> {
        None
    }
}

type Shared = Arc<Mutex<Box<dyn Device>>>;

/// `uxide test <platforms>`, with only the tests whose name contains `wanted`.
pub fn run(platforms: &[&str], wanted: Option<&str>, device: Option<&str>) -> Result<(), String> {
    let project = Project::find()?;
    let has_tests = crate::util::snapshot(&project.dir.join("src"))
        .keys()
        .any(|file| std::fs::read_to_string(file).is_ok_and(|code| code.contains("uxide::tests")));
    if !has_tests {
        return Err("this app has no tests for a device. They go into a module with `#[uxide::tests]`, \
                    see https://docs.uxide.dev/guide/testing.html"
            .to_string());
    }
    let project = project.with_tests();
    let mut failed = Vec::new();
    for platform in platforms {
        // `--device` is for the first platform it can be about, as with `run`.
        let device = device.filter(|_| *platform == "ios" || (*platform == "android" && !platforms.contains(&"ios")));
        if !run_on(&project, platform, wanted, device)? {
            failed.push(*platform);
        }
    }
    if failed.is_empty() { Ok(()) } else { Err(format!("tests failed on: {}", failed.join(", "))) }
}

/// Runs the tests on one platform. Returns whether all passed.
fn run_on(project: &Project, platform: &str, wanted: Option<&str>, device: Option<&str>) -> Result<bool, String> {
    let pictures = project.generated("screenshots").join(platform);
    std::fs::create_dir_all(&pictures).map_err(|error| format!("could not create {}: {error}", pictures.display()))?;
    let device: Box<dyn Device> = match platform {
        "ios" => Box::new(Simulator::new(project, device, pictures.clone())?),
        "android" => Box::new(Android::new(project, device, pictures.clone())?),
        "web" => Box::new(Browser::new(project)?),
        "mac" => Box::new(Mac::new(project, pictures.clone())?),
        "gtk" | "windows" => {
            return Err(format!(
                "`uxide test` does not run apps for {platform} yet: `cargo test` runs the same tests without a window"
            ));
        }
        other => return Err(format!("unknown platform `{other}`: choose from ios, android, web, gtk, windows, mac")),
    };

    let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|error| format!("could not listen: {error}"))?;
    let port = listener.local_addr().map_err(|error| error.to_string())?.port();
    let address = device.address(port);
    let device = Arc::new(Mutex::new(device));
    let (reports, inbox) = channel();
    listen(listener, device.clone(), reports);

    let result = run_tests(project, platform, wanted, &device, &inbox, address, &pictures);
    lock(&device).stop();
    result
}

fn run_tests(
    project: &Project,
    platform: &str,
    wanted: Option<&str>,
    device: &Shared,
    inbox: &Receiver<Value>,
    address: String,
    pictures: &Path,
) -> Result<bool, String> {
    let mut env = project.env();
    env.insert("UXIDE_TEST_SERVER".to_string(), address);
    let mut start = |test: &str| {
        // Reports of the test before, which may come late.
        while inbox.try_recv().is_ok() {}
        env.insert("UXIDE_TEST_NAME".to_string(), test.to_string());
        lock(device).start(&env)?;
        report(inbox)
    };

    // The app knows its tests. A name that is none makes it tell them.
    let names = start("?")?;
    let names: Vec<&str> = names["tests"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let chosen: Vec<&str> =
        names.iter().copied().filter(|name| wanted.is_none_or(|wanted| name.contains(wanted))).collect();
    println!("Running {} of {} tests on {platform}", chosen.len(), names.len());
    let mut failed = 0;
    for name in chosen {
        print!("test {name} ... ");
        let _ = std::io::stdout().flush();
        let started = Instant::now();
        // An app on a Mac sends its picture along.
        let mut png = Value::Null;
        let problem = match start(name) {
            Ok(report) if report["done"].is_string() => None,
            Ok(mut report) => {
                png = report["png"].take();
                Some(report["failed"].as_str().unwrap_or("the app stopped").to_string())
            }
            Err(error) => Some(error),
        };
        let Some(problem) = problem else {
            println!("ok ({:.1} s)", started.elapsed().as_secs_f32());
            continue;
        };
        failed += 1;
        println!("FAILED");
        for line in problem.lines() {
            println!("    {line}");
        }
        let picture = pictures.join(format!("{name}.png"));
        if lock(device).act(&json!({ "act": "screenshot", "name": name, "png": png })).is_ok() && picture.is_file() {
            println!("    The screen: {}", relative(&picture, &project.workspace_root));
        }
    }
    println!("{platform}: {}\n", if failed == 0 { "all passed.".to_string() } else { format!("{failed} failed.") });
    Ok(failed == 0)
}

fn lock(device: &Shared) -> std::sync::MutexGuard<'_, Box<dyn Device>> {
    device.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Waits for what the app says at the end of a test.
fn report(inbox: &Receiver<Value>) -> Result<Value, String> {
    inbox.recv_timeout(PATIENCE).map_err(|error| match error {
        RecvTimeoutError::Timeout => {
            format!("nothing was heard of the app for {} seconds: it has crashed or hangs", PATIENCE.as_secs())
        }
        RecvTimeoutError::Disconnected => "the connection to the app is gone".to_string(),
    })
}

fn listen(listener: TcpListener, device: Shared, reports: Sender<Value>) {
    std::thread::spawn(move || {
        for connection in listener.incoming().flatten() {
            let (device, reports) = (device.clone(), reports.clone());
            std::thread::spawn(move || serve(connection, &device, &reports));
        }
    });
}

/// Reads a request: the first line with the headers, and the body.
pub fn read(connection: &mut TcpStream) -> Option<(String, Vec<u8>)> {
    let mut bytes = Vec::new();
    let mut part = [0_u8; 8192];
    loop {
        let length = connection.read(&mut part).ok().filter(|length| *length > 0)?;
        bytes.extend_from_slice(&part[..length]);
        let Some(end) = bytes.windows(4).position(|four| four == b"\r\n\r\n") else {
            continue;
        };
        let head = String::from_utf8_lossy(&bytes[..end]).into_owned();
        let size = head.lines().find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("content-length").then(|| value.trim().parse::<usize>().ok())?
        });
        let mut body = bytes.split_off(end + 4);
        while body.len() < size.unwrap_or(0) {
            let length = connection.read(&mut part).ok().filter(|length| *length > 0)?;
            body.extend_from_slice(&part[..length]);
        }
        return Some((head, body));
    }
}

fn serve(mut connection: TcpStream, device: &Shared, reports: &Sender<Value>) {
    let Some((head, body)) = read(&mut connection) else {
        return;
    };
    if head.split_whitespace().nth(1) != Some(PLACE) {
        let page = lock(device).page();
        if let Some(page) = page {
            web::give_out(&mut connection, &head, &page);
        }
        return;
    }
    let message: Value = serde_json::from_slice(&body).unwrap_or_default();
    let result = if message["act"].is_string() {
        lock(device).act(&message)
    } else {
        reports.send(message).map_err(|error| error.to_string())
    };
    match result {
        Ok(()) => web::answer(&mut connection, "200 OK", "text/plain", b""),
        Err(error) => web::answer(&mut connection, "500 Internal Server Error", "text/plain", error.as_bytes()),
    }
}

fn picture(folder: &Path, order: &Value) -> PathBuf {
    let name = order["name"].as_str().unwrap_or("screen").replace(['/', '\\'], "-");
    folder.join(format!("{name}.png"))
}

fn place(order: &Value) -> [String; 2] {
    ["x", "y"].map(|name| format!("{:.0}", order[name].as_f64().unwrap_or_default()))
}

// ---------------------------------------------------------------------------
// iOS
// ---------------------------------------------------------------------------

/// A simulator. Only Apple's own test tool can touch the screen, so a small
/// test of it runs all the time and takes orders from a folder.
struct Simulator {
    udid: String,
    id: String,
    mailbox: PathBuf,
    pictures: PathBuf,
    orders: usize,
    touch: Child,
}

impl Simulator {
    fn new(project: &Project, device: Option<&str>, pictures: PathBuf) -> Result<Simulator, String> {
        let simulator = ios::simulator(device)?;
        println!("Building for iOS ({})…", simulator.name);
        if !ios::build_for_simulator(project, &simulator)? {
            return Err("the build failed".to_string());
        }
        let app = ios::derived(project).join("Build/Products/Debug-iphonesimulator/App.app");
        output(Command::new("xcrun").args(["simctl", "install", &simulator.udid]).arg(&app))?;

        let folder = project.generated("ios-test");
        template::write(template::IOS_TEST, &folder, &template::Values::new())?;
        let xcodebuild = |action: &str| {
            let mut command = Command::new("xcodebuild");
            command.current_dir(&folder).args(["-project", "Touch.xcodeproj", "-scheme", "Touch", "-quiet"]);
            command.args(["-destination", &format!("platform=iOS Simulator,id={}", simulator.udid)]);
            command.args(["-derivedDataPath", "build", action]);
            command
        };
        output(&mut xcodebuild("build-for-testing"))?;

        let mailbox = folder.join(format!("mailbox-{}", std::process::id()));
        std::fs::create_dir_all(&mailbox)
            .map_err(|error| format!("could not create {}: {error}", mailbox.display()))?;
        let mut touch = xcodebuild("test-without-building");
        // Xcode passes variables with this prefix on.
        touch.env("TEST_RUNNER_MAILBOX", &mailbox).stdin(Stdio::null());
        if !VERBOSE.load(Ordering::Relaxed) {
            touch.stdout(Stdio::null()).stderr(Stdio::null());
        }
        let touch = touch.spawn().map_err(|error| format!("could not run xcodebuild: {error}"))?;
        Ok(Simulator {
            udid: simulator.udid,
            id: project.config.ios_id().to_string(),
            mailbox,
            pictures,
            orders: 0,
            touch,
        })
    }

    fn order(&mut self, order: &Value) -> Result<(), String> {
        self.orders += 1;
        let place = |extension: &str| self.mailbox.join(format!("{}.{extension}", self.orders));
        // Written in one step, so that nobody reads half of it.
        std::fs::write(place("new"), order.to_string())
            .and_then(|()| std::fs::rename(place("new"), place("json")))
            .map_err(|error| format!("could not write an order: {error}"))?;
        let started = Instant::now();
        while started.elapsed() < PATIENCE {
            if let Ok(problem) = std::fs::read_to_string(place("done")) {
                return if problem.is_empty() { Ok(()) } else { Err(problem) };
            }
            if let Ok(Some(_)) = self.touch.try_wait() {
                return Err("Xcode's test tool has stopped; `--verbose` shows what it says".to_string());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        Err("Xcode's test tool does not answer".to_string())
    }
}

impl Device for Simulator {
    fn stop(&mut self) {
        // Without its folder the test ends by itself.
        let _ = remove_folder(&self.mailbox);
        let _ = self.touch.wait();
        let _ = output(Command::new("xcrun").args(["simctl", "terminate", &self.udid, &self.id]));
    }

    fn start(&mut self, env: &BTreeMap<String, String>) -> Result<(), String> {
        let order = json!({ "act": "launch", "id": self.id, "env": env });
        self.order(&order)
    }

    fn act(&mut self, order: &Value) -> Result<(), String> {
        let mut order = order.clone();
        if order["act"] == "screenshot" {
            order["path"] = json!(picture(&self.pictures, &order));
        }
        self.order(&order)
    }
}

// ---------------------------------------------------------------------------
// Android
// ---------------------------------------------------------------------------

struct Android {
    id: String,
    target: android::Target,
    pictures: PathBuf,
    /// Whether the app has calls that ring.
    rings: bool,
    port: Mutex<Option<u16>>,
}

impl Android {
    fn new(project: &Project, device: Option<&str>, pictures: PathBuf) -> Result<Android, String> {
        let target = android::Target::find(device)?;
        println!("Building for Android ({})…", target.serial);
        if !target.install(project)? {
            return Err("the build failed".to_string());
        }
        let rings = project.generated("android").join("app/src/main/java/dev/uxide/Ringing.kt").is_file();
        Ok(Android { id: project.config.android_id().to_string(), target, pictures, rings, port: Mutex::new(None) })
    }

    /// Taps the first of the names that is on the screen, whichever app it belongs to.
    fn tap_system(&self, order: &Value) -> Result<(), String> {
        let names: Vec<&str> = order["names"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let leaves = order["leaves"] == true;
        if leaves {
            self.input(&["keyevent", "KEYCODE_HOME"])?;
        }
        for _ in 0..if leaves { 60 } else { 20 } {
            // It fails while something moves.
            let _ = output(self.target.adb().args(["shell", "uiautomator", "dump", "/sdcard/uxide-test.xml"]));
            let screen = output(self.target.adb().args(["shell", "cat", "/sdcard/uxide-test.xml"])).unwrap_or_default();
            if let Some((x, y)) = names.iter().find_map(|name| middle(&screen, name)) {
                return self.input(&["tap", &x.to_string(), &y.to_string()]);
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        Err(format!("the system shows nothing that is called {}", names.join(" or ")))
    }

    fn input(&self, arguments: &[&str]) -> Result<(), String> {
        output(self.target.adb().args(["shell", "input"]).args(arguments)).map(|_| ())
    }
}

impl Device for Android {
    fn stop(&mut self) {
        if let Some(port) = *self.port.lock().unwrap_or_else(PoisonError::into_inner) {
            let _ = output(self.target.adb().args(["reverse", "--remove", &format!("tcp:{port}")]));
        }
        let _ = output(self.target.adb().args(["shell", "am", "force-stop", &self.id]));
    }

    fn address(&self, port: u16) -> String {
        // The port of the device leads to this computer.
        let _ = output(self.target.adb().args(["reverse", &format!("tcp:{port}"), &format!("tcp:{port}")]));
        *self.port.lock().unwrap_or_else(PoisonError::into_inner) = Some(port);
        format!("http://localhost:{port}{PLACE}")
    }

    fn start(&mut self, env: &BTreeMap<String, String>) -> Result<(), String> {
        // With everything the app has stored, and its permissions.
        let _ = output(self.target.adb().args(["shell", "pm", "clear", &self.id]));
        if self.rings {
            // A call rings only with this one, and a test cannot touch the question of the system. Before Android 13
            // there is none to give.
            let permission = "android.permission.POST_NOTIFICATIONS";
            let _ = output(self.target.adb().args(["shell", "pm", "grant", &self.id, permission]));
        }
        // A server on this computer that `[run.env]` names.
        for port in crate::server::ports(env) {
            let _ = output(self.target.adb().args(["reverse", &format!("tcp:{port}"), &format!("tcp:{port}")]));
        }
        self.target.launch(&self.id, env)
    }

    fn act(&mut self, order: &Value) -> Result<(), String> {
        let [x, y] = place(order);
        match order["act"].as_str().unwrap_or_default() {
            "tap" => self.input(&["tap", &x, &y]),
            "press" => self.input(&["swipe", &x, &y, &x, &y, "900"]),
            "tap_system" => self.tap_system(order),
            "back" => self.input(&["keyevent", "KEYCODE_BACK"]),
            "return" => self.input(&["keyevent", "KEYCODE_ENTER"]),
            "key" => {
                let key = android_key(order["key"].as_str().unwrap_or_default());
                let held = [("ctrl", "CTRL_LEFT"), ("shift", "SHIFT_LEFT"), ("alt", "ALT_LEFT")];
                let held =
                    held.iter().filter(|(name, _)| order[*name] == true).map(|(_, key)| format!("KEYCODE_{key}"));
                let keys: Vec<String> = held.chain([key]).collect();
                let mut arguments = vec![if keys.len() > 1 { "keycombination" } else { "keyevent" }];
                arguments.extend(keys.iter().map(String::as_str));
                self.input(&arguments)
            }
            "screenshot" => {
                let shot = self.target.adb().args(["exec-out", "screencap", "-p"]).output();
                let shot = shot.map_err(|error| format!("could not run adb: {error}"))?;
                std::fs::write(picture(&self.pictures, order), shot.stdout).map_err(|error| error.to_string())
            }
            other => Err(format!("unknown order {other}")),
        }
    }
}

/// Where the middle of what has this text or description is, in what `uiautomator` writes.
fn middle(screen: &str, name: &str) -> Option<(u32, u32)> {
    let node = screen
        .split("<node ")
        .filter(|node| ["text", "content-desc"].iter().any(|key| node.contains(&format!(" {key}=\"{name}\""))))
        .last()?;
    let bounds = node.split_once("bounds=\"[")?.1.split_once("]\"")?.0.replace("][", ",");
    let numbers: Vec<u32> = bounds.split(',').filter_map(|number| number.parse().ok()).collect();
    let [left, top, right, bottom] = numbers[..] else { return None };
    Some((u32::midpoint(left, right), u32::midpoint(top, bottom)))
}

/// What Android calls a key.
fn android_key(name: &str) -> String {
    let name = match name {
        "Backspace" => "DEL",
        "Delete" => "FORWARD_DEL",
        "Up" => "DPAD_UP",
        "Down" => "DPAD_DOWN",
        "Left" => "DPAD_LEFT",
        "Right" => "DPAD_RIGHT",
        "Home" => "MOVE_HOME",
        "End" => "MOVE_END",
        "PageUp" => "PAGE_UP",
        "PageDown" => "PAGE_DOWN",
        " " => "SPACE",
        "." => "PERIOD",
        "," => "COMMA",
        "/" => "SLASH",
        "+" => "PLUS",
        "-" => "MINUS",
        other => &other.to_uppercase(),
    };
    format!("KEYCODE_{name}")
}

// ---------------------------------------------------------------------------
// macOS
// ---------------------------------------------------------------------------

/// This computer. The app hides its window and clicks in it by itself, so nobody loses the
/// pointer while the tests run.
struct Mac {
    project: Project,
    pictures: PathBuf,
    running: Option<Child>,
}

impl Mac {
    fn new(project: &Project, pictures: PathBuf) -> Result<Mac, String> {
        if !cfg!(target_os = "macos") {
            return Err("an app for the Mac can only be tested on a Mac".to_string());
        }
        project.require(Platform::Mac)?;
        let mut project = Project::find()?.with_tests().for_mac();
        // No icon in the Dock, and it does not come to the front of what somebody is doing.
        project.config.ios.info.insert("LSUIElement".to_string(), true.into());
        println!("Building for the Mac…");
        if !mac::build_here(&project)? {
            return Err("the build failed".to_string());
        }
        Ok(Mac { project, pictures, running: None })
    }
}

impl Device for Mac {
    fn stop(&mut self) {
        if let Some(mut running) = self.running.take() {
            let _ = running.kill();
            let _ = running.wait();
        }
    }

    fn start(&mut self, env: &BTreeMap<String, String>) -> Result<(), String> {
        self.stop();
        let program = mac::app(&self.project).join("Contents/MacOS/App");
        let mut start = Command::new(&program);
        start.envs(env).stdin(Stdio::null());
        if !VERBOSE.load(Ordering::Relaxed) {
            start.stdout(Stdio::null()).stderr(Stdio::null());
        }
        let running = start.spawn().map_err(|error| format!("could not start {}: {error}", program.display()))?;
        self.running = Some(running);
        Ok(())
    }

    fn act(&mut self, order: &Value) -> Result<(), String> {
        let png = order["png"].as_str().filter(|png| !png.is_empty()).ok_or("the app has sent no picture")?;
        std::fs::write(picture(&self.pictures, order), from_base64(png)).map_err(|error| error.to_string())
    }
}

fn from_base64(text: &str) -> Vec<u8> {
    let digit = |letter: u8| match letter {
        b'A'..=b'Z' => Some(letter - b'A'),
        b'a'..=b'z' => Some(letter - b'a' + 26),
        b'0'..=b'9' => Some(letter - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let digits: Vec<u8> = text.bytes().filter_map(digit).collect();
    let bytes = digits.chunks(4).flat_map(|four| {
        let number = four.iter().fold(0_u32, |number, digit| number << 6 | u32::from(*digit)) << (6 * (4 - four.len()));
        number.to_be_bytes().into_iter().skip(1).take(four.len().saturating_sub(1))
    });
    bytes.collect()
}

// ---------------------------------------------------------------------------
// Web
// ---------------------------------------------------------------------------

/// A browser without a window. The page touches itself.
struct Browser {
    program: PathBuf,
    profile: PathBuf,
    folder: PathBuf,
    base: String,
    page: Option<Arc<web::Page>>,
    running: Option<Child>,
}

/// Browsers that run without a window: Chrome and its relatives.
fn browser() -> Result<PathBuf, String> {
    if let Some(own) = std::env::var_os("CHROME") {
        return Ok(PathBuf::from(own));
    }
    let on_mac = ["Google Chrome", "Chromium", "Microsoft Edge", "Brave Browser"]
        .map(|name| PathBuf::from(format!("/Applications/{name}.app/Contents/MacOS/{name}")));
    let names = ["google-chrome", "google-chrome-stable", "chromium", "chromium-browser", "microsoft-edge", "brave"];
    let folders: Vec<PathBuf> =
        std::env::var_os("PATH").map(|path| std::env::split_paths(&path).collect()).unwrap_or_default();
    let on_path = folders.iter().flat_map(|folder| names.map(|name| folder.join(name)));
    on_mac.into_iter().chain(on_path).find(|program| program.is_file()).ok_or(
        "tests in a browser need Chrome, Chromium, Edge or Brave. If you have one elsewhere, name it in `CHROME`."
            .to_string(),
    )
}

impl Browser {
    fn new(project: &Project) -> Result<Browser, String> {
        project.require(Platform::Web)?;
        let program = browser()?;
        if !web::build_now(project, false) {
            return Err("the build failed".to_string());
        }
        Ok(Browser {
            program,
            profile: project.generated("browser"),
            folder: web::site(project, false),
            base: project.config.web.base.clone().unwrap_or_else(|| "/".to_string()),
            page: None,
            running: None,
        })
    }
}

impl Device for Browser {
    fn stop(&mut self) {
        if let Some(mut running) = self.running.take() {
            let _ = running.kill();
            let _ = running.wait();
        }
    }

    fn start(&mut self, env: &BTreeMap<String, String>) -> Result<(), String> {
        self.stop();
        self.page = Some(Arc::new(web::Page {
            folder: self.folder.clone(),
            base: self.base.clone(),
            version: Arc::new(AtomicUsize::new(1)),
            extra: web::env_script(env),
        }));
        let server = env.get("UXIDE_TEST_SERVER").map(|address| address.trim_end_matches(PLACE)).unwrap_or_default();
        let running = Command::new(&self.program)
            .args(["--headless=new", "--no-first-run", "--no-default-browser-check", "--disable-sync"])
            .args(["--mute-audio", "--window-size=390,844"])
            .arg(format!("--user-data-dir={}", self.profile.display()))
            .arg(format!("{server}{}", self.base))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        self.running = Some(running.map_err(|error| format!("could not run {}: {error}", self.program.display()))?);
        Ok(())
    }

    fn act(&mut self, _order: &Value) -> Result<(), String> {
        Err("a page in a browser touches itself".to_string())
    }

    fn page(&self) -> Option<Arc<web::Page>> {
        self.page.clone()
    }
}
