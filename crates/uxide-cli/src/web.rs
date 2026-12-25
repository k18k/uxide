//! Web: generate the page, compile to WebAssembly, serve it.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use crate::icons;
use crate::project::{Platform, Project};
use crate::template::{self, Values, modules};
use crate::util::{ensure_target, output, relative, snapshot, succeeds, wait_for_change, write_if_changed, xml};

pub const TARGET: &str = "wasm32-unknown-unknown";

/// Writes the page for this app and returns the modules of Uxide it needs.
/// `compiled` is the app's code.
fn generate(project: &Project, compiled: Vec<u8>) -> Result<Vec<modules::Source>, String> {
    let folder = project.generated("web");
    let config = &project.config;
    let theme = config.web.theme_color.clone().unwrap_or_else(|| "#ffffff".to_string());

    let mut values = Values::new();
    values.insert("web_title", xml(config.web.title.as_deref().unwrap_or(&config.app.name)));
    values.insert("web_lang", xml(config.web.lang.as_deref().unwrap_or("en")));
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
    let used = modules::used(modules::WEB, &[compiled]);
    let own = |source: &str| source.split_once('\n').map_or(String::new(), |(_, code)| format!("{code}\n"));
    values.insert("web_modules", used.iter().map(|(_, source)| own(source)).collect());
    template::write(template::WEB, &folder, &values)?;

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
    let result = command
        .stdin(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|error| format!("could not run cargo: {error}"))?;
    for line in String::from_utf8_lossy(&result.stderr).lines() {
        let noise = line.contains("dropping unsupported crate type")
            || (line.contains("generated 1 warning") && line.contains("uxide"));
        if !noise && !line.trim().is_empty() {
            eprintln!("{line}");
        }
    }
    Ok(result.status.success())
}

/// Compiles the app to WebAssembly into the page's `pkg/`. Returns the code,
/// or nothing if the compiler has complained.
fn compile(project: &Project, release: bool) -> Result<Option<Vec<u8>>, String> {
    project.require(Platform::Web)?;
    let folder = project.generated("web");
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
        build.arg("--release");
    }
    if !run_cargo(&mut build)? {
        return Ok(None);
    }

    let profile = if release { "release" } else { "debug" };
    let module = project.target_dir.join(TARGET).join(profile).join(format!("{}.wasm", project.lib));
    output(
        Command::new(&tool)
            .args(["--target", "web", "--no-typescript", "--out-dir"])
            .arg(folder.join("pkg"))
            .arg(&module),
    )?;
    std::fs::read(&module).map(Some).map_err(|error| format!("could not read {}: {error}", module.display()))
}

fn build_now(project: &Project, release: bool) -> bool {
    let started = Instant::now();
    println!("Building…");
    let result = compile(project, release).and_then(|code| code.map(|code| generate(project, code)).transpose());
    match result {
        Ok(Some(used)) => {
            println!("Built ({:.1} s).", started.elapsed().as_secs_f32());
            if let Some(names) = modules::left_out(modules::WEB, &used).filter(|_| release) {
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

/// `uxide run web`: build and serve on a local address; with `watch`, rebuild
/// on every change and tell the open page to reload.
pub fn run(watch: bool, port: u16, open: bool) -> Result<(), String> {
    let mut project = Project::find()?;
    let mut seen = snapshot(&project.workspace_root);
    if !build_now(&project, false) && !watch {
        return Err("the build failed".to_string());
    }

    // `localhost` is both 127.0.0.1 and ::1, and a browser may try either.
    // Listening on exactly these two also works where something else takes
    // the port on every address, as AirPlay does with 5000 on a Mac.
    let listener =
        TcpListener::bind(("127.0.0.1", port)).map_err(|error| format!("could not listen on port {port}: {error}"))?;
    let listeners = [Some(listener), TcpListener::bind(("::1", port)).ok()];
    let base = project.config.web.base.clone().unwrap_or_else(|| "/".to_string());
    let address = format!("http://localhost:{port}{base}");
    // Counts successful builds; the page polls it to know when to reload.
    let version = Arc::new(AtomicUsize::new(1));
    {
        for listener in listeners.into_iter().flatten() {
            let (folder, base, version) = (project.generated("web"), base.clone(), version.clone());
            std::thread::spawn(move || {
                for connection in listener.incoming().flatten() {
                    let (folder, base, version) = (folder.clone(), base.clone(), version.clone());
                    std::thread::spawn(move || serve(connection, &folder, &base, &version, watch));
                }
            });
        }
    }
    println!("Serving {address}");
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

    println!("Watching for changes. Press Ctrl-C to stop.");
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
    let folder = project.generated("web");
    std::fs::copy(folder.join("index.html"), folder.join("404.html"))
        .map_err(|error| format!("could not write 404.html: {error}"))?;
    println!("The site is in {}", folder.display());
    println!("Upload that folder to any static host. It should answer every unknown address with index.html.");
    Ok(())
}

/// Added to the page in `--watch` mode: reloads it after a new build.
const RELOAD_SCRIPT: &str = "<script>
(() => {
  let seen = null;
  setInterval(async () => {
    try {
      const now = await (await fetch('/__uxide_version', { cache: 'no-store' })).text();
      if (seen !== null && now !== seen) location.reload();
      seen = now;
    } catch {}
  }, 400);
})();
</script>";

/// Answers one HTTP request with a file from `folder`.
fn serve(mut connection: TcpStream, folder: &Path, base: &str, version: &AtomicUsize, watch: bool) {
    let mut request = [0_u8; 4096];
    let Ok(length) = connection.read(&mut request) else {
        return;
    };
    let request = String::from_utf8_lossy(&request[..length]);
    let path = request.split_whitespace().nth(1).unwrap_or("/");
    let path = path.split(['?', '#']).next().unwrap_or("/");
    // A page the browser navigates to, as opposed to a file the page loads.
    let page = request.lines().any(|line| {
        line.split_once(':')
            .is_some_and(|(name, value)| name.eq_ignore_ascii_case("accept") && value.contains("text/html"))
    });
    // The site may be set up for a folder of its host.
    let path = path.strip_prefix(base.trim_end_matches('/')).filter(|rest| rest.starts_with('/')).unwrap_or(path);

    let (status, kind, body) = if path == "/__uxide_version" {
        ("200 OK", "text/plain", version.load(Ordering::SeqCst).to_string().into_bytes())
    } else {
        let mut relative = if path == "/" { "index.html" } else { path.trim_start_matches('/') };
        if page && !folder.join(relative).is_file() {
            // An address of the app, such as /orders/7.
            relative = "index.html";
        }
        // Only plain paths inside the folder: nothing that climbs out of it.
        let safe = !relative.split('/').any(|part| part == ".." || part.starts_with('.'));
        match std::fs::read(folder.join(relative)).ok().filter(|_| safe) {
            Some(mut body) => {
                let kind = match relative.rsplit('.').next() {
                    Some("html") => "text/html; charset=utf-8",
                    Some("js") => "text/javascript; charset=utf-8",
                    Some("wasm") => "application/wasm",
                    Some("css") => "text/css; charset=utf-8",
                    Some("svg") => "image/svg+xml",
                    Some("png") => "image/png",
                    Some("jpg" | "jpeg") => "image/jpeg",
                    Some("json" | "webmanifest") => "application/json",
                    Some("ttf") => "font/ttf",
                    Some("otf") => "font/otf",
                    _ => "application/octet-stream",
                };
                if watch && relative.ends_with(".html") {
                    body.extend_from_slice(RELOAD_SCRIPT.as_bytes());
                }
                ("200 OK", kind, body)
            }
            None => ("404 Not Found", "text/plain", b"Not found".to_vec()),
        }
    };
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = connection.write_all(head.as_bytes());
    let _ = connection.write_all(&body);
}
