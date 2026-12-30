//! The server of a full-stack app: `uxide run` starts it beside the app, on every platform.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::Value;

use crate::project::Project;
use crate::util::{output, snapshot, wait_for_change};

/// `server` under `[run]` in `uxide.toml`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum Wanted {
    /// `false`: somebody else starts it.
    IsOwn(bool),
    /// Another package of the workspace.
    Named(String),
}

/// Told to the copies of this command that run one platform each: where the server listens that the
/// first one has started, or nothing.
pub const STARTED: &str = "UXIDE_SERVER_STARTED";

/// Where the server listens, for a device that needs a way to this computer.
static PORT: OnceLock<u16> = OnceLock::new();

/// The port that the app would ask, and the one that the server has taken in its place, because
/// another program was there.
static MOVED: OnceLock<(u16, u16)> = OnceLock::new();

/// How long a server may take until it listens. Then the app starts all the same.
const PATIENCE: Duration = Duration::from_secs(30);

/// The program of a server.
struct Program {
    package: String,
    name: String,
    folder: PathBuf,
}

/// Runs until it is dropped.
pub struct Server(Arc<Mutex<Option<Child>>>);

impl Drop for Server {
    fn drop(&mut self) {
        stop(&self.0);
    }
}

fn stop(running: &Mutex<Option<Child>>) {
    if let Some(mut child) = running.lock().unwrap_or_else(PoisonError::into_inner).take() {
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// The ports of this computer that the app may ask: those in its values, and that of the server.
pub fn ports(env: &BTreeMap<String, String>) -> Vec<u16> {
    let mut ports: Vec<u16> = env.values().filter_map(|value| local_port(value)).chain(PORT.get().copied()).collect();
    ports.sort_unstable();
    ports.dedup();
    ports
}

/// Leads an address of the app to where the server listens.
pub fn follow(value: &mut String) {
    if let Some((from, to)) = MOVED.get()
        && local_port(value) == Some(*from)
    {
        *value = value.replacen(&format!(":{from}"), &format!(":{to}"), 1);
    }
}

/// The port in an address on this computer, wherever it stands in the text.
fn local_port(text: &str) -> Option<u16> {
    let after = text.split_once("://")?.1;
    let hosts = ["127.0.0.1:", "localhost:", "0.0.0.0:", "[::1]:", "[::]:"];
    let port = hosts.iter().find_map(|host| after.strip_prefix(host))?;
    port.split(|sign: char| !sign.is_ascii_digit()).next()?.parse().ok()
}

fn answers(port: u16) -> bool {
    TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], port)), Duration::from_millis(200)).is_ok()
}

/// Which program is the server of this app. `None` if it has none.
fn find(project: &Project) -> Result<Option<Program>, String> {
    let wanted = project.config.run.server.clone();
    if wanted == Some(Wanted::IsOwn(false)) {
        return Ok(None);
    }
    let metadata = output(Command::new("cargo").current_dir(&project.dir).args([
        "metadata",
        "--format-version",
        "1",
        "--no-deps",
    ]))?;
    let metadata: Value =
        serde_json::from_str(&metadata).map_err(|error| format!("could not read `cargo metadata`: {error}"))?;
    program(&metadata, &project.package, wanted.as_ref())
}

fn program(metadata: &Value, app: &str, wanted: Option<&Wanted>) -> Result<Option<Program>, String> {
    let list = |value: &Value| value.as_array().cloned().unwrap_or_default();
    let name = match wanted {
        Some(Wanted::Named(name)) => name,
        _ => app,
    };
    let Some(package) = list(&metadata["packages"]).into_iter().find(|package| package["name"] == *name) else {
        return Err(format!("`server` under [run] names `{name}`, and this workspace has no such package"));
    };
    let is_server = list(&package["dependencies"])
        .iter()
        .any(|one| one["name"] == "uxide" && list(&one["features"]).iter().any(|feature| feature == "server"));
    // A program beside the app may be anything, unless somebody says that it is the server.
    if wanted.is_none() && !is_server {
        return Ok(None);
    }
    let programs: Vec<String> = list(&package["targets"])
        .iter()
        .filter(|target| list(&target["kind"]).iter().any(|kind| kind == "bin"))
        .filter_map(|target| target["name"].as_str().map(str::to_string))
        .collect();
    let usual = package["default_run"].as_str().unwrap_or(name);
    let chosen = match programs.as_slice() {
        [] if wanted.is_none() => return Ok(None),
        [] => return Err(format!("the package `{name}` has no program that could be the server: write `src/main.rs`")),
        [only] => only.clone(),
        many => many.iter().find(|own| *own == usual).cloned().ok_or(format!(
            "the package `{name}` has several programs ({}): name the server in `default-run` in its Cargo.toml",
            many.join(", ")
        ))?,
    };
    let manifest = PathBuf::from(package["manifest_path"].as_str().unwrap_or_default());
    Ok(Some(Program {
        package: name.to_string(),
        name: chosen,
        folder: manifest.parent().map(Path::to_path_buf).unwrap_or_default(),
    }))
}

/// Starts the server of the app, if it has one, and waits until it listens. With `watch` it is built
/// and started again after every change of it. With `phone` the network can reach it too.
pub fn start(project: &Project, watch: bool, phone: bool) -> Result<Option<Server>, String> {
    if let Ok(told) = std::env::var(STARTED) {
        let mut ports = told.split(' ').filter_map(|port| port.parse().ok());
        if let Some(port) = ports.next() {
            let _ = PORT.set(port);
            if let Some(before) = ports.next() {
                let _ = MOVED.set((before, port));
            }
        }
        return Ok(None);
    }
    let Some(program) = find(project)? else { return Ok(None) };
    let env = project.env();
    // Only a port that the app is told can be another one. It is no sign of the right server that
    // something answers there: many programs like 8080.
    let taken = ports(&env).into_iter().find(|port| answers(*port));

    println!("Building the server…");
    let mut seen = snapshot(&project.workspace_root);
    let built = build(&program, false);
    if built.is_none() && !watch {
        return Err("the server does not compile (see above)".to_string());
    }
    let running = Arc::new(Mutex::new(None));
    let run = move |file: &Path, running: &Mutex<Option<Child>>, found: Sender<u16>| {
        let mut command = Command::new(file);
        command.current_dir(&program.folder).envs(&env);
        // `uxide::server` ends with this command, however that ends, and listens for a phone.
        command.env("UXIDE_RUN", if phone { "phone" } else { "here" });
        if taken.is_some() {
            command.env("UXIDE_RUN_ELSEWHERE", "1");
        }
        let child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn();
        match child {
            Ok(mut child) => {
                if let Some(stream) = child.stdout.take() {
                    relay(stream, found.clone());
                }
                if let Some(stream) = child.stderr.take() {
                    relay(stream, found);
                }
                *running.lock().unwrap_or_else(PoisonError::into_inner) = Some(child);
            }
            Err(error) => println!("error: could not start the server: {error}"),
        }
        // One that is taken would answer at once, for somebody else.
        if taken.is_some() { Vec::new() } else { ports(&env) }
    };
    let mut contents = Vec::new();
    if let Some(file) = &built {
        contents = essence(file);
        let (found, inbox) = channel();
        let known = run(file, &running, found);
        wait(&running, &inbox, &known);
        if let (Some(before), Some(port)) = (taken, PORT.get())
            && before != *port
        {
            println!("Another program has port {before}, so the server listens at {port}, and the app asks there.");
            let _ = MOVED.set((before, *port));
        }
    }
    if watch {
        let (running, root) = (running.clone(), project.workspace_root.clone());
        let again = find(project)?.ok_or("the server is gone")?;
        std::thread::spawn(move || {
            loop {
                wait_for_change(&root, &mut seen);
                let Some(file) = build(&again, true) else { continue };
                let new = essence(&file);
                // Most changes are about screens, and a server that goes on keeps what it holds.
                if new == contents {
                    continue;
                }
                contents = new;
                stop(&running);
                let (found, _inbox) = channel();
                run(&file, &running, found);
                println!("The server was started again.");
            }
        });
    }
    Ok(Some(Server(running)))
}

/// Builds the program like `cargo run`, so that both share what is compiled. Returns its file.
fn build(program: &Program, quiet: bool) -> Option<PathBuf> {
    let mut command = Command::new("cargo");
    command.current_dir(&program.folder);
    command.args(["build", "-p", &program.package, "--bin", &program.name]);
    crate::windows::prepare_other(&mut command).ok()?;
    command.arg("--message-format=json-render-diagnostics").args(quiet.then_some("--quiet"));
    let built = command.stdin(Stdio::null()).stderr(Stdio::inherit()).output().ok()?;
    if !built.status.success() {
        println!("The server does not compile (see above).");
        return None;
    }
    let messages = String::from_utf8_lossy(&built.stdout).into_owned();
    let files = messages.lines().filter_map(|line| serde_json::from_str::<Value>(line).ok());
    files.filter_map(|message| message["executable"].as_str().map(PathBuf::from)).next_back()
}

/// What the program does, without the names and lines of its code: those change with every screen of
/// the app that is in the same crate. The same bytes mean that the server has not changed.
fn essence(file: &Path) -> Vec<u8> {
    let copy = file.with_extension("essence");
    let is_mac = cfg!(target_os = "macos");
    let options: &[&str] = if is_mac { &["-S", "-x"] } else { &["-R", ".note.gnu.build-id"] };
    let stripped = std::fs::copy(file, &copy).is_ok()
        && output(Command::new("strip").args(options).arg(&copy)).is_ok()
        && (!is_mac || output(Command::new("codesign").arg("--remove-signature").arg(&copy)).is_ok());
    let contents = std::fs::read(if stripped { &copy } else { file }).unwrap_or_default();
    let _ = std::fs::remove_file(copy);
    contents
}

/// Prints each line of the server, and tells the first address in them.
fn relay(stream: impl Read + Send + 'static, found: Sender<u16>) {
    std::thread::spawn(move || {
        for line in BufReader::new(stream).lines().map_while(Result::ok) {
            println!("server | {line}");
            let address = line.find("http://").and_then(|at| local_port(&line[at..]));
            if let Some(port) = address {
                let _ = PORT.set(port);
                let _ = found.send(port);
            }
        }
    });
}

/// Until the server says where it listens, or answers where the app will ask, or has ended.
fn wait(running: &Mutex<Option<Child>>, inbox: &std::sync::mpsc::Receiver<u16>, known: &[u16]) {
    let started = Instant::now();
    while started.elapsed() < PATIENCE {
        match inbox.recv_timeout(Duration::from_millis(100)) {
            Ok(_) => return,
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => {}
        }
        if known.iter().any(|port| answers(*port)) {
            return;
        }
        let mut child = running.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(own) = child.as_mut()
            && let Ok(Some(status)) = own.try_wait()
        {
            println!("The server has ended with {status}. The app starts without it.");
            return;
        }
    }
    println!("The server does not say where it listens. The app starts all the same.");
}

/// What the other copies of this command have to know.
pub fn started() -> String {
    let before = MOVED.get().map(|(before, _)| *before);
    let ports: Vec<_> = PORT.get().copied().into_iter().chain(before).map(|port| port.to_string()).collect();
    ports.join(" ")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Program, Wanted, local_port, program};

    fn package(name: &str, features: &[&str], programs: &[&str]) -> serde_json::Value {
        let targets: Vec<_> = programs.iter().map(|name| json!({ "kind": ["bin"], "name": name })).collect();
        json!({
            "name": name, "manifest_path": format!("/work/{name}/Cargo.toml"), "targets": targets,
            "dependencies": [{ "name": "uxide", "features": features }],
        })
    }

    fn name_of(found: Result<Option<Program>, String>) -> Option<String> {
        found.unwrap().map(|program| format!("{}/{} in {}", program.package, program.name, program.folder.display()))
    }

    #[test]
    fn the_program_of_an_app_is_its_server_when_it_has_the_feature() {
        let work = |features: &[&str], programs: &[&str]| json!({ "packages": [package("shop", features, programs)] });
        let own = |features, programs| name_of(program(&work(features, programs), "shop", None));
        assert_eq!(own(&["server"], &["shop"]).as_deref(), Some("shop/shop in /work/shop"));
        assert_eq!(own(&["server"], &["seed", "shop"]).as_deref(), Some("shop/shop in /work/shop"));
        assert_eq!(own(&[], &["shop"]), None, "a tool of the project");
        assert_eq!(own(&["server"], &[]), None);
        assert!(program(&work(&["server"], &["one", "two"]), "shop", None).is_err());
    }

    #[test]
    fn uxide_toml_names_another_package() {
        let work = json!({ "packages": [package("shop", &[], &[]), package("shop-server", &[], &["serve"])] });
        let wanted = |name: &str| program(&work, "shop", Some(&Wanted::Named(name.into())));
        assert_eq!(name_of(wanted("shop-server")).as_deref(), Some("shop-server/serve in /work/shop-server"));
        assert!(wanted("other").is_err() && wanted("shop").is_err());
    }

    #[test]
    fn a_port_is_found_only_on_this_computer() {
        assert_eq!(local_port("http://127.0.0.1:8790"), Some(8790));
        assert_eq!(local_port("ws://localhost:80/chat"), Some(80));
        assert_eq!(local_port("https://example.com:8443"), None);
        assert_eq!(local_port("http://localhost"), None);
        assert_eq!(local_port("8080"), None);
    }
}
