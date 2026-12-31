//! Compiles the app's code for `--hot`: as little of it as possible, after every change.
//!
//! In Rust a crate compiles every generic function that it uses, and the inside of every `async` function of
//! others that it waits for. In an app with a large library that is most of the time, although a change of a screen
//! concerns none of it. So the app is compiled once as a library, the *base*, and stays loaded. What the base has,
//! the next versions take from there: `#[uxide::main]` names it when `UXIDE_BASE` is set.
//!
//! After that a change in `src/` always means the same call of the compiler. The first time Cargo makes it, through
//! this command, which writes it down; later this command repeats it without Cargo. What such a call makes goes to a
//! folder of its own: Cargo never takes it for something that it has built.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use serde::{Deserialize, Serialize};

use crate::project::Project;
use crate::settings::{self, Build};
use crate::util::{remove, succeeds, write_if_changed};

/// Names the folder for the calls, when Cargo runs this command in the place of the compiler.
pub const RECORD: &str = "UXIDE_HOT_CALLS";
const WRAPPER: &str = "RUSTC_WORKSPACE_WRAPPER";
/// Tells `#[uxide::main]` that there is a base.
const BASE: &str = "UXIDE_BASE";

/// The call to repeat, among those that were written down.
const CURRENT: &str = "current";

/// How to build for one platform.
pub struct Hot<'a> {
    pub project: &'a Project,
    pub target: &'a str,
    /// Sets what the compiler and the build scripts find in their environment.
    pub prepare: &'a dyn Fn(&mut Command) -> Result<(), String>,
    /// For the linker.
    pub link: &'a [&'a str],
    /// The option of the linker that gives a library its name.
    pub name: &'a str,
    /// The end of the name of a library: `so` or `dylib`.
    pub ending: &'a str,
}

/// A call of the compiler.
#[derive(Serialize, Deserialize)]
struct Call {
    program: String,
    folder: PathBuf,
    arguments: Vec<String>,
    /// Those that Cargo has set. The others are the same in this command.
    env: BTreeMap<String, String>,
}

impl Call {
    fn read(file: &Path) -> Option<Call> {
        serde_json::from_slice(&std::fs::read(file).ok()?).ok()
    }

    fn kind(&self) -> Option<&str> {
        self.after("--crate-type")
    }

    /// The value after an option, such as `--out-dir`.
    fn after(&self, option: &str) -> Option<&str> {
        let place = self.arguments.iter().position(|argument| argument == option)?;
        self.arguments.get(place + 1).map(String::as_str)
    }

    /// The folders of the libraries that the app names itself. Cargo gives those of all others to the compiler.
    fn folders(&self) -> Vec<String> {
        let named = self.arguments.windows(2).filter(|pair| pair[0] == "--extern");
        let files = named.filter_map(|pair| Path::new(pair[1].split_once('=')?.1).parent());
        let mut folders: Vec<String> = files.map(|folder| folder.display().to_string()).collect();
        folders.sort();
        folders.dedup();
        folders
    }

    /// Whether it stays the same as long as only `src/` changes. A build script may read that too.
    fn is_repeatable(&self) -> bool {
        !self.env.contains_key("OUT_DIR") && self.after("--out-dir").is_some()
    }

    fn command(&self, to: &Path) -> Command {
        let mut command = Command::new(&self.program);
        // Cargo reads the messages as JSON and shows them. Here the compiler does it. What it says about
        // dependencies that a crate does not use, Cargo keeps to itself until it knows all crates.
        const FOR_CARGO: [&str; 4] =
            ["--error-format=", "--json=", "--diagnostic-width=", "--force-warn=unused_crate_dependencies"];
        let for_cargo = |argument: &&String| FOR_CARGO.iter().any(|start| argument.starts_with(start));
        let mut arguments = self.arguments.clone();
        if let Some(place) = arguments.iter().position(|argument| argument == "--out-dir")
            && let Some(folder) = arguments.get_mut(place + 1)
        {
            *folder = to.display().to_string();
        }
        command.current_dir(&self.folder).args(arguments.iter().filter(|argument| !for_cargo(argument)));
        command.args(std::io::stderr().is_terminal().then_some("--color=always")).envs(&self.env);
        command
    }
}

impl Hot<'_> {
    fn folder(&self) -> PathBuf {
        self.project.target_dir.join("uxide").join("hot-build")
    }

    /// Where Cargo puts what it has built.
    pub fn built(&self) -> PathBuf {
        self.folder().join(self.target).join("debug")
    }

    fn calls(&self) -> PathBuf {
        self.folder().join("calls").join(&self.project.package).join(self.target)
    }

    fn library(&self) -> String {
        format!("lib{}.{}", self.project.lib, self.ending)
    }

    /// The call that has made what Cargo has just built. When nothing had changed, Cargo made none, and the
    /// newest that was written down may be of another build, such as before a change in `Cargo.toml` was undone.
    fn call_of(&self, kind: &str) -> Option<(PathBuf, Call)> {
        let about = |file: &Path| file.metadata().and_then(|about| Ok((about.len(), about.modified()?))).ok();
        let built = about(&self.built().join(self.library()))?;
        let files = std::fs::read_dir(self.calls()).ok()?.flatten().map(|entry| entry.path());
        let calls = files.filter_map(|file| Some((file.clone(), Call::read(&file)?)));
        let mut fitting = calls.filter(|(_, call)| {
            let made = call.after("--out-dir").map(|folder| Path::new(folder).join(self.library()));
            call.kind() == Some(kind) && made.and_then(|file| about(&file)) == Some(built)
        });
        // With two it is not clear which. Then Cargo goes on making the calls.
        let found = fitting.next()?;
        fitting.next().is_none().then_some(found)
    }

    fn cargo(&self, kind: &str, is_first: bool) -> Result<Command, String> {
        let mut cargo = Command::new("cargo");
        cargo
            .current_dir(&self.project.dir)
            .args(["rustc", "-p", &self.project.package, "--lib", "--crate-type", kind, "--target", self.target])
            // The first time everything is compiled once more, which takes a while.
            .args((!is_first).then_some("--quiet"))
            .arg("--config")
            .arg(settings::write(self.project, Build::Debug)?);
        self.surround(&mut cargo)?;
        // Another one that the user has set is not replaced. Then Cargo makes every call.
        if std::env::var_os(WRAPPER).is_none()
            && let Ok(own) = std::env::current_exe()
        {
            cargo.env(WRAPPER, own).env(RECORD, self.calls());
        }
        // Nobody reads the debug information of these libraries. On a Mac it leaves hundreds of files behind each time.
        cargo.args(["--", "-C", "debuginfo=0", "-C", "split-debuginfo=off"]);
        for option in self.link {
            cargo.args(["-C", &format!("link-arg={option}")]);
        }
        Ok(cargo)
    }

    fn surround(&self, command: &mut Command) -> Result<(), String> {
        command.env("CARGO_TARGET_DIR", self.folder()).envs(self.project.build_env());
        (self.prepare)(command)
    }

    /// Compiles the base. `None` if the code has a mistake.
    fn base(&self) -> Result<Option<PathBuf>, String> {
        let base = self.built().join(format!("libuxide_base.{}", self.ending));
        let name = if self.ending == "so" { "libuxide_base.so".to_string() } else { base.display().to_string() };
        let mut cargo = self.cargo("dylib", true)?;
        // Another identity than the app that takes from it.
        cargo.args(["-C", "metadata=uxide-base", "-C", &format!("link-arg={}{name}", self.name)]);
        if !succeeds(&mut cargo) {
            return Ok(None);
        }
        // A new file in one step: an app that still runs has the old one open.
        let source = self.built().join(self.library());
        let staging = base.with_extension("new");
        std::fs::copy(&source, &staging).map_err(|error| format!("could not copy {}: {error}", source.display()))?;
        std::fs::rename(&staging, &base).map_err(|error| error.to_string())?;
        Ok(Some(base))
    }

    /// Compiles the newest code of the app and returns the library, or `None` if the code has a mistake.
    /// `is_first` is before a start of the app: then anything may have changed, not only `src/`.
    pub fn compile(&self, is_first: bool) -> Result<Option<PathBuf>, String> {
        let current = self.calls().join(CURRENT);
        if is_first {
            remove(&current)?;
            if self.base()?.is_none() {
                return Ok(None);
            }
            // Before the app itself is built, which has the same name.
            if let Some((_, call)) = self.call_of("dylib") {
                let folders: Vec<String> = call.folders();
                write_if_changed(&self.calls().join("folders"), folders.join("\n").as_bytes())?;
            } else {
                remove(&self.calls().join("folders"))?;
            }
        } else if let Some(call) = Call::read(&current) {
            let made = self.calls().join("made");
            std::fs::create_dir_all(&made).map_err(|error| error.to_string())?;
            let mut command = call.command(&made);
            self.surround(&mut command)?;
            return Ok(succeeds(command.env(BASE, "1")).then(|| made.join(self.library())));
        }
        let mut cargo = self.cargo("cdylib", is_first)?;
        if let Ok(folders) = std::fs::read_to_string(self.calls().join("folders")) {
            let base = self.built().join(format!("libuxide_base.{}", self.ending));
            cargo.env(BASE, "1").arg("--extern").arg(format!("uxide_base={}", base.display()));
            for folder in folders.lines() {
                cargo.arg("-L").arg(format!("dependency={folder}"));
            }
        }
        if !succeeds(&mut cargo) {
            return Ok(None);
        }
        if let Some((file, _)) = self.call_of("cdylib").filter(|(_, call)| call.is_repeatable()) {
            std::fs::copy(file, &current).map_err(|error| error.to_string())?;
        }
        Ok(Some(self.built().join(self.library())))
    }
}

/// Runs the compiler as Cargo has asked, and writes the call down if it is for a library of the app.
pub fn as_compiler(folder: &Path, asked: &[OsString]) -> ExitCode {
    let Some((program, arguments)) = asked.split_first() else { return ExitCode::FAILURE };
    if let Err(error) = record(folder, program, arguments) {
        eprintln!("warning: a change will take longer to load: {error}");
    }
    match Command::new(program).args(arguments).status() {
        Ok(status) if status.success() => ExitCode::SUCCESS,
        Ok(status) => ExitCode::from(status.code().and_then(|code| code.try_into().ok()).unwrap_or(1)),
        Err(error) => {
            eprintln!("error: could not run {}: {error}", program.display());
            ExitCode::FAILURE
        }
    }
}

fn record(folder: &Path, program: &OsString, arguments: &[OsString]) -> Result<(), String> {
    let text = |value: &OsString| value.to_str().map(str::to_string);
    let Some(arguments) = arguments.iter().map(text).collect::<Option<Vec<_>>>() else { return Ok(()) };
    if std::env::var_os("CARGO_PRIMARY_PACKAGE").is_none() {
        return Ok(());
    }
    // Not all of them: a token for a registry must not end up in a file.
    let of_cargo = |name: &str| {
        ["CARGO_PKG_", "CARGO_MANIFEST_"].iter().any(|start| name.starts_with(start))
            || ["CARGO", "CARGO_CRATE_NAME", "CARGO_PRIMARY_PACKAGE", "OUT_DIR"].contains(&name)
    };
    let env = std::env::vars_os().filter_map(|(name, value)| Some((text(&name)?, text(&value)?)));
    let Some(program) = text(program) else { return Ok(()) };
    let call = Call {
        program,
        folder: std::env::current_dir().map_err(|error| error.to_string())?,
        arguments,
        env: env.filter(|(name, _)| of_cargo(name)).collect(),
    };
    if !matches!(call.kind(), Some("dylib" | "cdylib")) {
        return Ok(());
    }
    // One for each build that Cargo keeps apart.
    let mut place = DefaultHasher::new();
    call.after("--out-dir").hash(&mut place);
    call.kind().hash(&mut place);
    let contents = serde_json::to_vec(&call).map_err(|error| error.to_string())?;
    write_if_changed(&folder.join(format!("{:016x}.json", place.finish())), &contents)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(arguments: &[&str], env: &[(&str, &str)]) -> Call {
        Call {
            program: "rustc".into(),
            folder: ".".into(),
            arguments: arguments.iter().map(ToString::to_string).collect(),
            env: env.iter().map(|(name, value)| (name.to_string(), value.to_string())).collect(),
        }
    }

    #[test]
    fn finds_the_folders_of_the_libraries_that_the_app_names() {
        let call = call(&["--extern", "a=/x/liba.rlib", "--extern", "b=/y/libb.rlib", "--extern", "b=/y/libb.so"], &[]);
        assert_eq!(call.folders(), ["/x", "/y"]);
    }

    #[test]
    fn repeats_a_call_without_the_messages_for_cargo() {
        let call = call(&["src/lib.rs", "--error-format=json", "--json=artifacts", "--out-dir", "/out"], &[]);
        assert!(call.is_repeatable());
        let command = call.command(Path::new("/made"));
        let arguments: Vec<_> = command.get_args().filter(|argument| *argument != "--color=always").collect();
        assert_eq!(arguments, ["src/lib.rs", "--out-dir", "/made"]);
    }

    #[test]
    fn leaves_an_app_with_a_build_script_to_cargo() {
        assert!(!call(&["--out-dir", "/out"], &[("OUT_DIR", "/made")]).is_repeatable());
    }
}
