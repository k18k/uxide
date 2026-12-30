//! The processors that an app for Linux is built for, and the libraries it is linked with.
//!
//! An app that is linked with the libraries of a new system does not start on an older one. So an
//! app to ship is linked with those of Ubuntu 22.04, which this downloads once, as the NDK does it
//! for Android. Nothing of them gets into the app: it uses those of the computer it runs on.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Deserialize;

use super::sha256;
use crate::util::{ensure_target, output, remove_folder};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Processor {
    #[serde(rename = "x86_64")]
    X86,
    /// Laptops and small computers with ARM, 64 bits.
    Aarch64,
    /// Older ones with 32 bits.
    Armv7,
}

pub const ALL: [Processor; 3] = [Processor::X86, Processor::Aarch64, Processor::Armv7];

impl Processor {
    pub fn name(self) -> &'static str {
        match self {
            Processor::X86 => "x86_64",
            Processor::Aarch64 => "aarch64",
            Processor::Armv7 => "armv7",
        }
    }

    /// Reads `x86_64,aarch64` or `all`.
    pub fn read(names: &str) -> Result<Vec<Processor>, String> {
        if names == "all" {
            return Ok(ALL.to_vec());
        }
        let mut found = Vec::new();
        for name in names.split(',').map(str::trim) {
            let known = ALL.into_iter().find(|processor| processor.name() == name);
            let one = known.ok_or_else(|| {
                format!("`{name}` is not an architecture of `--arch`: there are x86_64, aarch64, armv7 and all")
            })?;
            if !found.contains(&one) {
                found.push(one);
            }
        }
        Ok(found)
    }

    /// That of this computer.
    pub fn own() -> Result<Processor, String> {
        let name = if std::env::consts::ARCH == "arm" { "armv7" } else { std::env::consts::ARCH };
        ALL.into_iter().find(|processor| processor.name() == name).ok_or_else(|| {
            format!("say with `--arch` what to build for: there is no build for {name}, that of this computer")
        })
    }

    pub fn target(self) -> &'static str {
        match self {
            Processor::X86 => "x86_64-unknown-linux-gnu",
            Processor::Aarch64 => "aarch64-unknown-linux-gnu",
            Processor::Armv7 => "armv7-unknown-linux-gnueabihf",
        }
    }

    /// The name of its folders in Debian, and for Clang.
    fn folder(self) -> &'static str {
        match self {
            Processor::X86 => "x86_64-linux-gnu",
            Processor::Aarch64 => "aarch64-linux-gnu",
            Processor::Armv7 => "arm-linux-gnueabihf",
        }
    }

    /// The server, and then a digest and a path for each package. `scripts/gtk-libraries.py` writes it.
    fn packages(self) -> &'static str {
        match self {
            Processor::X86 => include_str!("../../templates/gtk/x86_64.txt"),
            Processor::Aarch64 => include_str!("../../templates/gtk/aarch64.txt"),
            Processor::Armv7 => include_str!("../../templates/gtk/armv7.txt"),
        }
    }
}

fn is_there(program: &str) -> bool {
    Command::new(program).arg("--version").output().is_ok_and(|answer| answer.status.success())
}

/// What is missing to link with the downloaded libraries.
pub fn missing_tools() -> Option<String> {
    let missing: Vec<_> =
        ["clang", "ld.lld", "pkg-config", "curl", "zstd"].into_iter().filter(|tool| !is_there(tool)).collect();
    (!missing.is_empty()).then(|| {
        format!(
            "{} missing. Ubuntu and Debian: `sudo apt install clang lld pkg-config curl zstd`. Fedora: `sudo dnf install \
             clang lld pkgconf curl zstd`. Arch: `sudo pacman -S clang lld pkgconf curl zstd`",
            missing.join(", ") + if missing.len() == 1 { " is" } else { " are" }
        )
    })
}

/// The folder with the libraries for a processor. Downloads them the first time.
fn libraries(processor: Processor) -> Result<PathBuf, String> {
    let list = processor.packages();
    let cache = std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from).filter(|folder| folder.is_absolute());
    let home = || Some(PathBuf::from(std::env::var_os("HOME")?).join(".cache"));
    let cache = cache.or_else(home).ok_or("neither HOME nor XDG_CACHE_HOME is set")?.join("uxide/gtk");
    // Another list is another folder.
    let folder = cache.join(format!("{}-{}", processor.name(), &sha256::hex(list.as_bytes())[..12]));
    if folder.is_dir() {
        return Ok(folder);
    }
    println!("Downloading the libraries for {}, once…", processor.name());
    // Nobody finds it before it is whole.
    let begun = cache.join(format!("{}-{}.new", processor.name(), std::process::id()));
    remove_folder(&begun)?;
    let made = fill(&begun, processor);
    let done = made.and_then(|()| {
        std::fs::rename(&begun, &folder).or_else(|error| {
            // Another build may have been faster.
            if folder.is_dir() { Ok(()) } else { Err(format!("{}: {error}", folder.display())) }
        })
    });
    let _ = remove_folder(&begun);
    done.map(|()| folder)
}

fn fill(folder: &Path, processor: Processor) -> Result<(), String> {
    let downloads = folder.join("packages");
    std::fs::create_dir_all(&downloads).map_err(|error| error.to_string())?;
    let mut lines = processor.packages().lines();
    let server = lines.next().unwrap_or_default();
    let packages: Vec<_> = lines.filter_map(|line| line.split_once(' ')).collect();
    let file_of = |path: &str| downloads.join(path.rsplit('/').next().unwrap_or(path));
    let mut wanted = String::new();
    for (_, path) in &packages {
        wanted += &format!("url = \"{server}/{path}\"\noutput = \"{}\"\n", file_of(path).display());
    }
    let order = folder.join("downloads.txt");
    std::fs::write(&order, wanted).map_err(|error| error.to_string())?;
    let mut curl = Command::new("curl");
    // Without the second one a connection that breaks is not tried again.
    curl.args(["--retry", "5", "--retry-all-errors"]);
    curl.args(["--silent", "--show-error", "--fail", "--location", "--parallel", "--config"]);
    output(curl.arg(&order))?;
    for (digest, path) in packages {
        let file = file_of(path);
        let contents = std::fs::read(&file).map_err(|error| format!("{}: {error}", file.display()))?;
        if sha256::hex(&contents) != digest {
            return Err(format!("{server}/{path} is not what it was: its digest is another one"));
        }
        unpack(&contents, folder).map_err(|error| format!("{}: {error}", file.display()))?;
    }
    remove_folder(&downloads)?;
    // It names the loader by a link that is left out.
    let (libraries, at) = (folder.join("lib").join(processor.folder()), format!("/lib/{}", processor.folder()));
    let loader = std::fs::read_dir(&libraries).map_err(|error| error.to_string())?.flatten();
    let mut loader = loader.map(|entry| entry.file_name().to_string_lossy().into_owned());
    let loader = loader.find(|name| name.starts_with("ld-linux")).ok_or("no loader for programs in the libraries")?;
    let script = format!("GROUP ( {at}/libc.so.6 /usr{at}/libc_nonshared.a AS_NEEDED ( {at}/{loader} ) )\n");
    std::fs::write(folder.join("usr/lib").join(processor.folder()).join("libc.so"), script)
        .map_err(|error| error.to_string())
}

/// Unpacks a Debian package: an archive of `ar` with an archive of `tar` in it.
fn unpack(package: &[u8], folder: &Path) -> Result<(), String> {
    let (name, data) = members(package).find(|(name, _)| name.starts_with("data.tar")).ok_or("no files in it")?;
    let how = match name.rsplit('.').next() {
        Some("zst") => "--zstd",
        Some("xz") => "--xz",
        _ => "--gzip",
    };
    let file = folder.join("data.tar");
    std::fs::write(&file, data).map_err(|error| error.to_string())?;
    // Links like `libz.so -> /lib/…/libz.so.1` would lead out of the folder. A file for the linker,
    // which looks for such a path inside of it, does the same.
    let list = output(Command::new("tar").args([how, "-tvf"]).arg(&file))?;
    let links: Vec<_> = list.lines().filter_map(link_to_outside).collect();
    let mut tar = Command::new("tar");
    tar.args([how, "-xf"]).arg(&file).arg("-C").arg(folder).args(["--no-same-owner", "--no-same-permissions"]);
    // Programs and texts are of no use for a linker.
    tar.args(["--exclude=./usr/bin", "--exclude=./usr/share/doc", "--exclude=./usr/share/man", "--exclude=./etc"]);
    tar.args(["--exclude=./usr/share/locale", "--exclude=./var", "--exclude=./usr/share/gtk-doc"]);
    tar.args(links.iter().map(|(name, _)| format!("--exclude={name}")));
    output(&mut tar)?;
    for (name, to) in links {
        if name.starts_with("./usr/lib/") && name.ends_with(".so") {
            let place = folder.join(name);
            std::fs::create_dir_all(place.parent().unwrap_or(folder)).map_err(|error| error.to_string())?;
            std::fs::write(place, format!("INPUT ( {to} )\n")).map_err(|error| error.to_string())?;
        }
    }
    std::fs::remove_file(file).map_err(|error| error.to_string())
}

/// The name and the target of a link in a line of `tar -tv`, if it means a place of the system.
fn link_to_outside(line: &str) -> Option<(&str, &str)> {
    let (about, to) = line.split_once(" -> ")?;
    (line.starts_with('l') && to.starts_with('/')).then_some((about.rsplit(' ').next()?, to))
}

/// The files in an archive of `ar`.
fn members(archive: &[u8]) -> impl Iterator<Item = (String, &[u8])> {
    let mut place = 8;
    std::iter::from_fn(move || {
        let head = archive.get(place..place + 60)?;
        let text = |from: usize, to: usize| String::from_utf8_lossy(&head[from..to]).trim().to_string();
        let size: usize = text(48, 58).parse().ok()?;
        let data = archive.get(place + 60..place + 60 + size)?;
        place += 60 + size + size % 2;
        Some((text(0, 16).trim_end_matches('/').to_string(), data))
    })
}

/// Makes Cargo build for a processor with its downloaded libraries. Returns the flags for the
/// compiler, which belong beside those of the app.
pub fn aim(command: &mut Command, processor: Processor) -> Result<Vec<String>, String> {
    if let Some(missing) = missing_tools() {
        return Err(missing);
    }
    let target = processor.target();
    ensure_target(target)?;
    let folder = libraries(processor)?;
    command.args(["--target", target]);
    command.env(format!("CARGO_TARGET_{}_LINKER", target.to_uppercase().replace('-', "_")), "clang");
    let (usual, shared) = (format!("usr/lib/{}/pkgconfig", processor.folder()), "usr/share/pkgconfig");
    let places = std::env::join_paths([folder.join(usual), folder.join(shared)]).map_err(|error| error.to_string())?;
    // Only from there: a library of this computer would be a newer one, or for another processor.
    command.env("PKG_CONFIG_ALLOW_CROSS", "1").env("PKG_CONFIG_SYSROOT_DIR", &folder).env("PKG_CONFIG_LIBDIR", places);
    command.env_remove("PKG_CONFIG_PATH");
    let links = [
        format!("--target={}", processor.folder()),
        format!("--sysroot={}", folder.display()),
        "-fuse-ld=lld".to_string(),
        // Clang of some systems looks elsewhere on its own.
        format!("-L{}", folder.join("usr/lib").join(processor.folder()).display()),
        format!("-L{}", folder.join("lib").join(processor.folder()).display()),
    ];
    Ok(links.into_iter().map(|link| format!("-Clink-arg={link}")).collect())
}

/// Takes the names of functions out of a program for any processor.
pub fn strip(program: &Path, processor: Processor) -> bool {
    let own = format!("{}-strip", processor.folder());
    ["llvm-strip", &own, "strip"].iter().any(|tool| {
        let done = Command::new(tool).arg(program).output();
        done.is_ok_and(|done| done.status.success())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn architectures_are_read_by_their_names() {
        assert_eq!(Processor::read("aarch64, x86_64,aarch64").unwrap(), [Processor::Aarch64, Processor::X86]);
        assert_eq!(Processor::read("all").unwrap().len(), 3);
        assert!(Processor::read("arm64").unwrap_err().contains("aarch64"));
    }

    #[test]
    fn links_out_of_the_folder_are_found() {
        let line = |to: &str| format!("lrwxrwxrwx root/root 0 2022-03-04 02:54 ./usr/lib/a/libz.so -> {to}");
        assert_eq!(link_to_outside(&line("/lib/a/libz.so.1")), Some(("./usr/lib/a/libz.so", "/lib/a/libz.so.1")));
        assert_eq!(link_to_outside(&line("libz.so.1")), None);
        assert_eq!(link_to_outside("-rw-r--r-- root/root 5 2022-03-04 02:54 ./a"), None);
    }

    #[test]
    fn every_list_has_the_libraries_with_their_digests() {
        for processor in ALL {
            let list = processor.packages();
            assert!(list.starts_with("http"));
            for wanted in ["libgtk-4-dev_", "libsoup-3.0-dev_", "libsqlite3-dev_", "libc6-dev_", "libgcc-11-dev_"] {
                assert!(list.contains(wanted), "{wanted} for {}", processor.name());
            }
            assert!(list.lines().skip(1).all(|line| line.split(' ').next().is_some_and(|digest| digest.len() == 64)));
        }
    }
}
