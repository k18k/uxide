//! Compiles what visitors write, a few at a time.

use std::hash::{BuildHasher, RandomState};
use std::io::{Read, Write};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use crate::http::is_plain_name;

/// An example takes a few seconds; the compiler can also be sent into a loop.
const LONGEST_BUILD: Duration = Duration::from_secs(40);
const LONGEST_FORMAT: Duration = Duration::from_secs(5);
const FIRST_BUILD: Duration = Duration::from_secs(900);
const LONGEST_WAIT: Duration = Duration::from_secs(30);
/// Who comes when so many wait already is told to come again.
const MOST_WAITING: usize = 10;
/// Built apps to keep, about half a megabyte each.
const MOST_SITES: usize = 400;

/// Added to the project that every example is compiled in: fast to build, and
/// without `unsafe`. With it a visitor could name sections and exports of the
/// module, and wasm-bindgen follows those on the server, after the compiler.
const PROFILE: &str = "\n[profile.release]\nopt-level = 1\nlto = false\ncodegen-units = 16\nincremental = true\nstrip = true\n\n[lints.rust]\nunsafe_code = \"forbid\"\n";
/// Its macro writes such sections without `unsafe`, and can name files that
/// its tool then writes wherever the name says.
const TOOL: &str = "wasm_bindgen";
/// Where the command puts a finished site, in the project.
const BUILT: &str = "target/uxide/app/web-release";
/// The address is not known before the app is built, so this stands in for it.
const PLACE: &str = "/run/this/";

#[derive(Debug)]
pub enum Failure {
    /// The compiler did not like the code.
    Code(String),
    Busy,
    Broken(String),
}

pub struct Builder {
    /// The `uxide` command.
    command: PathBuf,
    /// The project for rust-analyzer.
    pub analyzed: PathBuf,
    /// The projects that nobody is using.
    free: Mutex<Free>,
    freed: Condvar,
    sites: PathBuf,
    /// New at every start, so that nobody can prepare two codes with one name.
    keys: [RandomState; 2],
}

struct Free {
    projects: Vec<PathBuf>,
    waiting: usize,
}

/// Where everything is that the playground makes.
pub fn data_folder() -> Result<PathBuf, String> {
    let folder = PathBuf::from(std::env::var_os("PLAYGROUND_DIR").unwrap_or_else(|| "target/playground".into()));
    let text = |error: std::io::Error| format!("{}: {error}", folder.display());
    std::fs::create_dir_all(&folder).map_err(text)?;
    folder.canonicalize().map_err(text)
}

impl Builder {
    /// Makes the projects and compiles Uxide for them, which takes a minute the
    /// first time.
    pub fn new(folder: &Path, count: usize) -> Result<Self, String> {
        let text = |error: std::io::Error| format!("{}: {error}", folder.display());
        let sites = folder.join("sites");
        let command = command()?;
        let version = run(&command, folder, &["--version"], FIRST_BUILD, false)?.1;
        // Their names are from an earlier start.
        let _ = std::fs::remove_dir_all(&sites);
        std::fs::create_dir_all(&sites).map_err(text)?;

        let mut projects = Vec::new();
        for number in 1..=count.max(1) {
            let home = folder.join(format!("builder-{number}"));
            let project = new_project(&command, &home, &version)?;
            println!("Preparing builder {number}…");
            let (done, said) = run(&command, &project, &["build", "web"], FIRST_BUILD, true)?;
            if !done {
                return Err(format!("uxide build web: {said}"));
            }
            if !project.join(BUILT).join("index.html").is_file() {
                return Err(format!(
                    "{} is {}, which is too old for the playground: leave UXIDE unset, or name a newer one",
                    command.display(),
                    version.trim()
                ));
            }
            std::fs::write(home.join(MADE_BY), &version).map_err(text)?;
            projects.push(project);
        }
        // Nothing is built in this one. rust-analyzer reads all crates it names,
        // also those of other platforms.
        let home = folder.join("analyzer");
        let analyzed = new_project(&command, &home, &version)?;
        if !home.join(MADE_BY).is_file() {
            let (done, said) = run(Path::new("cargo"), &analyzed, &["fetch"], FIRST_BUILD, true)?;
            if !done {
                return Err(format!("cargo fetch: {said}"));
            }
            std::fs::write(home.join(MADE_BY), &version).map_err(text)?;
        }
        let free = Mutex::new(Free { projects, waiting: 0 });
        Ok(Builder { command, analyzed, free, freed: Condvar::new(), sites, keys: Default::default() })
    }

    /// The code as `uxide fmt` lays it out, if it can read it.
    pub fn format(&self, code: &str) -> Option<String> {
        let mut child = Command::new(&self.command);
        child.args(["fmt", "--stdin"]).current_dir(&self.analyzed).process_group(0);
        child.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        few_variables(&mut child, false);
        let mut child = child.spawn().ok()?;
        let (mut input, mut output) = (child.stdin.take()?, child.stdout.take()?);
        let started = Instant::now();
        let mut neat = String::new();
        let done = std::thread::scope(|scope| {
            scope.spawn(move || input.write_all(code.as_bytes()));
            let reader = scope.spawn(|| output.read_to_string(&mut neat).is_ok());
            while !reader.is_finished() {
                if started.elapsed() >= LONGEST_FORMAT {
                    stop(&child);
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            reader.join().unwrap_or(false)
        });
        (child.wait().ok()?.success() && done && !neat.is_empty()).then_some(neat)
    }

    fn id(&self, code: &str) -> String {
        self.keys.iter().map(|key| format!("{:016x}", key.hash_one(code))).collect()
    }

    /// The name of the app, if this code has been built.
    pub fn ready(&self, code: &str) -> Option<String> {
        Some(self.id(code)).filter(|id| self.sites.join(id).join("index.html").is_file())
    }

    fn take(&self) -> Result<PathBuf, Failure> {
        let mut free = self.free.lock().unwrap_or_else(|broken| broken.into_inner());
        if free.projects.is_empty() && free.waiting >= MOST_WAITING {
            return Err(Failure::Busy);
        }
        free.waiting += 1;
        let (mut free, _) = self
            .freed
            .wait_timeout_while(free, LONGEST_WAIT, |free| free.projects.is_empty())
            .unwrap_or_else(|broken| broken.into_inner());
        free.waiting -= 1;
        free.projects.pop().ok_or(Failure::Busy)
    }

    pub fn build(&self, code: &str) -> Result<String, Failure> {
        if code.contains(TOOL) {
            return Err(Failure::Code(format!(
                "error: the playground does not build code that names `{TOOL}`. In a project of your own it works."
            )));
        }
        let project = self.take()?;
        let result = self.build_in(&project, code);
        // What one visitor wrote is not there for the code of the next one.
        let _ = std::fs::write(project.join("src/lib.rs"), "");
        self.free.lock().unwrap_or_else(|broken| broken.into_inner()).projects.push(project);
        self.freed.notify_one();
        result
    }

    fn build_in(&self, project: &Path, code: &str) -> Result<String, Failure> {
        let broken = |error: std::io::Error| Failure::Broken(format!("{}: {error}", project.display()));
        std::fs::write(project.join("src/lib.rs"), code).map_err(broken)?;
        let started = Instant::now();
        let (done, said) =
            run(&self.command, project, &["build", "web"], LONGEST_BUILD, false).map_err(Failure::Broken)?;
        if !done {
            if started.elapsed() >= LONGEST_BUILD {
                return Err(Failure::Code("The compiler took too long, so it was stopped.".into()));
            }
            let message = message(&said, project);
            return Err(if message.is_empty() { Failure::Broken(said) } else { Failure::Code(message) });
        }
        let id = self.id(code);
        self.make_room();
        let (built, site) = (project.join(BUILT), self.sites.join(&id));
        copy(&built.join("pkg"), &site.join("pkg")).map_err(broken)?;
        copy(&built.join("icons"), &site.join("icons")).map_err(broken)?;
        // The page comes last: with it the app counts as ready.
        let page = std::fs::read_to_string(built.join("index.html")).map_err(broken)?;
        std::fs::write(site.join("index.html"), page.replace(PLACE, &format!("/run/{id}/"))).map_err(broken)?;
        Ok(id)
    }

    fn make_room(&self) {
        let sites = std::fs::read_dir(&self.sites).into_iter().flatten().flatten();
        let mut sites: Vec<_> =
            sites.filter_map(|site| Some((site.metadata().ok()?.modified().ok()?, site.path()))).collect();
        sites.sort();
        let extra = (sites.len() + 1).saturating_sub(MOST_SITES);
        for (_, site) in sites.into_iter().take(extra) {
            let _ = std::fs::remove_dir_all(site);
        }
    }

    /// A file of a built app, by a path like `<id>/pkg/app.js`.
    pub fn file(&self, path: &str) -> Option<(&'static str, Vec<u8>)> {
        let (id, rest) = path.split_once('/')?;
        let rest = if rest.is_empty() { "index.html" } else { rest };
        if id.len() != 32 || !is_plain_name(id) || !rest.split('/').all(is_plain_name) {
            return None;
        }
        let kind = match rest.rsplit('.').next()? {
            "html" => "text/html; charset=utf-8",
            "js" => "text/javascript",
            "css" => "text/css",
            "wasm" => "application/wasm",
            "png" => "image/png",
            "webmanifest" => "application/manifest+json",
            _ => return None,
        };
        Some((kind, std::fs::read(self.sites.join(id).join(rest)).ok()?))
    }
}

fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let (path, target) = (entry.path(), to.join(entry.file_name()));
        if path.is_dir() {
            copy(&path, &target)?;
        } else {
            std::fs::copy(&path, &target)?;
        }
    }
    Ok(())
}

/// The version of the command that a project comes from.
const MADE_BY: &str = "made-by.txt";

/// The project in this folder. Another version of the command makes a new one.
fn new_project(command: &Path, home: &Path, version: &str) -> Result<PathBuf, String> {
    let text = |error: std::io::Error| format!("{}: {error}", home.display());
    let project = home.join("app");
    // One from before a change to what is added to it is as wrong as an old one.
    let ours = std::fs::read_to_string(project.join("Cargo.toml")).is_ok_and(|manifest| manifest.ends_with(PROFILE));
    if !ours || std::fs::read_to_string(home.join(MADE_BY)).ok().as_deref() != Some(version) {
        let _ = std::fs::remove_dir_all(home);
    }
    if !project.join("Cargo.toml").is_file() {
        std::fs::create_dir_all(home).map_err(text)?;
        let (done, said) = run(command, home, &["new", "app"], FIRST_BUILD, true)?;
        if !done {
            return Err(format!("uxide new: {said}"));
        }
        let web = format!("\n[web]\nbase = \"{PLACE}\"\n");
        for (file, more) in [("Cargo.toml", PROFILE), ("uxide.toml", &web)] {
            let path = project.join(file);
            let old = std::fs::read_to_string(&path).map_err(text)?;
            std::fs::write(&path, old + more).map_err(text)?;
        }
    }
    Ok(project)
}

/// The command that `UXIDE` names, or the one of this repository. One that is
/// installed may be of any age, and would not show what is in the repository.
fn command() -> Result<PathBuf, String> {
    if let Some(command) = std::env::var_os("UXIDE") {
        return Ok(command.into());
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap_or(Path::new("."));
    println!("Building the `uxide` command of this repository…");
    let mut build = Command::new("cargo");
    build.args(["build", "--quiet", "--release", "--locked", "-p", "uxide-cli"]).current_dir(root);
    if !build.status().is_ok_and(|status| status.success()) {
        return Err("could not build uxide-cli in the folder above. UXIDE can name another `uxide` command.".into());
    }
    let target = std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), PathBuf::from);
    root.join(target).join("release/uxide").canonicalize().map_err(|error| format!("the `uxide` command: {error}"))
}

/// Ends a command and all that it has started.
fn stop(child: &Child) {
    let group = format!("-{}", child.id());
    let _ = Command::new("kill").args(["-KILL", "--", &group]).status();
}

/// `env!` can show the environment to whoever writes the code.
pub fn few_variables(command: &mut Command, online: bool) {
    command.env_clear();
    for name in ["PATH", "HOME", "CARGO_HOME", "RUSTUP_HOME", "RUSTUP_TOOLCHAIN"] {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    command.env("CARGO_TERM_COLOR", "never").env("CARGO_NET_OFFLINE", (!online).to_string());
}

/// Runs the `uxide` command and returns whether it worked and what it said.
/// `online` is for our own first build only.
fn run(
    command: &Path,
    folder: &Path,
    arguments: &[&str],
    longest: Duration,
    online: bool,
) -> Result<(bool, String), String> {
    // A file and not a pipe, which would have to be emptied meanwhile.
    let log = folder.join("build.log");
    let file = std::fs::File::create(&log).map_err(|error| format!("{}: {error}", log.display()))?;
    let copy = file.try_clone().map_err(|error| error.to_string())?;
    let mut child = Command::new(command);
    child.args(arguments).current_dir(folder).stdin(Stdio::null()).stdout(file).stderr(copy);
    few_variables(&mut child, online);
    // A group of its own, to stop the compiler too and not only the command.
    child.process_group(0);
    let mut child = child.spawn().map_err(|error| format!("could not start {}: {error}", command.display()))?;
    let started = Instant::now();
    let done = loop {
        match child.try_wait().map_err(|error| error.to_string())? {
            Some(status) => break status.success(),
            None if started.elapsed() >= longest => {
                stop(&child);
                let _ = child.wait();
                break false;
            }
            None => std::thread::sleep(Duration::from_millis(30)),
        }
    };
    let said = std::fs::read(&log).map_err(|error| error.to_string())?;
    Ok((done, String::from_utf8_lossy(&said).into_owned()))
}

/// The errors and warnings of the compiler, without what else a build says.
fn message(said: &str, project: &Path) -> String {
    let begins = |line: &&str| line.starts_with("error") || line.starts_with("warning");
    let ends = ["error: could not compile", "Build failed", "For more information about", "Some errors have"];
    let place = format!("{}/", project.display());
    let lines: Vec<&str> = said
        .lines()
        .skip_while(|line| !begins(line))
        .take_while(|line| !ends.iter().any(|end| line.starts_with(end)))
        .collect();
    lines.join("\n").replace(&place, "").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_the_compiler_says_about_the_code_is_shown() {
        let said = "Building…\n   Compiling app v0.1.0 (/data/builder-1/app)\nerror[E0425]: cannot find value `x`\n --> src/lib.rs:4:5\n\nFor more information about this error\nerror: could not compile `app`\nBuild failed (see above).";
        let shown = message(said, Path::new("/data/builder-1/app"));
        assert_eq!(shown, "error[E0425]: cannot find value `x`\n --> src/lib.rs:4:5");
        assert_eq!(message("Building…\nno space left", Path::new("/data")), "");
    }

    #[test]
    fn code_that_names_the_tool_of_wasm_bindgen_is_not_built() {
        let free = Mutex::new(Free { projects: Vec::new(), waiting: 0 });
        let builder = Builder {
            command: "uxide".into(),
            analyzed: PathBuf::new(),
            free,
            freed: Condvar::new(),
            sites: PathBuf::new(),
            keys: Default::default(),
        };
        let code = "use uxide::web::wasm_bindgen::prelude::*;";
        assert!(matches!(builder.build(code), Err(Failure::Code(message)) if message.contains("wasm_bindgen")));
    }

    #[test]
    fn only_files_of_built_apps_are_given_out() {
        let folder = std::env::temp_dir().join(format!("uxide-playground-{}", std::process::id()));
        let id = "0123456789abcdef0123456789abcdef";
        std::fs::create_dir_all(folder.join(id).join("pkg")).unwrap();
        std::fs::write(folder.join(id).join("index.html"), "page").unwrap();
        std::fs::write(folder.join("secret.html"), "secret").unwrap();
        let free = Mutex::new(Free { projects: Vec::new(), waiting: 0 });
        let builder = Builder {
            command: "uxide".into(),
            analyzed: PathBuf::new(),
            free,
            freed: Condvar::new(),
            sites: folder.clone(),
            keys: Default::default(),
        };
        assert_eq!(builder.file(&format!("{id}/")).unwrap().1, b"page");
        for path in ["../secret.html", "secret.html", "0123456789abcdef0123456789abcdef/../secret.html"] {
            assert!(builder.file(path).is_none(), "{path}");
        }
        assert!(builder.file(&format!("{id}//etc/passwd")).is_none());
        let _ = std::fs::remove_dir_all(folder);
    }
}
