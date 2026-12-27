//! The editor of the page, Monaco from VS Code. It is downloaded once, checked,
//! and served from here, so that a visitor's browser asks nobody else.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const VERSION: &str = "0.58.0";
/// Of the package on npm. A new version needs a new one.
const SHA512: &str = "2e3e6195f4f8cdd3391921bd5714c7b255a7c226c606f3ba77d32affef7399bd\
                      4291366789be3eb806542a5d7383eb4c1d1818d8e19ac7a847299341b65751d6";

pub struct Monaco {
    folder: PathBuf,
}

impl Monaco {
    pub fn new(data: &Path) -> Result<Self, String> {
        let folder = data.join(format!("monaco-{VERSION}"));
        if !folder.join("vs/loader.js").is_file() {
            println!("Downloading the editor, Monaco {VERSION}…");
            download(data, &folder)?;
        }
        Ok(Monaco { folder })
    }

    /// Where the page finds it. The version in it lets browsers keep the files.
    pub fn address() -> String {
        format!("/monaco/{VERSION}/vs")
    }

    /// A file by the rest of its address, such as `0.58.0/vs/loader.js`.
    pub fn file(&self, path: &str) -> Option<(&'static str, Vec<u8>)> {
        let path = path.strip_prefix(VERSION)?.strip_prefix('/')?;
        if !path.split('/').all(crate::http::is_plain_name) {
            return None;
        }
        let kind = match path.rsplit('.').next()? {
            "js" => "text/javascript; charset=utf-8",
            "css" => "text/css; charset=utf-8",
            "ttf" => "font/ttf",
            _ => return None,
        };
        Some((kind, std::fs::read(self.folder.join(path)).ok()?))
    }
}

fn run(program: &str, arguments: &[&str], folder: &Path) -> Result<String, String> {
    let answer = Command::new(program).args(arguments).current_dir(folder).stdin(Stdio::null()).output();
    let answer = answer.map_err(|error| format!("{program}: {error}"))?;
    if !answer.status.success() {
        return Err(format!("{program}: {}", String::from_utf8_lossy(&answer.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&answer.stdout).into_owned())
}

fn download(data: &Path, folder: &Path) -> Result<(), String> {
    const PACKAGE: &str = "monaco.tgz";
    let text = |error: std::io::Error| format!("{}: {error}", data.display());
    let address = format!("https://registry.npmjs.org/monaco-editor/-/monaco-editor-{VERSION}.tgz");
    run("curl", &["-fsSL", "--max-time", "300", "-o", PACKAGE, &address], data)?;
    // Linux has the first one, a Mac the second.
    let sum = run("sha512sum", &[PACKAGE], data).or_else(|_| run("shasum", &["-a", "512", PACKAGE], data))?;
    if sum.split_whitespace().next() != Some(SHA512) {
        return Err("the package of Monaco is not the one that was expected".into());
    }
    // Under another name until it is whole.
    let half = data.join("monaco-half");
    let _ = std::fs::remove_dir_all(&half);
    std::fs::create_dir_all(&half).map_err(text)?;
    let wanted = ["package/min/vs", "package/LICENSE", "package/ThirdPartyNotices.txt"];
    run("tar", &[&["xzf", "../monaco.tgz"], &wanted[..]].concat(), &half)?;
    std::fs::rename(half.join("package/min/vs"), half.join("vs")).map_err(text)?;
    std::fs::rename(&half, folder).map_err(text)?;
    std::fs::remove_file(data.join(PACKAGE)).map_err(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_files_of_the_editor_are_served() {
        let folder = std::env::temp_dir().join(format!("monaco-test-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("vs")).unwrap();
        std::fs::write(folder.join("vs/loader.js"), "x").unwrap();
        std::fs::write(folder.join("vs/secret.txt"), "x").unwrap();
        let monaco = Monaco { folder };
        let at = |path: &str| monaco.file(&format!("{VERSION}/{path}")).is_some();
        assert!(at("vs/loader.js"));
        assert!(!at("vs/secret.txt") && !at("vs/../vs/loader.js") && !at("vs//loader.js"));
        assert!(monaco.file("0.1.0/vs/loader.js").is_none());
    }
}
