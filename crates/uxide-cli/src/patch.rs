//! Patches: the packages that an app carries, and `uxide patch`, which makes newer ones for
//! an app that is in the stores already.

use std::collections::BTreeSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::project::{Platform, Project};
use crate::template::modules;
use crate::util::{ensure_target, output, succeeds, write_if_changed};

pub const TARGET: &str = "wasm32-wasip1";
/// Beside `Cargo.lock`, and in the repository for the same reason: a patch is made from
/// newer code, and has to fit what is on the phones.
const RELEASES: &str = "patches.lock";
/// The package of a component with `patchable` alone.
const USUAL: &str = "main";

/// A component, as the app describes it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Part {
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    package: Option<String>,
    shape: String,
}

/// What `uxide_describe` in the app prints.
#[derive(Debug, Deserialize)]
struct Described {
    version: u32,
    app: Vec<Part>,
    packages: Vec<Inside>,
}

#[derive(Debug, Default, Deserialize)]
struct Inside {
    #[serde(default)]
    has: Vec<Part>,
    #[serde(default)]
    needs: Vec<Part>,
    error: Option<String>,
}

/// What is on phones: everything that a patch has to fit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Release {
    platform: String,
    id: String,
    /// The versions of the app with this id.
    versions: Vec<String>,
    protocol: u32,
    components: Vec<Part>,
    /// The native modules of Uxide that all of these versions contain.
    modules: BTreeSet<String>,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |now| now.as_secs())
}

/// Builds the packages and writes down what `#[uxide::main]` puts into the app.
pub fn prepare(project: &Project, release: bool) -> Result<(), String> {
    let Some(carried) = project.packages() else { return Ok(()) };
    let built = build(project, release)?;
    let id = if release { describe(project, &[])?.id() } else { String::new() };
    let folder = carried.parent().ok_or("the packages have no folder")?;
    let made_file = folder.join("made");
    let mut made = std::fs::read_to_string(&made_file).unwrap_or_default();
    let mut entries = String::new();
    let mut is_new = false;
    for (name, bytes) in &built {
        let file = folder.join(format!("{name}.wasm"));
        is_new |= std::fs::read(&file).map_or(true, |old| old != *bytes);
        write_if_changed(&file, bytes)?;
        entries.push_str(&format!("({name:?}, include_bytes!({:?})), ", file.display().to_string()));
    }
    // A release is newer than every patch before it. While developing the time stays, so
    // that nothing is compiled again without a reason.
    if is_new || release || made.is_empty() {
        made = now().to_string();
        write_if_changed(&made_file, made.as_bytes())?;
    }
    let (url, keys) = match &project.config.patchable {
        Some(patchable) => (patchable.url.as_str(), patchable.keys.join("\n")),
        None => ("", String::new()),
    };
    let code = format!(
        "::uxide::patches::Carried {{ packages: &[{entries}], made: {made:?}, fits: {id:?}, url: {url:?}, keys: {keys:?} }}\n"
    );
    write_if_changed(&carried, code.as_bytes())?;
    if release && url.is_empty() {
        println!("Patches need a place: set `url` under [patchable] in uxide.toml, or this version never gets one.");
    }
    Ok(())
}

/// The packages of the app, by their names.
fn build(project: &Project, release: bool) -> Result<Vec<(String, Vec<u8>)>, String> {
    ensure_target(TARGET)?;
    let first = build_one(project, USUAL, release)?;
    let names = names_in(&first);
    if names.is_empty() {
        return Err(
            "the app has the feature `patchable` of `uxide` and no component with `#[component(patchable)]`: mark \
                    one, or take the feature out of Cargo.toml"
                .to_string(),
        );
    }
    let mut first = Some(first);
    let one = |name: String| {
        let bytes = match first.take_if(|_| name == USUAL) {
            Some(first) => first,
            None => build_one(project, &name, release)?,
        };
        Ok((name, bytes))
    };
    names.into_iter().map(one).collect()
}

fn build_one(project: &Project, name: &str, release: bool) -> Result<Vec<u8>, String> {
    compile(project, release, |build| build.env("UXIDE_PACKAGE", name))?
        .ok_or_else(|| format!("the package `{name}` does not compile (see above)"))
}

/// The whole app as one package for development. `None` if it does not compile.
pub fn build_whole(project: &Project) -> Result<Option<Vec<u8>>, String> {
    /// The `Cargo.lock` of the last build that worked.
    static LAST: Mutex<Option<Vec<u8>>> = Mutex::new(None);
    ensure_target(TARGET)?;
    let lock = std::fs::read(project.workspace_root.join("Cargo.lock")).ok();
    let is_known = lock.is_some() && *LAST.lock().unwrap_or_else(PoisonError::into_inner) == lock;
    // The feature is of no use to the app itself, so it need not have it. That is why Cargo looks
    // for the dependencies of it each time, which after the first build needs no network.
    let built = compile(project, false, |build| {
        build.args(["--features", "uxide/patchable"]).env("UXIDE_PREVIEW", "1").env_remove("UXIDE_PACKAGE");
        if is_known { build.arg("--offline") } else { build }
    })?;
    if built.is_some() {
        let now = std::fs::read(project.workspace_root.join("Cargo.lock")).ok();
        *LAST.lock().unwrap_or_else(PoisonError::into_inner) = now;
    }
    Ok(built)
}

fn compile(
    project: &Project,
    release: bool,
    with: impl FnOnce(&mut Command) -> &mut Command,
) -> Result<Option<Vec<u8>>, String> {
    let mut build = Command::new("cargo");
    build
        .current_dir(&project.dir)
        .args(["rustc", "-p", &project.package, "--lib", "--crate-type", "cdylib", "--release", "--target", TARGET])
        .envs(project.build_env())
        .env("CARGO_PROFILE_RELEASE_OPT_LEVEL", if release { "3" } else { "1" })
        .env("CARGO_PROFILE_RELEASE_STRIP", if release { "true" } else { "debuginfo" })
        .env("CARGO_PROFILE_RELEASE_DEBUG", "false");
    if release {
        build.env("CARGO_PROFILE_RELEASE_LTO", "true").env("CARGO_PROFILE_RELEASE_CODEGEN_UNITS", "1");
    } else {
        build
            .env("CARGO_PROFILE_RELEASE_LTO", "off")
            .env("CARGO_PROFILE_RELEASE_CODEGEN_UNITS", "256")
            .env("CARGO_PROFILE_RELEASE_INCREMENTAL", "true")
            .env("CARGO_PROFILE_RELEASE_DEBUG_ASSERTIONS", "true");
    }
    with(&mut build);
    if !succeeds(&mut build) {
        return Ok(None);
    }
    let file = project.target_dir.join(TARGET).join("release").join(format!("{}.wasm", project.lib));
    std::fs::read(&file).map(Some).map_err(|error| format!("could not read {}: {error}", file.display()))
}

/// Every package has a section with the names of all, one in each line.
fn names_in(package: &[u8]) -> BTreeSet<String> {
    let number = |at: &mut usize| {
        let mut number = 0_usize;
        for shift in (0..35).step_by(7) {
            let byte = *package.get(*at)?;
            *at += 1;
            number |= usize::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Some(number);
            }
        }
        None
    };
    let mut at = 8;
    while let Some(kind) = package.get(at) {
        at += 1;
        let Some(length) = number(&mut at) else { break };
        let end = at + length;
        if *kind == 0
            && let Some(name) = number(&mut at)
            && package.get(at..at + name) == Some(b"uxide_packages")
        {
            let names = package.get(at + name..end).unwrap_or_default();
            return String::from_utf8_lossy(names).lines().map(str::to_string).collect();
        }
        at = end;
    }
    BTreeSet::new()
}

/// Builds the app for this computer and asks it what it consists of. Only the app itself
/// knows its types.
fn describe(project: &Project, packages: &[PathBuf]) -> Result<Described, String> {
    let mut build = Command::new("cargo");
    build
        .current_dir(&project.dir)
        .args(["rustc", "-p", &project.package, "--lib", "--crate-type", "cdylib"])
        .envs(project.build_env())
        .env("UXIDE_PACKAGES", "");
    if !succeeds(&mut build) {
        return Err("the app has to compile for this computer too, as for `cargo test` (see above)".to_string());
    }
    let (start, end) = (std::env::consts::DLL_PREFIX, std::env::consts::DLL_SUFFIX);
    let library = project.target_dir.join("debug").join(format!("{start}{}{end}", project.lib));
    let program = std::env::current_exe().map_err(|error| format!("could not find this command: {error}"))?;
    // In a process of its own, because it is the code of somebody else.
    let printed = output(Command::new(program).arg(DESCRIBE).arg(library).args(packages))?;
    let last = printed.lines().last().unwrap_or_default();
    serde_json::from_str(last).map_err(|error| format!("the app does not say what it consists of: {error}"))
}

/// The first argument of the process that loads the app.
pub const DESCRIBE: &str = "__describe";

#[cfg(unix)]
pub fn load(library: &str) -> Result<(), String> {
    use std::ffi::{CStr, CString, c_char, c_int, c_void};

    unsafe extern "C" {
        fn dlopen(file: *const c_char, how: c_int) -> *mut c_void;
        fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
        fn dlerror() -> *const c_char;
    }

    let path = CString::new(library).map_err(|error| error.to_string())?;
    // SAFETY: both are texts that end with a zero, and 2 is `RTLD_NOW` on macOS and Linux.
    let describe = unsafe {
        let library = dlopen(path.as_ptr(), 2);
        if library.is_null() { library } else { dlsym(library, c"uxide_describe".as_ptr()) }
    };
    if describe.is_null() {
        // SAFETY: the call before has failed, so there is a text.
        let why = unsafe { CStr::from_ptr(dlerror()) };
        return Err(format!("could not load the app: {}", why.to_string_lossy()));
    }
    // SAFETY: `#[uxide::main]` writes this function, with this type.
    let describe: extern "C" fn() = unsafe { std::mem::transmute(describe) };
    describe();
    Ok(())
}

#[cfg(not(unix))]
pub fn load(_library: &str) -> Result<(), String> {
    Err("an app with patches can be released from macOS and Linux only".to_string())
}

impl Described {
    /// The same for every version of the app that a patch has to fit in the same way.
    fn id(&self) -> String {
        let add = |hash: u64, byte: u8| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        let text = json!([self.version, self.app]).to_string();
        format!("{:016x}", text.bytes().fold(0xcbf2_9ce4_8422_2325, add))
    }
}

fn read_releases(project: &Project) -> Result<Vec<Release>, String> {
    let file = project.dir.join(RELEASES);
    let Ok(text) = std::fs::read_to_string(&file) else { return Ok(Vec::new()) };
    serde_json::from_str(&text).map_err(|error| format!("could not read {}: {error}", file.display()))
}

/// The files of modules whose names are in compiled code.
fn modules_in(platform: Platform, code: &[Vec<u8>]) -> BTreeSet<String> {
    let all = if platform == Platform::Ios { &modules::all().ios } else { &modules::all().android };
    modules::used(all, code).into_iter().map(|(name, _)| name.clone()).collect()
}

/// Remembers what has been built for the stores. Called when the build has worked.
pub fn released(project: &Project, platform: Platform, modules: BTreeSet<String>) -> Result<(), String> {
    if project.packages().is_none() {
        return Ok(());
    }
    let described = describe(project, &[])?;
    let mut all = read_releases(project)?;
    let app = &project.config.app;
    let before = all.clone();
    remember(&mut all, platform.name(), format!("{} ({})", app.version, app.build), &described, modules);
    if all != before {
        let text = serde_json::to_string_pretty(&all).map_err(|error| error.to_string())? + "\n";
        write_if_changed(&project.dir.join(RELEASES), text.as_bytes())?;
        println!("{RELEASES} has what patches of this version have to fit: commit it.");
    }
    Ok(())
}

fn remember(all: &mut Vec<Release>, platform: &str, version: String, app: &Described, modules: BTreeSet<String>) {
    let id = app.id();
    match all.iter_mut().find(|release| release.id == id && release.platform == platform) {
        Some(release) => {
            // All of them get the same patch, so it can only use what all of them have.
            release.modules.retain(|module| modules.contains(module));
            if !release.versions.contains(&version) {
                release.versions.push(version);
            }
        }
        None => all.push(Release {
            platform: platform.to_string(),
            id,
            versions: vec![version],
            protocol: app.version,
            components: app.app.clone(),
            modules,
        }),
    }
}

impl Release {
    /// Why a package cannot run in this release.
    fn refuses(&self, name: &str, version: u32, package: &Inside, modules: &BTreeSet<String>) -> Option<String> {
        if self.protocol != version {
            return Some("it was built with another version of Uxide, which speaks to packages in another way".into());
        }
        let own = |name: &str| self.components.iter().find(|part| part.name == name);
        let differs = |part: &Part, own: &Part| {
            format!(
                "`{}` has other properties now\n      in the app:   {}\n      in the patch: {}",
                part.name, own.shape, part.shape
            )
        };
        for part in &package.has {
            if let Some(own) = own(&part.name)
                && own.shape != part.shape
            {
                return Some(differs(part, own));
            }
        }
        for part in &package.needs {
            match own(&part.name) {
                Some(own) if own.shape == part.shape => {}
                Some(own) => return Some(differs(part, own)),
                None => return Some(format!("the patch uses `{}`, which is not in the app", part.name)),
            }
        }
        let is_there = |wanted: &&Part| package.has.iter().any(|part| part.name == wanted.name);
        let of_package = self.components.iter().filter(|part| part.package.as_deref() == Some(name));
        if let Some(missing) = of_package.into_iter().find(|part| !is_there(part)) {
            return Some(format!("the patch has no `{}`, which the app shows", missing.name));
        }
        let missing: Vec<&str> = modules.difference(&self.modules).map(String::as_str).collect();
        (!missing.is_empty())
            .then(|| format!("the patch uses native code that is not in the app: {}", missing.join(", ")))
    }
}

/// `uxide patch ios android`. With `back` the phones return to what was in the store.
pub fn run(platforms: &[&str], back: bool) -> Result<(), String> {
    let project = Project::find()?;
    if project.packages().is_none() {
        return Err(
            "this app has no patchable components, see https://k18k.github.io/uxide/guide/patches.html".to_string()
        );
    }
    let all = [Platform::Ios, Platform::Android];
    let mut wanted = Vec::new();
    for name in platforms {
        let platform = all.into_iter().find(|platform| platform.name() == *name);
        wanted.push(platform.ok_or(format!(
            "patches are for `ios` and `android`, not for `{name}`: a page on the web is always the newest"
        ))?);
    }
    for platform in &wanted {
        project.require(*platform)?;
    }
    let Some(patchable) = &project.config.patchable else {
        return Err("say where the app looks for patches: [patchable] with `url` and `keys` in uxide.toml".to_string());
    };
    let key = Key::find(&project)?;
    let public = key.public()?;
    if !patchable.keys.contains(&public) {
        return Err(format!(
            "the key in {} is not one of `keys` under [patchable] in uxide.toml, so no phone would take the patch",
            key.from
        ));
    }
    let releases = read_releases(&project)?;
    if !releases.iter().any(|release| wanted.iter().any(|platform| platform.name() == release.platform)) {
        return Err(format!("there is no release in {RELEASES} yet: `uxide build` writes it"));
    }

    let folder = project.generated("patches");
    let upload = folder.join("upload");
    let made = now();
    let mut count = 0;
    let mut write = |platform: Platform, name: &str, release: &Release, package: Option<(&[u8], &str)>| {
        let id = if platform == Platform::Ios { project.config.ios_id() } else { project.config.android_id() };
        let place = upload.join(platform.name()).join(name);
        let mut note = json!({ "app": id, "package": name, "fits": release.id, "made": made });
        if let Some((bytes, hash)) = package {
            let file = format!("{made}.wasm");
            write_if_changed(&place.join(&file), bytes)?;
            note["file"] = file.into();
            note["sha256"] = hash.into();
        }
        let note = note.to_string();
        let signed = json!({ "patch": note, "signatures": [base64(&key.sign(&note)?)] }).to_string();
        write_if_changed(&place.join(format!("{}.json", release.id)), signed.as_bytes())?;
        let what = if package.is_some() { "a patch of" } else { "takes back" };
        println!("  {} {}: {what} `{name}`", platform.name(), release.versions.join(", "));
        count += 1;
        Ok::<(), String>(())
    };
    let of = |platform: Platform| releases.iter().filter(move |release| release.platform == platform.name());
    if back {
        for platform in wanted {
            for release in of(platform) {
                let names: BTreeSet<&String> =
                    release.components.iter().filter_map(|part| part.package.as_ref()).collect();
                names.into_iter().try_for_each(|name| write(platform, name, release, None))?;
            }
        }
    } else {
        println!("Building the packages…");
        let built = build(&project, true)?;
        let files: Vec<PathBuf> = built.iter().map(|(name, _)| folder.join(format!("{name}.wasm"))).collect();
        for ((_, bytes), file) in built.iter().zip(&files) {
            write_if_changed(file, bytes)?;
        }
        let described = describe(&project, &files)?;
        for ((name, bytes), (file, inside)) in built.iter().zip(files.iter().zip(&described.packages)) {
            if let Some(error) = &inside.error {
                return Err(format!("the package `{name}` does not start: {error}"));
            }
            let hash = hash(file)?;
            for platform in &wanted {
                let modules = modules_in(*platform, std::slice::from_ref(bytes));
                let has_it =
                    |release: &&Release| release.components.iter().any(|part| part.package.as_ref() == Some(name));
                for release in of(*platform).filter(has_it) {
                    match release.refuses(name, described.version, inside, &modules) {
                        None => write(*platform, name, release, Some((bytes, &hash)))?,
                        Some(why) => println!(
                            "  {} {}: no patch of `{name}`, because {why}",
                            platform.name(),
                            release.versions.join(", ")
                        ),
                    }
                }
            }
        }
    }
    if count == 0 {
        return Err("no version of the app can take this patch: send a new one to the stores".to_string());
    }
    println!("Upload what is in {}", upload.display());
    println!("to {}, and keep the files that are there.", patchable.url);
    Ok(())
}

/// The key that signs patches: the text of a file with one.
struct Key {
    text: String,
    from: String,
}

const KEY: &str = "UXIDE_PATCH_KEY";

fn keys_folder(project: &Project) -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    home.join(".uxide/keys").join(&project.config.app.id)
}

impl Key {
    fn find(project: &Project) -> Result<Key, String> {
        if let Some(text) = std::env::var(KEY).ok().filter(|text| !text.trim().is_empty()) {
            return Ok(Key { text, from: KEY.to_string() });
        }
        let file = keys_folder(project).join("daily.pem");
        let text = std::fs::read_to_string(&file)
            .map_err(|_| format!("there is no key in {} or in {KEY}: `uxide patch keys` makes two", file.display()))?;
        Ok(Key { text, from: file.display().to_string() })
    }

    /// As it is in `uxide.toml`.
    fn public(&self) -> Result<String, String> {
        openssl(&["pkey", "-pubout", "-outform", "DER"], self.text.as_bytes()).map(|key| base64(&key))
    }

    fn sign(&self, text: &str) -> Result<Vec<u8>, String> {
        crate::submit::sign(text, &self.text)
    }
}

/// `uxide patch keys`.
pub fn make_keys() -> Result<(), String> {
    let project = Project::find()?;
    let folder = keys_folder(&project);
    let mut public = Vec::new();
    for name in ["daily", "spare"] {
        let file = folder.join(format!("{name}.pem"));
        let text = match std::fs::read_to_string(&file) {
            // Apps in the stores trust it, so it is never replaced.
            Ok(text) => text,
            Err(_) => {
                let key = openssl(&["genpkey", "-algorithm", "EC", "-pkeyopt", "ec_paramgen_curve:P-256"], b"")?;
                write_secret(&file, &key)?;
                String::from_utf8_lossy(&key).into_owned()
            }
        };
        public.push(Key { text, from: file.display().to_string() }.public()?);
    }
    println!("Two keys are in {}. Whoever has one can change your app.", folder.display());
    println!("daily.pem signs patches. On a CI, put its text into the secret {KEY}.");
    println!("Move spare.pem to a safe place that is not this computer. It is for the day when the other one is");
    println!("lost or stolen: every version in the stores takes patches with either of them.\n");
    println!("Put this into uxide.toml before the next release:\n");
    println!("[patchable]");
    println!("url = \"https://…\"");
    println!("keys = [\n    \"{}\",\n    \"{}\",\n]", public[0], public[1]);
    Ok(())
}

fn write_secret(file: &Path, key: &[u8]) -> Result<(), String> {
    let failed = |error: std::io::Error| format!("could not write {}: {error}", file.display());
    let folder = file.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(folder).map_err(failed)?;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(file).and_then(|mut file| file.write_all(key)).map_err(failed)
}

fn openssl(arguments: &[&str], input: &[u8]) -> Result<Vec<u8>, String> {
    let failed = |error: std::io::Error| format!("could not run openssl: {error}");
    let mut openssl = Command::new("openssl")
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(failed)?;
    if let Some(mut to) = openssl.stdin.take() {
        // Making a key reads nothing, and may have ended already.
        let _ = to.write_all(input);
    }
    let done = openssl.wait_with_output().map_err(failed)?;
    if done.status.success() {
        Ok(done.stdout)
    } else {
        Err(format!("openssl does not take the key: {}", String::from_utf8_lossy(&done.stderr).trim()))
    }
}

/// SHA-256 in hexadecimal digits.
fn hash(file: &Path) -> Result<String, String> {
    let printed = output(Command::new("openssl").args(["dgst", "-sha256", "-r"]).arg(file))?;
    let hash = printed.split_whitespace().next().unwrap_or_default().to_string();
    if hash.len() == 64 { Ok(hash) } else { Err(format!("openssl printed no hash: {printed}")) }
}

/// The usual kind, with `=` at the end.
fn base64(bytes: &[u8]) -> String {
    let mut text = crate::submit::base64(bytes).replace('-', "+").replace('_', "/");
    while !text.len().is_multiple_of(4) {
        text.push('=');
    }
    text
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{Described, Inside, Key, Part, base64, names_in, openssl, remember};

    fn part(name: &str, package: Option<&str>, shape: &str) -> Part {
        Part { name: name.into(), package: package.map(str::to_string), shape: shape.into() }
    }

    fn app() -> Described {
        let app = vec![part("Offer", Some("main"), "name: text"), part("Stars", None, "count: u8")];
        Described { version: 1, app, packages: Vec::new() }
    }

    #[test]
    fn a_patch_fits_what_is_on_the_phones_or_says_why_not() {
        let mut all = Vec::new();
        let modules = BTreeSet::from(["UxideCamera.swift".to_string()]);
        remember(&mut all, "ios", "1.0.0 (1)".into(), &app(), modules.clone());
        let release = &all[0];
        let why = |has: Vec<Part>, needs: Vec<Part>, modules: &BTreeSet<String>| {
            release.refuses("main", 1, &Inside { has, needs, error: None }, modules)
        };
        let (offer, stars) = (part("Offer", None, "name: text"), part("Stars", None, "count: u8"));
        assert_eq!(why(vec![offer.clone(), part("New", None, "")], vec![stars.clone()], &modules), None);
        assert_eq!(why(vec![offer.clone()], vec![], &BTreeSet::new()), None);

        let has = |text: Option<String>, part: &str| {
            assert!(text.as_deref().is_some_and(|text| text.contains(part)), "{text:?}")
        };
        has(why(vec![part("Offer", None, "name: u8")], vec![], &modules), "in the patch: name: u8");
        has(why(vec![offer.clone()], vec![part("Stars", None, "")], &modules), "`Stars` has other properties");
        has(why(vec![offer.clone()], vec![part("Map", None, "")], &modules), "uses `Map`");
        has(why(vec![], vec![stars], &modules), "has no `Offer`");
        has(why(vec![offer], vec![], &BTreeSet::from(["UxideMaps.swift".to_string()])), "UxideMaps.swift");
        has(release.refuses("main", 2, &Inside::default(), &modules), "another version of Uxide");
    }

    #[test]
    fn versions_with_the_same_components_share_a_patch() {
        let mut all = Vec::new();
        let modules = |names: &[&str]| names.iter().map(|name| name.to_string()).collect::<BTreeSet<_>>();
        remember(&mut all, "ios", "1.0.0 (1)".into(), &app(), modules(&["a", "b"]));
        remember(&mut all, "ios", "1.1.0 (2)".into(), &app(), modules(&["b", "c"]));
        remember(&mut all, "ios", "1.1.0 (2)".into(), &app(), modules(&["b", "c"]));
        assert_eq!((all.len(), all[0].versions.len()), (1, 2));
        assert_eq!(all[0].modules, modules(&["b"]), "only what both have");
        remember(&mut all, "android", "1.1.0 (2)".into(), &app(), modules(&[]));
        let mut other = app();
        other.app[0].shape = "name: u8".into();
        remember(&mut all, "ios", "1.2.0 (3)".into(), &other, modules(&[]));
        assert_eq!(all.len(), 3);
    }

    #[test]
    fn a_package_tells_the_names_of_all() {
        let mut package = b"\0asm\x01\0\0\0".to_vec();
        package.extend([1, 2, 0, 0]);
        package.extend([0, 25, 14]);
        package.extend(b"uxide_packagesmain\ncart\n");
        assert_eq!(names_in(&package).into_iter().collect::<Vec<_>>(), ["cart", "main"]);
        for length in 0..package.len() {
            let _ = names_in(&package[..length]);
        }
        assert!(names_in(b"").is_empty());
    }

    #[test]
    fn a_key_signs_and_openssl_agrees() {
        let made = openssl(&["genpkey", "-algorithm", "EC", "-pkeyopt", "ec_paramgen_curve:P-256"], b"").unwrap();
        let key = Key { text: String::from_utf8(made).unwrap(), from: String::new() };
        // The key of this curve always begins like this, which the phones read.
        assert!(key.public().unwrap().starts_with("MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAE"));
        assert_eq!(key.sign("a text").unwrap()[0], 0x30);
        assert_eq!(base64(b"~~>?a"), "fn4+P2E=");
    }
}
