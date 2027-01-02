//! The `uxpdf` command: builds documents into a program or a module.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

const HELP: &str = "\
Usage: uxpdf <command>

  new <folder> [--template <name>]
        Create a project with a document and data for it. The templates are
        invoice, monthly_report, letter, ticket, certificate and resume.

  build cli [--out <folder>]
        Build the project into one program that makes its documents from data in
        a file, in an argument or from another command.

  build wasm [--out <folder>]
        Build it into a WebAssembly module with a JavaScript file that has a
        function for each document. For browsers, Node, Deno and Bun.

  The result is in `dist` without --out.
";
const MODULE: &str = include_str!("module.js");

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let done = match words[..] {
        ["new", folder] => new(Path::new(folder), "invoice"),
        ["new", folder, "--template", template] | ["new", "--template", template, folder] => {
            new(Path::new(folder), template)
        }
        ["build", "cli"] => cli(Path::new("dist")),
        ["build", "cli", "--out", folder] => cli(Path::new(folder)),
        ["build", "wasm"] => wasm(Path::new("dist")),
        ["build", "wasm", "--out", folder] => wasm(Path::new(folder)),
        ["--version" | "-V"] => {
            println!("uxpdf {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        [] | ["--help" | "-h" | "help"] => {
            print!("{HELP}");
            Ok(())
        }
        _ => Err(format!("unknown command\n\n{HELP}")),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("error: {}", why.trim_end());
            ExitCode::FAILURE
        }
    }
}

fn write(path: &Path, content: impl AsRef<[u8]>) -> Result<(), String> {
    std::fs::write(path, content).map_err(|error| format!("could not write {}: {error}", path.display()))
}

fn folder(path: &Path) -> Result<(), String> {
    std::fs::create_dir_all(path).map_err(|error| format!("could not create {}: {error}", path.display()))
}

macro_rules! templates {
    ($($name:literal)*) => {
        [$(($name, include_str!(concat!("../templates/", $name, ".rs")), include_str!(concat!("../templates/", $name, ".json")))),*]
    };
}

/// The version of uxv for a new project.
const UXV: &str = "0.2";

const TEMPLATES: [(&str, &str, &str); 6] =
    templates! { "invoice" "monthly_report" "letter" "ticket" "certificate" "resume" };

fn new(path: &Path, template: &str) -> Result<(), String> {
    let names: Vec<&str> = TEMPLATES.iter().map(|(name, ..)| *name).collect();
    let found = TEMPLATES.iter().find(|(name, ..)| *name == template.replace('-', "_"));
    let (_, code, data) = found.ok_or(format!("there is no template `{template}`, only: {}", names.join(", ")))?;
    let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
    let is_name = |letter: char| letter.is_ascii_lowercase() || letter.is_ascii_digit() || matches!(letter, '-' | '_');
    if !name.starts_with(|first: char| first.is_ascii_lowercase()) || !name.chars().all(is_name) {
        return Err("the name needs small letters, digits, `-` and `_`, with a letter first".into());
    }
    if path.exists() {
        return Err(format!("{} exists already", path.display()));
    }
    folder(&path.join("src"))?;
    let version = env!("CARGO_PKG_VERSION");
    let manifest = format!(
        "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\n\
         uxpdf = \"{version}\"\nuxv = \"{UXV}\"\n\n\
         # A project of its own, also inside of another one.\n[workspace]\n"
    );
    write(&path.join("Cargo.toml"), manifest)?;
    write(&path.join("src/main.rs"), code)?;
    write(&path.join("input.json"), data)?;
    write(&path.join(".gitignore"), "target/\ndist/\n*.pdf\n")?;
    println!("Created {name}. Try it:\n\n    cd {}\n    cargo run -- input.json", path.display());
    Ok(())
}

/// Builds the project and gives the file of its program.
fn build(more: &[&str]) -> Result<PathBuf, String> {
    let mut cargo = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    cargo.args(["build", "--release", "--message-format=json-render-diagnostics"]).args(more);
    // Small matters more here than the last bit of speed.
    for (name, value) in [("LTO", "true"), ("STRIP", "true"), ("CODEGEN_UNITS", "1"), ("PANIC", "abort")] {
        cargo.env(format!("CARGO_PROFILE_RELEASE_{name}"), value);
    }
    let output = cargo.stderr(Stdio::inherit()).output().map_err(|error| format!("could not start cargo: {error}"))?;
    if !output.status.success() {
        return Err("the build failed, see above".into());
    }
    let mut found = None;
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let Ok(message) = uxv::Json::parse(line) else { continue };
        let kinds = message.get("target").and_then(|target| target.get("kind")).map_or(&[][..], uxv::Json::items);
        let is_program = kinds.iter().any(|kind| kind.as_text() == Some("bin"));
        let is_artifact = message.get("reason").and_then(uxv::Json::as_text) == Some("compiler-artifact");
        if is_artifact && is_program {
            let files = message.get("filenames").map_or(&[][..], uxv::Json::items);
            let mut files = files.iter().filter_map(uxv::Json::as_text).map(PathBuf::from);
            found = files.find(|file| !file.extension().is_some_and(|end| end == "js")).or(found);
        }
    }
    found.ok_or("the project has no program: put `uxpdf::generators!(…)` into src/main.rs".into())
}

fn size(path: &Path) -> String {
    let bytes = std::fs::metadata(path).map_or(0, |data| data.len());
    format!("{}, {:.1} MB", path.display(), bytes as f64 / 1e6)
}

fn copy(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::copy(from, to).map(|_| ()).map_err(|error| format!("could not write {}: {error}", to.display()))
}

fn cli(out: &Path) -> Result<(), String> {
    let program = build(&[])?;
    folder(out)?;
    let to = out.join(program.file_name().unwrap_or_default());
    copy(&program, &to)?;
    println!("{}", size(&to));
    Ok(())
}

fn wasm(out: &Path) -> Result<(), String> {
    const TARGET: &str = "wasm32-unknown-unknown";
    // Without rustup, the build itself says what is missing.
    let _ = Command::new("rustup").args(["target", "add", TARGET]).stderr(Stdio::null()).status();
    let program = build(&["--target", TARGET])?;
    let code = std::fs::read(&program).map_err(|error| error.to_string())?;
    let names = section(&code, "uxpdf").ok_or("the module cannot be read")?;
    // `-` cannot stand in a name of JavaScript.
    let names: Vec<String> = String::from_utf8_lossy(&names).lines().map(|name| name.replace('-', "_")).collect();
    let first = names.first().ok_or("the project makes no documents: add `uxpdf::generators!(…)` to src/main.rs")?;
    if let Some(name) = names.iter().enumerate().find(|(at, name)| *name == "init" || names[..*at].contains(name)) {
        return Err(format!(
            "two functions of the module would be called `{}`: give the document another name",
            name.1
        ));
    }
    folder(out)?;
    let module = program.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let mut script = MODULE.replace("DOCUMENT", first).replace("MODULE", &module);
    let mut types = String::from(
        "/** The data of a document: an object becomes JSON, a string and bytes stay as they are. */\n\
         export type Input = object | string | Uint8Array | ArrayBuffer;\n\
         /** Loads the module from somewhere else. Not needed otherwise. */\n\
         export function init(source: BufferSource | Response | WebAssembly.Module | Promise<BufferSource | Response | WebAssembly.Module>): Promise<void>;\n",
    );
    // Exported under another name, since `name` may mean something in JavaScript.
    for (index, name) in names.iter().enumerate() {
        script += &format!(
            "\nconst document{index} = (input) => make({index}, input);\nexport {{ document{index} as {name} }};\n"
        );
        types += &format!(
            "declare function document{index}(input?: Input): Promise<Uint8Array>;\nexport {{ document{index} as {name} }};\n"
        );
    }
    copy(&program, &out.join(format!("{module}.wasm")))?;
    write(&out.join(format!("{module}.js")), script)?;
    write(&out.join(format!("{module}.d.ts")), types)?;
    println!(
        "{}\n{}: {}",
        size(&out.join(format!("{module}.wasm"))),
        out.join(format!("{module}.js")).display(),
        names.join(", ")
    );
    Ok(())
}

/// What a WebAssembly module has in its own sections of this name. `None` if it is damaged.
fn section(code: &[u8], name: &str) -> Option<Vec<u8>> {
    fn number(code: &[u8], at: &mut usize) -> Option<usize> {
        let (mut value, mut shift) = (0, 0);
        loop {
            let byte = *code.get(*at)?;
            *at += 1;
            value |= usize::from(byte & 0x7F) << shift;
            shift += 7;
            if byte & 0x80 == 0 || shift > 28 {
                return Some(value);
            }
        }
    }
    let mut found = Vec::new();
    let mut at = 8;
    while at < code.len() {
        let kind = code[at];
        at += 1;
        let length = number(code, &mut at)?;
        let end = at + length;
        if kind == 0 {
            let length = number(code, &mut at)?;
            if code.get(at..at + length)? == name.as_bytes() {
                found.extend(code.get(at + length..end)?);
            }
        }
        at = end;
    }
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Or what it creates does not compile: both have to use the same uxv.
    #[test]
    fn a_new_project_takes_the_uxv_that_this_version_uses() {
        let own = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml")).unwrap();
        let used = own.lines().find(|line| line.starts_with("uxv = ")).unwrap();
        assert!(used.contains(&format!("version = \"{UXV}.")), "{used}");
    }

    #[test]
    fn the_names_of_the_documents_are_read_from_the_module() {
        let module = b"\0asm\x01\0\0\0\x01\x01\0\0\x0a\x05uxpdfab\nc\0\x03\x01xy";
        assert_eq!(section(module, "uxpdf").unwrap(), b"ab\nc");
        assert_eq!(section(&module[..15], "uxpdf"), None);
    }
}
