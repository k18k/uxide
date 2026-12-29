//! Web: generate the page, compile to WebAssembly, serve it.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, IsTerminal, Read, Write};
use std::net::{IpAddr, TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use crate::icons;
use crate::project::{Platform, Project};
use crate::splash;
use crate::template::{self, Values, modules};
use crate::util::{
    ensure_target, output, relative, remove, remove_folder, snapshot, succeeds, wait_for_change, write_if_changed, xml,
};

pub const TARGET: &str = "wasm32-unknown-unknown";

/// Takes messages of a server, for which the app needs a key.
const PUSH_WORKER: &str = "uxide-push.worker.js";

/// Tells one version of a file from every other (FNV-1a).
fn fingerprint(contents: &[u8]) -> String {
    let hash = contents
        .iter()
        .fold(0xcbf2_9ce4_8422_2325, |hash: u64, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3));
    format!("{hash:016x}")
}

/// Gives a file in `pkg/` a name that changes with what is in it, so that a
/// browser may keep it for ever. Returns the name.
fn rename(folder: &Path, from: &str, stem: &str, extension: &str) -> Result<String, String> {
    let old = folder.join(from);
    let contents = std::fs::read(&old).map_err(|error| format!("could not read {}: {error}", old.display()))?;
    let name = format!("{stem}.{}.{extension}", fingerprint(&contents));
    let _ = std::fs::create_dir_all(folder.join("pkg"));
    std::fs::rename(&old, folder.join("pkg").join(&name))
        .map_err(|error| format!("could not write {}: {error}", folder.join("pkg").join(&name).display()))?;
    Ok(name)
}

/// Writes `.br` files next to the code, for hosts that give them out, if the
/// tool for it is there.
fn pack(folder: &Path) {
    let files = std::fs::read_dir(folder.join("pkg")).into_iter().flatten().flatten().map(|entry| entry.path());
    for file in files.filter(|file| file.extension().is_some_and(|kind| kind == "js" || kind == "wasm")) {
        if output(Command::new("brotli").args(["-q", "11", "-k", "-f"]).arg(&file)).is_err() {
            return;
        }
        let size = std::fs::metadata(format!("{}.br", file.display())).map_or(0, |packed| packed.len());
        if file.extension().is_some_and(|kind| kind == "wasm") {
            println!("With Brotli it is {:.2} MB, in the .br file next to it.", size as f64 / 1e6);
        }
    }
}

/// What a host should say about the files, in the form that Netlify and
/// Cloudflare Pages read. Others can be told the same, see the guide.
fn headers(base: &str, lib: &str) -> String {
    format!(
        "# Everything in pkg/ gets another name when it changes.\n{base}pkg/*\n  Cache-Control: public, \
         max-age=31536000, immutable\n\n# The next version can be sent as the difference from this one.\n\
         {base}pkg/{lib}_bg.*\n  Use-As-Dictionary: match=\"{base}pkg/{lib}_bg.*\"\n"
    )
}

/// Puts the scripts that modules load by themselves into `pkg/`, and returns the
/// address of each. A module writes it as `"file:name.js"`.
fn files_beside(folder: &Path, used: &[&modules::Source], release: bool) -> Result<Vec<(String, String)>, String> {
    let mut addresses = Vec::new();
    for (script, files) in &modules::all().web_files {
        let is_used = used.iter().any(|(name, _)| name == script);
        for (name, contents) in files {
            // One that never changes its name is for `uxide run`, where nothing is kept.
            let plain = folder.join("pkg").join(name);
            if !is_used {
                remove(&plain)?;
                continue;
            }
            let own = if release {
                format!("{}.{}.js", name.trim_end_matches(".js"), fingerprint(contents.as_bytes()))
            } else {
                name.clone()
            };
            write_if_changed(&folder.join("pkg").join(&own), contents.as_bytes())?;
            addresses.push((name.clone(), format!("pkg/{own}")));
        }
    }
    Ok(addresses)
}

/// Writes the page for this app and returns the modules of Uxide it needs.
/// `compiled` is the app's code.
fn generate(
    project: &Project,
    folder: &Path,
    compiled: Vec<u8>,
    release: bool,
) -> Result<Vec<&'static modules::Source>, String> {
    let config = &project.config;
    let theme = config.web.theme_color.clone().unwrap_or_else(|| "#ffffff".to_string());

    let mut values = Values::new();
    values.insert("web_title", xml(config.web.title.as_deref().unwrap_or(&config.app.name)));
    values.insert("web_lang", {
        let usual = config.app.languages.first().map(String::as_str);
        xml(config.web.lang.as_deref().or(usual).unwrap_or("en"))
    });
    values.insert("web_base", xml(config.web.base.as_deref().unwrap_or("/")));
    values.insert("web_theme_color", xml(&theme));
    let mut head = config.web.head.as_ref().map(|head| format!("{}\n", head.trim_end())).unwrap_or_default();
    if let Some(width) = config.web.max_width {
        head.push_str(&format!("    <style>:root {{ --uxide-max-width: {width}px; }}</style>\n"));
    }
    let fonts = project.fonts()?;
    if !fonts.is_empty() {
        head.push_str("    <style>\n");
        for font in &fonts {
            write_if_changed(&folder.join("fonts").join(&font.name), &font.contents)?;
            head.push_str(&format!(
                "      @font-face {{ font-family: '{}'; font-weight: {}; font-display: swap; src: url('fonts/{}'); }}\n",
                font.font.family.replace(['\'', '\\'], ""),
                font.font.weight,
                font.name.replace(['\'', '\\'], "").replace(' ', "%20"),
            ));
        }
        head.push_str("    </style>\n");
    }
    project.copy_assets(&folder.join("assets"))?;
    // Scripts written for the app's own native elements.
    let scripts = project.copy_native(Platform::Web, &folder.join("native"), &["js", "css"])?;
    for script in scripts {
        if script.ends_with(".css") {
            head.push_str(&format!("    <link rel=\"stylesheet\" href=\"native/{script}\" />\n"));
        } else {
            head.push_str(&format!("    <script type=\"module\" src=\"native/{script}\"></script>\n"));
        }
    }
    values.insert("web_head", head);
    values.insert("name_json", config.app.name.replace('\\', "\\\\").replace('"', "\\\""));
    values.insert("lib", project.lib.clone());
    let compiled = [compiled];
    let used = modules::used(&modules::all().web, &compiled);
    let files = files_beside(folder, &used, release)?;
    let own = |source: &str| {
        let code = source.split_once('\n').map_or(String::new(), |(_, code)| format!("{code}\n"));
        files
            .iter()
            .fold(code, |code, (name, address)| code.replace(&format!("\"file:{name}\""), &format!("\"{address}\"")))
    };
    let mut code: String = used.iter().map(|(_, source)| own(source)).collect();
    let workers = modules::used(&modules::all().web_workers, &compiled);
    for worker in &modules::all().web_workers {
        let file = folder.join(&worker.0);
        if workers.contains(&worker) { write_if_changed(&file, own(&worker.1).as_bytes())? } else { remove(&file)? }
    }
    if workers.iter().any(|(name, _)| name == PUSH_WORKER) {
        match &config.web.push_key {
            Some(key) => code.push_str(&format!("uxide.pushKey = \"{key}\";\n")),
            None => println!(
                "The app registers for messages of a server, but has no key for them, so in a browser it gets an error \
                 instead of a token: set `push_key` under [web] in uxide.toml, see \
                 https://k18k.github.io/uxide/guide/push.html#web"
            ),
        }
    }
    values.insert("web_modules", code);

    let splash = splash::load(project)?;
    values.insert("splash_background", splash.background.clone());
    values.insert("splash_dark_background", splash.dark_background.clone());
    values.insert(
        "web_splash",
        match &config.web.splash {
            Some(path) => {
                let path = project.dir.join(path);
                let own = std::fs::read_to_string(&path);
                own.map_err(|error| format!("uxide.toml: could not read `web.splash`, {}: {error}", path.display()))?
            }
            None => splash.web(&folder.join("icons"))?,
        },
    );

    let lib = &project.lib;
    let code = format!("pkg/{lib}_bg.wasm");
    let size = std::fs::metadata(folder.join(&code)).map_err(|error| format!("could not find {code}: {error}"))?.len();
    values.insert("web_size", size.to_string());
    let mut names = [format!("pkg/{lib}.js"), code.clone(), "uxide.js".to_string(), "app.js".to_string()];
    let write = |only: &[&str], values: &Values| {
        template::write_some(template::WEB, folder, values, |path| only.contains(&path))
    };
    if release {
        // From the inside out, since each one has the names of the others in it.
        write(&["uxide.js"], &values)?;
        names[0] = rename(folder, &names[0], lib, "js")?;
        names[1] = rename(folder, &names[1], &format!("{lib}_bg"), "wasm")?;
        names[2] = format!("pkg/{}", rename(folder, "uxide.js", "uxide", "js")?);
    }
    for (name, value) in ["web_glue", "web_code", "web_uxide", "web_app"].into_iter().zip(&names) {
        values.insert(name, value.clone());
    }
    if release {
        write(&["app.js"], &values)?;
        values.insert("web_app", format!("pkg/{}", rename(folder, "app.js", "app", "js")?));
        write(&["index.html", "manifest.webmanifest"], &values)?;
        write_if_changed(&folder.join("_headers"), headers(config.web.base.as_deref().unwrap_or("/"), lib).as_bytes())?;
        pack(folder);
    } else {
        template::write(template::WEB, folder, &values)?;
    }

    let icon = icons::load(project)?;
    for size in [32, 180, 192, 512] {
        icons::write(&icon, size, &folder.join(format!("icons/icon-{size}.png")))?;
    }
    Ok(used)
}

/// The `wasm-bindgen` tool in the version the project uses, installed on first use.
fn bindgen(project: &Project) -> Result<PathBuf, String> {
    // A new project has no Cargo.lock until its first build.
    let lock = project.workspace_root.join("Cargo.lock");
    if !lock.is_file() {
        output(Command::new("cargo").current_dir(&project.dir).arg("generate-lockfile"))?;
    }
    let lock = std::fs::read_to_string(lock).map_err(|error| format!("could not read Cargo.lock: {error}"))?;
    let version = lock
        .split("[[package]]")
        .find(|package| package.contains("name = \"wasm-bindgen\"\n"))
        .and_then(|package| package.lines().find_map(|line| line.strip_prefix("version = \"")))
        .map(|version| version.trim_end_matches('"').to_string())
        .ok_or("could not find the wasm-bindgen version in Cargo.lock")?;

    let root = project.tools().join(format!("wasm-bindgen-{version}"));
    let tool = root.join("bin/wasm-bindgen");
    if !tool.is_file() {
        println!("Installing wasm-bindgen {version} (once, takes a minute)…");
        let installed = succeeds(
            Command::new("cargo")
                .args(["install", "wasm-bindgen-cli", "--version", &version, "--locked", "--quiet", "--root"])
                .arg(&root),
        );
        if !installed {
            return Err("could not install wasm-bindgen".to_string());
        }
    }
    Ok(tool)
}

/// Runs a cargo command for WebAssembly. Returns whether it worked.
///
/// The framework also offers a "dylib" build, used by iOS hot reload.
/// WebAssembly has no such thing and rustc says so on every build; that one
/// note is left out, everything else is shown.
pub fn run_cargo(command: &mut Command) -> Result<bool, String> {
    if std::io::stderr().is_terminal() {
        command.env("CARGO_TERM_COLOR", "always");
    }
    let mut cargo = command
        .stdin(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("could not run cargo: {error}"))?;
    // Line by line: a first build takes minutes, and silence looks like an end.
    let messages = cargo.stderr.take().map(BufReader::new);
    for line in messages.into_iter().flat_map(|messages| messages.lines().map_while(Result::ok)) {
        let noise = line.contains("dropping unsupported crate type")
            || (line.contains("generated 1 warning") && line.contains("uxide"));
        if !noise && !line.trim().is_empty() {
            eprintln!("{line}");
        }
    }
    cargo.wait().map(|status| status.success()).map_err(|error| format!("lost track of cargo: {error}"))
}

/// Settings that make a release build small, as far as the app does not set
/// them itself in its Cargo.toml.
fn small(project: &Project) -> Vec<String> {
    let manifest = std::fs::read_to_string(project.workspace_root.join("Cargo.toml")).unwrap_or_default();
    let manifest: toml::Table = manifest.parse().unwrap_or_default();
    let own = manifest.get("profile").and_then(|profile| profile.get("release")).and_then(|release| release.as_table());
    [("opt-level", "'s'"), ("lto", "true"), ("codegen-units", "1"), ("strip", "true")]
        .into_iter()
        .filter(|(name, _)| own.is_none_or(|own| !own.contains_key(*name)))
        .flat_map(|(name, value)| ["--config".to_string(), format!("profile.release.{name}={value}")])
        .collect()
}

/// Runs `wasm-opt`, if it is there, and says how large the code became.
fn shrink(module: &Path) -> Result<(), String> {
    let size = || std::fs::metadata(module).map_or(0, |file| file.len());
    let before = size();
    let smaller = module.with_extension("opt.wasm");
    // Rust uses these parts of WebAssembly, and wasm-opt wants to be told.
    let features = [
        "--enable-bulk-memory",
        "--enable-nontrapping-float-to-int",
        "--enable-sign-ext",
        "--enable-mutable-globals",
        "--enable-reference-types",
        "--enable-multivalue",
    ];
    let optimized = Command::new("wasm-opt").args(features).arg("-Os").arg(module).arg("-o").arg(&smaller).output();
    match optimized {
        Ok(done) if done.status.success() => std::fs::rename(&smaller, module)
            .map_err(|error| format!("could not write {}: {error}", module.display()))?,
        Ok(done) => {
            println!("wasm-opt failed, so the code stays as it is: {}", String::from_utf8_lossy(&done.stderr).trim())
        }
        Err(_) => println!("It gets smaller still with wasm-opt, a part of binaryen, if you install that."),
    }
    let megabytes = |bytes: u64| format!("{:.2} MB", bytes as f64 / 1e6);
    let mut line = format!("The code has {}", megabytes(size()));
    if before != size() {
        line.push_str(&format!(" ({} before wasm-opt)", megabytes(before)));
    }
    // What is sent over the network.
    if let Ok(packed) = Command::new("gzip").args(["-9", "-c"]).arg(module).output().map(|gzip| gzip.stdout.len())
        && packed > 0
    {
        line.push_str(&format!(", {} with gzip", megabytes(packed as u64)));
    }
    println!("{line}.");
    Ok(())
}

/// Where the page is. A release has a folder of its own, since `uxide run web`
/// may be serving the other one.
pub fn site(project: &Project, release: bool) -> PathBuf {
    project.generated(if release { "web-release" } else { "web" })
}

/// Compiles the app to WebAssembly into the page's `pkg/`. Returns the code,
/// or nothing if the compiler has complained.
fn compile(project: &Project, release: bool) -> Result<Option<Vec<u8>>, String> {
    project.require(Platform::Web)?;
    let folder = site(project, release);
    ensure_target(TARGET)?;
    let tool = bindgen(project)?;

    let mut build = Command::new("cargo");
    build.current_dir(&project.dir).args([
        "rustc",
        "-p",
        &project.package,
        "--lib",
        "--crate-type",
        "cdylib",
        "--target",
        TARGET,
    ]);
    if release {
        build.arg("--release").args(small(project));
    }
    build.envs(project.build_env());
    if !run_cargo(&mut build)? {
        return Ok(None);
    }

    if release {
        // What an earlier build has left there has other names.
        remove_folder(&folder.join("pkg"))?;
        remove(&folder.join("app.js"))?;
        remove(&folder.join("uxide.js"))?;
    }
    let profile = if release { "release" } else { "debug" };
    let module = project.target_dir.join(TARGET).join(profile).join(format!("{}.wasm", project.lib));
    output(
        Command::new(&tool)
            .args(["--target", "web", "--no-typescript", "--out-dir"])
            .arg(folder.join("pkg"))
            .arg(&module),
    )?;
    if release {
        shrink(&folder.join("pkg").join(format!("{}_bg.wasm", project.lib)))?;
    }
    std::fs::read(&module).map(Some).map_err(|error| format!("could not read {}: {error}", module.display()))
}

pub fn build_now(project: &Project, release: bool) -> bool {
    let started = Instant::now();
    println!("Building…");
    let result = compile(project, release)
        .and_then(|code| code.map(|code| generate(project, &site(project, release), code, release)).transpose());
    match result {
        Ok(Some(used)) => {
            println!("Built ({:.1} s).", started.elapsed().as_secs_f32());
            if let Some(names) = modules::left_out(&modules::all().web, &used).filter(|_| release) {
                println!("Not used by the app, so not in it: {names}");
            }
            true
        }
        Ok(None) => {
            println!("Build failed (see above).");
            false
        }
        Err(error) => {
            println!("error: {error}");
            false
        }
    }
}

/// What `uxide run web` does after a change.
#[derive(Clone, Copy, PartialEq)]
pub enum Way {
    /// Nothing.
    Once,
    /// The page loads again.
    Watch,
    /// The page loads again, and the app goes on where it was.
    Hot,
}

/// `uxide run web`: build and serve on a local address; with `watch`, rebuild
/// on every change and tell the open page to reload.
///
/// With `phone`, other devices in the network may open it too.
pub fn run(way: Way, port: u16, open: bool, phone: bool) -> Result<(), String> {
    let watch = way != Way::Once;
    let mut project = Project::find()?;
    let mut seen = snapshot(&project.workspace_root);
    if !build_now(&project, false) && !watch {
        return Err("the build failed".to_string());
    }

    // `localhost` is both 127.0.0.1 and ::1, and a browser may try either.
    // Listening on exactly these two also works where something else takes
    // the port on every address, as AirPlay does with 5000 on a Mac.
    let own = if phone { "0.0.0.0" } else { "127.0.0.1" };
    let listener =
        TcpListener::bind((own, port)).map_err(|error| format!("could not listen on port {port}: {error}"))?;
    let listeners = [Some(listener), TcpListener::bind(("::1", port)).ok()];
    let base = project.config.web.base.clone().unwrap_or_else(|| "/".to_string());
    let address = format!("http://localhost:{port}{base}");
    // Counts successful builds; the page polls it to know when to reload.
    let version = Arc::new(AtomicUsize::new(1));
    {
        for listener in listeners.into_iter().flatten() {
            let page = Arc::new(Page {
                folder: site(&project, false),
                base: base.clone(),
                version: version.clone(),
                extra: extra(&project, way, phone),
            });
            std::thread::spawn(move || {
                for connection in listener.incoming().flatten() {
                    let page = page.clone();
                    std::thread::spawn(move || serve(connection, &page));
                }
            });
        }
    }
    println!("Serving {address}");
    if phone {
        show_code(&format!("{port}{base}"));
    }
    // `BROWSER=none` is the usual way to say "do not open a browser for me".
    if open && std::env::var("BROWSER").as_deref() != Ok("none") {
        let _ = Command::new("open").arg(&address).status();
    }
    if !watch {
        println!("Press Ctrl-C to stop.");
        loop {
            std::thread::sleep(Duration::from_secs(3600));
        }
    }

    println!("{} Press Ctrl-C to stop.", if way == Way::Hot { "Hot reload is on." } else { "Watching for changes." });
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
        if build_now(&project, false) {
            version.fetch_add(1, Ordering::SeqCst);
        }
    }
}

/// `uxide build web`: an optimized static site, ready to upload anywhere.
pub fn build() -> Result<(), String> {
    let project = Project::find()?;
    if !build_now(&project, true) {
        return Err("the build failed".to_string());
    }
    // A host without a rule for unknown addresses shows this page for them.
    let folder = site(&project, true);
    std::fs::copy(folder.join("index.html"), folder.join("404.html"))
        .map_err(|error| format!("could not write 404.html: {error}"))?;
    println!("The site is in {}", folder.display());
    println!("Upload that folder to any static host. It should answer every unknown address with index.html.");
    Ok(())
}

/// The address of this computer in its network. Nothing is sent: the system only
/// says which of its addresses it would use.
pub fn own_address() -> Option<IpAddr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:9").ok()?;
    socket.local_addr().ok().map(|address| address.ip()).filter(|address| !address.is_loopback())
}

/// Shows how to open the app on a phone.
fn show_code(place: &str) {
    let Some(address) = own_address() else {
        return println!("This computer is in no network, so a phone cannot reach it.");
    };
    let address = format!("http://{address}:{place}");
    println!("On a phone in the same network, open {address}");
    for line in crate::qr::lines(&address).unwrap_or_default() {
        println!("{line}");
    }
    println!("Everyone in this network can open it while this runs.");
}

/// The values for `uxide::env` on another device, where `localhost` is that device.
pub fn env_for_a_phone(project: &Project) -> BTreeMap<String, String> {
    let mut values = project.env();
    if let Some(own) = own_address() {
        for value in values.values_mut() {
            for here in ["://127.0.0.1:", "://localhost:"] {
                *value = value.replace(here, &format!("://{own}:"));
            }
        }
    }
    values
}

/// What `uxide run` adds to the page: the values for `uxide::env`, and in
/// `--watch` mode the script that loads it again.
fn extra(project: &Project, way: Way, phone: bool) -> String {
    let values = if phone { env_for_a_phone(project) } else { project.env() };
    let mut extra = env_script(&values);
    if way == Way::Hot {
        // Tells the app to leave its state for the page that comes next.
        extra.push_str("<script>globalThis.uxideHot = true;</script>");
    }
    if way != Way::Once {
        extra.push_str(RELOAD_SCRIPT);
    }
    extra
}

pub fn env_script(values: &BTreeMap<String, String>) -> String {
    let mut extra = String::new();
    if !values.is_empty() {
        // A value must not end the script.
        let values = serde_json::json!(values).to_string().replace("</", "<\\/");
        extra.push_str(&format!("<script>globalThis.uxideEnv = {values};</script>"));
    }
    extra
}

/// What the server gives out.
pub struct Page {
    pub folder: PathBuf,
    pub base: String,
    /// Counts successful builds.
    pub version: Arc<AtomicUsize>,
    pub extra: String,
}

/// Added to the page in `--watch` mode: reloads it after a new build.
const RELOAD_SCRIPT: &str = "<script>
(() => {
  let seen = null;
  setInterval(async () => {
    try {
      const now = await (await fetch('/__uxide_version', { cache: 'no-store' })).text();
      if (seen !== null && now !== seen) {
        globalThis.uxideSave?.();
        location.reload();
      }
      seen = now;
    } catch {}
  }, 400);
})();
</script>";

/// Reads `%20` and the like in an address.
/// Whether a path stays in the folder that it is joined to. Others in the network
/// may ask too, so nothing climbs out of it: no `..`, no `/etc`, and no hidden files.
pub fn is_inside(relative: &str) -> bool {
    let is_plain = |part: std::path::Component| match part {
        std::path::Component::Normal(name) => !name.to_string_lossy().starts_with('.'),
        _ => false,
    };
    !relative.contains('\\') && Path::new(relative).components().all(is_plain)
}

pub fn decode(path: &str) -> String {
    let mut bytes = Vec::new();
    let mut rest = path;
    while let Some(at) = rest.find('%') {
        bytes.extend_from_slice(&rest.as_bytes()[..at]);
        let code = rest.get(at + 1..at + 3).and_then(|digits| u8::from_str_radix(digits, 16).ok());
        bytes.push(code.unwrap_or(b'%'));
        rest = &rest[at + if code.is_some() { 3 } else { 1 }..];
    }
    bytes.extend_from_slice(rest.as_bytes());
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Answers one HTTP request with a file of the page.
fn serve(mut connection: TcpStream, page: &Page) {
    let mut request = [0_u8; 4096];
    let Ok(length) = connection.read(&mut request) else {
        return;
    };
    give_out(&mut connection, &String::from_utf8_lossy(&request[..length]), page);
}

/// Answers a request, of which the first line and the headers are known.
pub fn give_out(connection: &mut TcpStream, request: &str, page: &Page) {
    let Page { folder, base, version, extra } = page;
    let path = request.split_whitespace().nth(1).unwrap_or("/");
    let path = path.split(['?', '#']).next().unwrap_or("/");
    // A page the browser navigates to, as opposed to a file the page loads.
    let is_page = request.lines().any(|line| {
        line.split_once(':')
            .is_some_and(|(name, value)| name.eq_ignore_ascii_case("accept") && value.contains("text/html"))
    });
    // The site may be set up for a folder of its host.
    let path = path.strip_prefix(base.trim_end_matches('/')).filter(|rest| rest.starts_with('/')).unwrap_or(path);

    let (status, kind, body) = if path == "/__uxide_version" {
        ("200 OK", "text/plain", version.load(Ordering::SeqCst).to_string().into_bytes())
    } else {
        let mut relative = if path == "/" { "index.html" } else { path.trim_start_matches('/') };
        if is_page && !folder.join(relative).is_file() {
            // An address of the app, such as /orders/7.
            relative = "index.html";
        }
        let decoded = decode(relative);
        let relative = decoded.as_str();
        match std::fs::read(folder.join(relative)).ok().filter(|_| is_inside(relative)) {
            Some(mut body) => {
                let kind = match relative.rsplit('.').next() {
                    Some("html") => "text/html; charset=utf-8",
                    Some("js") => "text/javascript; charset=utf-8",
                    Some("wasm") => "application/wasm",
                    Some("css") => "text/css; charset=utf-8",
                    Some("svg") => "image/svg+xml",
                    Some("png") => "image/png",
                    Some("gif") => "image/gif",
                    Some("webp") => "image/webp",
                    Some("mp3") => "audio/mpeg",
                    Some("m4a") => "audio/mp4",
                    Some("wav") => "audio/wav",
                    Some("mp4") => "video/mp4",
                    Some("webm") => "video/webm",
                    Some("jpg" | "jpeg") => "image/jpeg",
                    Some("json" | "webmanifest") => "application/json",
                    Some("ttf") => "font/ttf",
                    Some("otf") => "font/otf",
                    _ => "application/octet-stream",
                };
                if relative.ends_with(".html") {
                    // A module starts only when the whole page is there.
                    body.extend_from_slice(extra.as_bytes());
                }
                ("200 OK", kind, body)
            }
            None => ("404 Not Found", "text/plain", b"Not found".to_vec()),
        }
    };
    // Safari plays no film from a server that cannot give out parts of it, and
    // other browsers cannot move through it.
    if let Some((from, to)) = wanted_part(request, body.len()).filter(|_| status.starts_with("200")) {
        let place = format!("206 Partial Content\r\nContent-Range: bytes {from}-{to}/{}", body.len());
        return answer(connection, &place, kind, &body[from..=to]);
    }
    answer(connection, status, kind, &body);
}

/// The first and the last byte that the header `Range` asks for.
fn wanted_part(request: &str, length: usize) -> Option<(usize, usize)> {
    let ranges = request.lines().filter_map(|line| line.split_once(':'));
    let (_, value) = ranges.into_iter().find(|(name, _)| name.eq_ignore_ascii_case("range"))?;
    let (from, to) = value.trim().strip_prefix("bytes=")?.split_once('-')?;
    let last = length.checked_sub(1)?;
    match (from.parse::<usize>(), to.parse::<usize>()) {
        (Ok(from), to) if from <= last => Some((from, to.unwrap_or(last).clamp(from, last))),
        // The last bytes, however many.
        (Err(_), Ok(count)) if count > 0 => Some((length.saturating_sub(count), last)),
        _ => None,
    }
}

pub fn answer(connection: &mut TcpStream, status: &str, kind: &str, body: &[u8]) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = connection.write_all(head.as_bytes());
    let _ = connection.write_all(body);
}

#[cfg(test)]
mod tests {
    use super::{decode, is_inside, wanted_part};

    #[test]
    fn nothing_outside_of_the_folder_is_given_out() {
        for path in ["index.html", "assets/a%20b.png", "pkg/app_bg.wasm", "a/../b"] {
            assert_eq!(is_inside(&decode(path)), path != "a/../b", "{path}");
        }
        for path in ["%2Fetc%2Fhosts", "/etc/hosts", "..%2F..%2Fuxide.toml", ".env", "a/.git/config", "..%5Cuxide.toml"]
        {
            assert!(!is_inside(&decode(path)), "{path}");
        }
    }

    #[test]
    fn a_browser_gets_the_part_of_a_film_that_it_asks_for() {
        let part = |range: &str| wanted_part(&format!("GET /film.mp4 HTTP/1.1\r\nRange: {range}\r\n"), 100);
        assert_eq!(part("bytes=0-1"), Some((0, 1)));
        assert_eq!(part("bytes=40-"), Some((40, 99)));
        assert_eq!(part("bytes=90-500"), Some((90, 99)));
        assert_eq!(part("bytes=-10"), Some((90, 99)));
        assert_eq!(part("bytes=100-"), None);
        assert_eq!(wanted_part("GET / HTTP/1.1\r\n", 100), None);
    }
}
