//! Packages for the systems that people install programs with: `.deb`, `.rpm` and the one of pacman.
//! They are made here, so that each can be built on any of these systems.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::processor::Processor;
use super::program::Needs;
use super::sha256;
use crate::util::{output, remove_folder};

/// What the packages say about the app.
pub struct About {
    pub id: String,
    pub version: String,
    pub build: u32,
    pub summary: String,
    pub description: String,
    pub license: String,
    pub developer: String,
    pub homepage: Option<String>,
    /// In seconds since 1970.
    pub time: u64,
}

/// A library, and the package that has it in Debian and in Arch. Fedora and openSUSE find it by the
/// name of the library.
const LIBRARIES: [(&str, &str, &str); 17] = [
    ("libgtk-4.so.1", "libgtk-4-1 (>= 4.6)", "gtk4"),
    ("libsoup-3.0.so.0", "libsoup-3.0-0", "libsoup3"),
    // Debian 13 and Ubuntu 24.04 have given it another name.
    ("libglib-2.0.so.0", "libglib2.0-0t64 | libglib2.0-0", "glib2"),
    ("libgobject-2.0.so.0", "libglib2.0-0t64 | libglib2.0-0", "glib2"),
    ("libgio-2.0.so.0", "libglib2.0-0t64 | libglib2.0-0", "glib2"),
    ("libgmodule-2.0.so.0", "libglib2.0-0t64 | libglib2.0-0", "glib2"),
    ("libpango-1.0.so.0", "libpango-1.0-0", "pango"),
    ("libpangocairo-1.0.so.0", "libpangocairo-1.0-0", "pango"),
    ("libcairo.so.2", "libcairo2", "cairo"),
    ("libcairo-gobject.so.2", "libcairo-gobject2", "cairo"),
    ("libgraphene-1.0.so.0", "libgraphene-1.0-0", "graphene"),
    ("libgdk_pixbuf-2.0.so.0", "libgdk-pixbuf-2.0-0", "gdk-pixbuf2"),
    ("libfontconfig.so.1", "libfontconfig1", "fontconfig"),
    ("libsqlite3.so.0", "libsqlite3-0", "sqlite"),
    ("libgcc_s.so.1", "libgcc-s1", "gcc-libs"),
    ("libharfbuzz.so.0", "libharfbuzz0b", "harfbuzz"),
    ("libz.so.1", "zlib1g", "zlib"),
];

/// Parts of glibc, which has one entry of its own.
fn is_glibc(library: &str) -> bool {
    ["libc.so", "libm.so", "libdl.so", "libpthread.so", "librt.so", "ld-linux"]
        .iter()
        .any(|own| library.starts_with(own))
}

/// The packages that some modules want besides, for Debian, for Fedora and for Arch.
fn wishes(needs: &Needs) -> Vec<(&'static str, &'static str, &'static str)> {
    let all = [
        ("libgstreamer-1.0.so.0", "gstreamer1.0-plugins-good", "gstreamer1-plugins-good", "gst-plugins-good"),
        ("libgstreamer-1.0.so.0", "gstreamer1.0-libav", "gstreamer1-plugin-libav", "gst-libav"),
        ("libzbar.so.0", "libzbar0", "zbar", "zbar"),
        ("libwebkitgtk-6.0.so.4", "libwebkitgtk-6.0-4", "webkitgtk6.0", "webkitgtk-6.0"),
    ];
    all.into_iter()
        .filter(|(own, ..)| needs.later.contains(own))
        .map(|(_, one, two, three)| (one, two, three))
        .collect()
}

/// The entries for the libraries, without doubles. Says which library it does not know.
fn entries(needs: &Needs, of: impl Fn(&(&str, &'static str, &'static str)) -> &'static str) -> Vec<&'static str> {
    let mut found: Vec<&'static str> = Vec::new();
    for library in needs.libraries.iter().filter(|library| !is_glibc(library)) {
        match LIBRARIES.iter().find(|(own, ..)| own == library) {
            Some(known) if !found.contains(&of(known)) => found.push(of(known)),
            Some(_) => {}
            None => println!("The packages do not say that the app needs {library}: add it by hand."),
        }
    }
    found
}

/// A name that all three allow.
fn name(about: &About) -> String {
    let letter = |letter: char| if letter.is_ascii_alphanumeric() || letter == '.' { letter } else { '-' };
    about.id.to_lowercase().chars().map(letter).collect()
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// How `tar` puts files into a package: they belong to the system, and everybody can read them.
fn tar(about: &About) -> Command {
    let mut tar = Command::new("tar");
    tar.args(["--format=gnu", "--sort=name", "--owner=root:0", "--group=root:0", "--mode=u+rwX,go+rX,go-w"]);
    tar.arg(format!("--mtime=@{}", about.time));
    tar
}

fn fail(path: &Path) -> impl Fn(std::io::Error) -> String + '_ {
    move |error| format!("{}: {error}", path.display())
}

/// `.tar.gz` with `bin` and `share`, to unpack into `/usr/local`.
pub fn archive(app: &Path, file: &Path, about: &About) -> Result<(), String> {
    output(tar(about).arg("-czf").arg(file).arg("-C").arg(app).args(["bin", "share"])).map(drop)
}

/// A folder for what a package says about itself.
fn beside(file: &Path) -> Result<PathBuf, String> {
    let folder = file.with_extension("parts");
    remove_folder(&folder)?;
    std::fs::create_dir_all(&folder).map_err(fail(&folder))?;
    Ok(folder)
}

/// For Debian, Ubuntu, Mint and others.
pub fn deb(app: &Path, file: &Path, about: &About, needs: &Needs, processor: Processor) -> Result<(), String> {
    let architecture = match processor {
        Processor::X86 => "amd64",
        Processor::Aarch64 => "arm64",
        Processor::Armv7 => "armhf",
    };
    let mut depends = vec![format!("libc6 (>= {}.{})", needs.glibc.0, needs.glibc.1)];
    depends.extend(entries(needs, |known| known.1).into_iter().map(String::from));
    let size: u64 = files(app)?.iter().map(|entry| entry.size).sum();
    let mut control = format!(
        "Package: {}\nVersion: {}\nArchitecture: {architecture}\nMaintainer: {}\nInstalled-Size: {}\nDepends: {}\n",
        name(about),
        // What comes after `~` is older than the same without it.
        format_args!("{}-{}", about.version.replace('-', "~"), about.build),
        one_line(&about.developer),
        size.div_ceil(1024),
        depends.join(", "),
    );
    let wishes: Vec<_> = wishes(needs).iter().map(|wish| wish.0).collect();
    if !wishes.is_empty() {
        control += &format!("Recommends: {}\n", wishes.join(", "));
    }
    if let Some(homepage) = &about.homepage {
        control += &format!("Homepage: {}\n", one_line(homepage));
    }
    let lines =
        about.description.lines().map(|line| if line.trim().is_empty() { " .".into() } else { format!(" {line}") });
    control += &format!("Section: misc\nPriority: optional\nDescription: {}\n", one_line(&about.summary));
    control += &lines.map(|line| line + "\n").collect::<String>();

    let folder = beside(file)?;
    std::fs::write(folder.join("control"), control).map_err(fail(&folder))?;
    let (first, second) = (folder.join("control.tar.gz"), folder.join("data.tar.gz"));
    output(tar(about).arg("-czf").arg(&first).arg("-C").arg(&folder).arg("./control"))?;
    let place = "--transform=s,^,./usr/,";
    output(tar(about).arg("-czf").arg(&second).arg("-C").arg(app).args([place, "bin", "share"]))?;
    let mut package = b"!<arch>\n".to_vec();
    let mut add = |name: &str, contents: &[u8]| {
        package.extend(format!("{name:<16}{:<12}0     0     100644  {:<10}`\n", about.time, contents.len()).bytes());
        package.extend(contents);
        if contents.len() % 2 == 1 {
            package.push(b'\n');
        }
    };
    add("debian-binary", b"2.0\n");
    add("control.tar.gz", &std::fs::read(&first).map_err(fail(&first))?);
    add("data.tar.gz", &std::fs::read(&second).map_err(fail(&second))?);
    std::fs::write(file, package).map_err(fail(file))?;
    remove_folder(&folder)
}

/// For Arch, Manjaro and EndeavourOS.
pub fn pacman(app: &Path, file: &Path, about: &About, needs: &Needs, processor: Processor) -> Result<(), String> {
    let architecture = if processor == Processor::Armv7 { "armv7h" } else { processor.name() };
    let size: u64 = files(app)?.iter().map(|entry| entry.size).sum();
    let mut info = format!(
        "pkgname = {}\npkgbase = {}\npkgver = {}-{}\npkgdesc = {}\nbuilddate = {}\npackager = {}\nsize = {size}\n\
         arch = {architecture}\nlicense = {}\n",
        name(about),
        name(about),
        // It allows no `-`, and takes letters after a number for something older.
        about.version.replace('-', ""),
        about.build,
        one_line(&about.summary),
        about.time,
        one_line(&about.developer),
        one_line(&about.license),
    );
    if let Some(homepage) = &about.homepage {
        info += &format!("url = {}\n", one_line(homepage));
    }
    info += &format!("depend = glibc>={}.{}\n", needs.glibc.0, needs.glibc.1);
    for package in entries(needs, |known| known.2) {
        info += &format!("depend = {package}\n");
    }
    for (_, _, package) in wishes(needs) {
        info += &format!("optdepend = {package}\n");
    }
    let folder = beside(file)?;
    std::fs::write(folder.join(".PKGINFO"), info).map_err(fail(&folder))?;
    // What the package is comes first.
    let mut tar = tar(about);
    tar.arg("-czf").arg(file).arg("--transform=s,^\\([bs]\\),usr/\\1,").arg("-C").arg(&folder).arg(".PKGINFO");
    // The folder may be a relative one, and the second `-C` starts from the first.
    let app = std::fs::canonicalize(app).map_err(fail(app))?;
    output(tar.arg("-C").arg(app).args(["bin", "share"]))?;
    remove_folder(&folder)
}

/// A file or a folder of the app, by its place in the system.
struct Entry {
    from: PathBuf,
    /// Like `/usr/bin/com.example.app`.
    place: String,
    is_folder: bool,
    size: u64,
    is_program: bool,
}

/// Everything in the app, in the order of the names. Of the folders only those that are its own.
fn files(app: &Path) -> Result<Vec<Entry>, String> {
    fn add(folder: &Path, place: &str, is_own: bool, all: &mut Vec<Entry>) -> Result<(), String> {
        for entry in std::fs::read_dir(folder).map_err(fail(folder))?.flatten() {
            let (from, name) = (entry.path(), entry.file_name().to_string_lossy().into_owned());
            let about = std::fs::metadata(&from).map_err(fail(&from))?;
            let (place, is_folder) = (format!("{place}/{name}"), about.is_dir());
            // `/usr/share/<id>`; the others belong to other packages too.
            let is_own = is_own || is_folder && place.matches('/').count() == 3 && name.contains('.');
            if is_own || !is_folder {
                let size = if is_folder { 0 } else { about.len() };
                let is_program = place.starts_with("/usr/bin/");
                all.push(Entry { from: from.clone(), place: place.clone(), is_folder, size, is_program });
            }
            if is_folder {
                add(&from, &place, is_own, all)?;
            }
        }
        Ok(())
    }
    let mut all = Vec::new();
    add(app, "/usr", false, &mut all)?;
    all.sort_by(|one, two| one.place.cmp(&two.place));
    Ok(all)
}

/// The types of values in the header of an RPM.
enum Value {
    Short(Vec<u16>),
    Number(Vec<u32>),
    Text(String),
    Texts(Vec<String>),
    /// A text that could have translations.
    Said(String),
}

/// The header of an RPM: a list of tags and their values. `region` marks all of it as one piece.
fn header(region: u32, mut tags: Vec<(u32, Value)>) -> Vec<u8> {
    tags.sort_by_key(|(tag, _)| *tag);
    let (mut index, mut store) = (Vec::new(), Vec::new());
    let count = tags.len() as u32 + 1;
    for (tag, value) in tags {
        let (kind, count, align, bytes): (u32, usize, usize, Vec<u8>) = match value {
            Value::Short(all) => (3, all.len(), 2, all.iter().flat_map(|number| number.to_be_bytes()).collect()),
            Value::Number(all) => (4, all.len(), 4, all.iter().flat_map(|number| number.to_be_bytes()).collect()),
            Value::Text(text) => (6, 1, 1, (text + "\0").into_bytes()),
            Value::Texts(all) => {
                (8, all.len(), 1, all.iter().flat_map(|text| format!("{text}\0").into_bytes()).collect())
            }
            Value::Said(text) => (9, 1, 1, (text + "\0").into_bytes()),
        };
        store.resize(store.len().next_multiple_of(align), 0);
        for number in [tag, kind, store.len() as u32, count as u32] {
            index.extend(number.to_be_bytes());
        }
        store.extend(bytes);
    }
    // The entry of the region points to its own end, which points back to the start.
    let mut all = vec![0x8e, 0xad, 0xe8, 1, 0, 0, 0, 0];
    for number in [count, store.len() as u32 + 16, region, 7, store.len() as u32, 16] {
        all.extend(number.to_be_bytes());
    }
    all.extend(index);
    all.extend(store);
    for number in [region, 7, (count * 16).wrapping_neg(), 16] {
        all.extend(number.to_be_bytes());
    }
    all
}

/// Files as `cpio` packs them, which is what an RPM has inside.
fn cpio(entries: &[Entry], time: u32) -> Result<Vec<u8>, String> {
    let mut all = Vec::new();
    let mut add = |number: usize, mode: u32, name: &str, contents: &[u8]| {
        let links = if mode & 0o40000 != 0 { 2 } else { 1 };
        all.extend(b"070701");
        let numbers =
            [number as u32, mode, 0, 0, links, time, contents.len() as u32, 0, 0, 0, 0, name.len() as u32 + 1, 0];
        numbers.iter().for_each(|number| all.extend(format!("{number:08x}").bytes()));
        all.extend(name.bytes());
        all.push(0);
        all.resize(all.len().next_multiple_of(4), 0);
        all.extend(contents);
        all.resize(all.len().next_multiple_of(4), 0);
    };
    for (index, entry) in entries.iter().enumerate() {
        let contents =
            if entry.is_folder { Vec::new() } else { std::fs::read(&entry.from).map_err(fail(&entry.from))? };
        add(index + 1, mode(entry), &format!(".{}", entry.place), &contents);
    }
    add(0, 0, "TRAILER!!!", &[]);
    Ok(all)
}

fn mode(entry: &Entry) -> u32 {
    match entry {
        Entry { is_folder: true, .. } => 0o40755,
        Entry { is_program: true, .. } => 0o100755,
        _ => 0o100644,
    }
}

fn gzip(contents: &[u8]) -> Result<Vec<u8>, String> {
    let failed = |error: std::io::Error| format!("could not run `gzip`: {error}");
    let mut gzip =
        Command::new("gzip").arg("-nc9").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().map_err(failed)?;
    let mut into = gzip.stdin.take().ok_or("`gzip` takes nothing")?;
    let answer = std::thread::scope(|scope| {
        let writing = scope.spawn(move || into.write_all(contents));
        let answer = gzip.wait_with_output();
        writing.join().map_err(|_| "`gzip` was not written to".to_string())?.map_err(failed)?;
        answer.map_err(failed)
    })?;
    if answer.status.success() { Ok(answer.stdout) } else { Err("`gzip` failed".to_string()) }
}

/// For Fedora, RHEL and openSUSE, see <https://rpm-software-management.github.io/rpm/manual/format_v4.html>.
pub fn rpm(app: &Path, file: &Path, about: &About, needs: &Needs, processor: Processor) -> Result<(), String> {
    let architecture = if processor == Processor::Armv7 { "armv7hl" } else { processor.name() };
    let entries = files(app)?;
    let payload = cpio(&entries, about.time as u32)?;
    let packed = gzip(&payload)?;
    let (name, version, release) = (name(about), about.version.replace('-', "~"), about.build.to_string());

    let mut folders: Vec<String> = Vec::new();
    let (mut names, mut inside, mut digests) = (Vec::new(), Vec::new(), Vec::new());
    for entry in &entries {
        let at = entry.place.rfind('/').unwrap_or_default() + 1;
        let folder = entry.place[..at].to_string();
        let index = folders.iter().position(|own| *own == folder).unwrap_or_else(|| {
            folders.push(folder);
            folders.len() - 1
        });
        inside.push(index as u32);
        names.push(entry.place[at..].to_string());
        let contents =
            if entry.is_folder { None } else { Some(std::fs::read(&entry.from).map_err(fail(&entry.from))?) };
        digests.push(contents.map(|contents| sha256::hex(&contents)).unwrap_or_default());
    }

    // The libraries by their names, as `rpmbuild` finds them itself.
    let bits = if needs.is_64 { "()(64bit)" } else { "" };
    const AT_MOST_OF_RPM: u32 = 8 | 2 | 1 << 24;
    let mut requires: Vec<(String, u32, String)> = needs
        .libraries
        .iter()
        .filter(|library| !is_glibc(library))
        .map(|library| (format!("{library}{bits}"), 0, String::new()))
        .collect();
    // GTK draws with it and ends the app where it is missing, but the package of Fedora does not say so.
    requires.push((format!("libGLESv2.so.2{bits}"), 0, String::new()));
    let bits = if needs.is_64 { "(64bit)" } else { "" };
    requires.push((format!("libc.so.6(GLIBC_{}.{}){bits}", needs.glibc.0, needs.glibc.1), 0, String::new()));
    for (feature, since) in
        [("CompressedFileNames", "3.0.4-1"), ("FileDigests", "4.6.0-1"), ("PayloadFilesHavePrefix", "4.0-1")]
    {
        requires.push((format!("rpmlib({feature})"), AT_MOST_OF_RPM, since.to_string()));
    }
    if version.contains('~') {
        requires.push(("rpmlib(TildeInVersions)".to_string(), AT_MOST_OF_RPM, "4.10.0-1".to_string()));
    }
    let wishes = wishes(needs);

    let count = entries.len();
    let same = |value: u32| Value::Number(vec![value; count]);
    let mut tags = vec![
        (100, Value::Texts(vec!["C".to_string()])),
        (1000, Value::Text(name.clone())),
        (1001, Value::Text(version.clone())),
        (1002, Value::Text(release.clone())),
        (1004, Value::Said(one_line(&about.summary))),
        (1005, Value::Said(about.description.clone())),
        (1006, Value::Number(vec![about.time as u32])),
        (1009, Value::Number(vec![entries.iter().map(|entry| entry.size as u32).sum()])),
        (1011, Value::Text(one_line(&about.developer))),
        (1014, Value::Text(one_line(&about.license))),
        (1016, Value::Said("Unspecified".to_string())),
        (1021, Value::Text("linux".to_string())),
        (1022, Value::Text(architecture.to_string())),
        (1028, Value::Number(entries.iter().map(|entry| entry.size as u32).collect())),
        (1030, Value::Short(entries.iter().map(|entry| mode(entry) as u16).collect())),
        (1033, Value::Short(vec![0; count])),
        (1034, same(about.time as u32)),
        (1035, Value::Texts(digests)),
        (1036, Value::Texts(vec![String::new(); count])),
        (1037, same(0)),
        (1039, Value::Texts(vec!["root".to_string(); count])),
        (1040, Value::Texts(vec!["root".to_string(); count])),
        // Without it `rpm` takes the package for one of source code.
        (1044, Value::Text(format!("{name}-{version}-{release}.src.rpm"))),
        (1045, same(u32::MAX)),
        (1047, Value::Texts(vec![name.clone()])),
        (1048, Value::Number(requires.iter().map(|own| own.1).collect())),
        (1049, Value::Texts(requires.iter().map(|own| own.0.clone()).collect())),
        (1050, Value::Texts(requires.iter().map(|own| own.2.clone()).collect())),
        (1064, Value::Text("4.18.0".to_string())),
        (1095, same(1)),
        (1096, Value::Number((1..=count as u32).collect())),
        (1097, Value::Texts(vec![String::new(); count])),
        (1112, Value::Number(vec![8])),
        (1113, Value::Texts(vec![format!("{version}-{release}")])),
        (1116, Value::Number(inside)),
        (1117, Value::Texts(names)),
        (1118, Value::Texts(folders)),
        (1124, Value::Text("cpio".to_string())),
        (1125, Value::Text("gzip".to_string())),
        (1126, Value::Text("9".to_string())),
        // SHA-256, for the files and for all of them together.
        (5011, Value::Number(vec![8])),
        (5062, Value::Text("utf-8".to_string())),
        (5092, Value::Texts(vec![sha256::hex(&packed)])),
        (5093, Value::Number(vec![8])),
    ];
    if let Some(homepage) = &about.homepage {
        tags.push((1020, Value::Text(one_line(homepage))));
    }
    if !wishes.is_empty() {
        tags.push((5046, Value::Texts(wishes.iter().map(|wish| wish.1.to_string()).collect())));
        tags.push((5047, Value::Texts(vec![String::new(); wishes.len()])));
        tags.push((5048, Value::Number(vec![0; wishes.len()])));
    }
    let main = header(63, tags);
    let signature = header(
        62,
        vec![
            (273, Value::Text(sha256::hex(&main))),
            (1000, Value::Number(vec![(main.len() + packed.len()) as u32])),
            (1007, Value::Number(vec![payload.len() as u32])),
        ],
    );

    // The old beginning, which only says what kind of file it is.
    let mut package = vec![0xed, 0xab, 0xee, 0xdb, 3, 0, 0, 0, 0, 1];
    let mut own = format!("{name}-{version}-{release}").into_bytes();
    own.resize(66, 0);
    own[65] = 0;
    package.extend(own);
    package.extend([0, 1, 0, 5]);
    package.resize(96, 0);
    package.extend(signature);
    package.resize(package.len().next_multiple_of(8), 0);
    package.extend(main);
    package.extend(packed);
    std::fs::write(file, package).map_err(fail(file))
}
