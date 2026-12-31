//! macOS: the app for iOS, built for the Mac with Mac Catalyst. The project for Xcode and most of the
//! work is in `ios.rs`; here is what a computer does differently: the app is a program that this
//! command starts, and a release can go to people without a store.

use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::Instant;

use crate::ios::{self, MAC, MAC_TARGET};
use crate::project::{Platform, Project};
use crate::util::{ensure_target, output, relative, remove_folder, snapshot, succeeds, wait_for_change};

/// The other kind of processor that a release is for.
const INTEL_TARGET: &str = "x86_64-apple-ios-macabi";

fn find() -> Result<Project, String> {
    if !cfg!(target_os = "macos") {
        return Err("an app for the Mac can only be built on a Mac".to_string());
    }
    Ok(Project::find()?.for_mac())
}

/// Builds the app for this computer. Returns whether it worked.
pub fn build_here(project: &Project) -> Result<bool, String> {
    ensure_target(MAC_TARGET)?;
    let folder = ios::generate(project)?;
    let built = ios::compile(project, &folder, "macosx", "debug")?
        && ios::xcodebuild(project, &folder, "Debug", MAC, "build", &["ARCHS=arm64"]);
    if !built {
        println!("Build failed (see above).");
    }
    Ok(built)
}

/// The app that [`build_here`] makes.
pub fn app(project: &Project) -> PathBuf {
    ios::derived(project).join("Build/Products/Debug-maccatalyst").join(ios::bundle(project))
}

/// Starts the program itself and not through the Finder, so that the terminal shows what it prints
/// and Ctrl-C ends it.
fn start(project: &Project, hot_file: Option<&Path>) -> Result<Child, String> {
    let program = app(project).join("Contents/MacOS/App");
    let mut start = Command::new(&program);
    start.envs(project.env());
    if let Some(hot_file) = hot_file {
        start.env("UXIDE_HOT", hot_file);
    }
    start.spawn().map_err(|error| format!("could not start {}: {error}", program.display()))
}

fn stop(running: &mut Option<Child>) {
    if let Some(mut app) = running.take() {
        let _ = app.kill();
        let _ = app.wait();
    }
}

/// `uxide run mac`: builds the app and opens its window. Ends with it; with `watch` it builds and
/// starts again after every change.
pub fn run(watch: bool) -> Result<(), String> {
    let mut project = find()?;
    let mut seen = snapshot(&project.workspace_root);
    let mut running = build_and_start(&project)?;
    if !watch {
        let Some(app) = &mut running else { return Err("the build failed".to_string()) };
        let ended = app.wait().map_err(|error| error.to_string())?;
        return if ended.success() { Ok(()) } else { Err(format!("the app ended with {ended}")) };
    }
    println!("Watching for changes. Press Ctrl-C to stop.");
    loop {
        let Some(changed) = wait_for_change(&project.workspace_root, &mut seen) else { continue };
        println!("\n{} changed.", relative(&changed, &project.workspace_root));
        match find() {
            Ok(new) => project = new,
            Err(error) => {
                println!("error: {error}");
                continue;
            }
        }
        // The old version stays until there is a new one.
        match build(&project) {
            Ok(true) => {
                stop(&mut running);
                running = start(&project, None).map_err(|error| println!("error: {error}")).ok();
            }
            Ok(false) => {}
            Err(error) => println!("error: {error}"),
        }
    }
}

fn build(project: &Project) -> Result<bool, String> {
    let started = Instant::now();
    println!("Building…");
    let built = build_here(project)?;
    if built {
        println!("Built ({:.1} s).", started.elapsed().as_secs_f32());
    }
    Ok(built)
}

fn build_and_start(project: &Project) -> Result<Option<Child>, String> {
    if build(project)? { start(project, None).map(Some) } else { Ok(None) }
}

/// Lets the app load libraries that were made after it was signed. The sandbox stays around the rest,
/// so that the app finds the same files as without `--hot`.
fn open_to_new_code(mut project: Project) -> Project {
    let rights = &mut project.config.ios.entitlements;
    rights.insert("com.apple.security.cs.disable-library-validation".to_string(), true.into());
    rights.insert(
        "com.apple.security.temporary-exception.files.absolute-path.read-only".to_string(),
        vec!["/".to_string()].into(),
    );
    project
}

/// `uxide run mac --hot`: a change in the app's `src/` is loaded into the running program, as in the
/// simulator.
pub fn run_hot() -> Result<(), String> {
    let find = || find().map(open_to_new_code);
    let mut project = find()?;
    let reload = project.generated("hot-mac");
    let _ = std::fs::remove_dir_all(&reload);
    std::fs::create_dir_all(&reload).map_err(|error| error.to_string())?;
    let hot_file = reload.join("current");
    let mut generation = 0;
    let mut running = None;
    let restart = |project: &Project, running: &mut Option<Child>, generation: &mut usize| match build(project) {
        Ok(true) if ios::publish_hot(project, &reload, &hot_file, generation, true) => {
            stop(running);
            *running = start(project, Some(&hot_file)).map_err(|error| println!("error: {error}")).ok();
            running.is_some()
        }
        Ok(_) => false,
        Err(error) => {
            println!("error: {error}");
            false
        }
    };
    let mut seen = snapshot(&project.workspace_root);
    // Whether the newest version runs, and not one from before a mistake.
    let mut is_new = restart(&project, &mut running, &mut generation);
    println!("Hot reload is on. Edit the app's `src/`. Press Ctrl-C to stop.");
    loop {
        let Some(changed) = wait_for_change(&project.workspace_root, &mut seen) else { continue };
        println!("\nChanged: {}", relative(&changed, &project.workspace_root));
        if is_new && project.is_app_code(&changed) {
            let started = Instant::now();
            if ios::publish_hot(&project, &reload, &hot_file, &mut generation, false) {
                println!("Reloaded ({:.1} s).", started.elapsed().as_secs_f32());
            }
            continue;
        }
        if !project.is_app_code(&changed) {
            println!("This is not the app's own code: restarting the app.");
        }
        match find() {
            Ok(new) => {
                project = new;
                is_new = restart(&project, &mut running, &mut generation);
            }
            Err(error) => println!("error: {error}"),
        }
    }
}

/// `uxide build mac`: an optimized app for both kinds of processors, in an image that people open and
/// drag the app out of. With `for_store` the signed file for the App Store.
pub fn ship(for_store: bool) -> Result<(), String> {
    let project = find()?;
    project.require(Platform::Mac)?;
    let has_team = project.config.ios.team.is_some();
    if for_store && !has_team {
        return Err("the App Store takes only signed apps: set `team` under [ios] in uxide.toml, \
                    see https://k18k.github.io/uxide/guide/mac.html"
            .to_string());
    }
    let started = Instant::now();
    ensure_target(MAC_TARGET)?;
    ensure_target(INTEL_TARGET)?;
    println!("Building for the Mac (release)…");
    // Only an archive can be signed for people outside of the team.
    let mut app = ios::optimized(&project, has_team)?;
    if for_store {
        ios::export(&project, "app-store-connect", "export")?;
        println!("Built and signed for the App Store: {}", ios::package(&project).display());
        println!("`uxide submit mac` uploads it.");
        return Ok(());
    }
    if has_team {
        ios::export(&project, "developer-id", "export")?;
        app = ios::package(&project).join(ios::bundle(&project));
    }
    let image = image(&project, &app)?;
    let size = std::fs::metadata(&image).map_or(0, |file| file.len());
    let is_known = has_team && notarize(&image)?;
    println!("Built ({:.1} s), {:.1} MB: {}", started.elapsed().as_secs_f32(), size as f64 / 1e6, image.display());
    if !has_team {
        println!(
            "It is signed for this computer alone, and other Macs refuse to open it: set `ios.team` in uxide.toml, \
             see https://k18k.github.io/uxide/guide/mac.html"
        );
    } else if !is_known {
        println!(
            "Apple has not looked at it yet, so other Macs refuse to open it. Set UXIDE_APPLE_KEY, UXIDE_APPLE_KEY_ID \
             and UXIDE_APPLE_ISSUER, and this command asks Apple."
        );
    }
    println!("For the App Store: `uxide build mac --archive`.");
    Ok(())
}

/// Puts the app beside a link to the folder for apps, into one file.
fn image(project: &Project, app: &Path) -> Result<PathBuf, String> {
    let name = ios::bundle(project);
    let name = name.trim_end_matches(".app");
    let folder = project.generated("mac-release");
    let inside = folder.join("image");
    remove_folder(&inside)?;
    std::fs::create_dir_all(&inside).map_err(|error| error.to_string())?;
    // Unlike a plain copy this keeps the signature.
    output(Command::new("ditto").arg(app).arg(inside.join(ios::bundle(project))))?;
    output(Command::new("ln").args(["-s", "/Applications"]).arg(inside.join("Applications")))?;
    let image = folder.join(format!("{name} {}.dmg", project.config.app.version));
    output(
        Command::new("hdiutil")
            .args(["create", "-quiet", "-ov", "-format", "UDZO", "-fs", "APFS", "-volname", name, "-srcfolder"])
            .arg(&inside)
            .arg(&image),
    )?;
    Ok(image)
}

/// Lets Apple look at the image, which takes some minutes, and puts the answer into it. Returns
/// whether there is a key to ask with.
fn notarize(image: &Path) -> Result<bool, String> {
    let read = |name: &str| std::env::var(name).unwrap_or_default();
    if ios::api_key()?.is_empty() {
        return Ok(false);
    }
    println!("Asking Apple to look at it…");
    let mut ask = Command::new("xcrun");
    ask.args(["notarytool", "submit", "--wait", "--key", &read("UXIDE_APPLE_KEY")]);
    ask.args(["--key-id", &read("UXIDE_APPLE_KEY_ID"), "--issuer", &read("UXIDE_APPLE_ISSUER")]).arg(image);
    if !succeeds(&mut ask) || !succeeds(Command::new("xcrun").args(["stapler", "staple"]).arg(image)) {
        return Err("Apple did not accept the app (see above); `xcrun notarytool log` has the reasons".to_string());
    }
    Ok(true)
}

/// `uxide submit mac`: uploads the archive to App Store Connect.
pub fn submit() -> Result<(), String> {
    ios::submit(&find()?)
}

/// `uxide open mac`: the generated project in Xcode.
pub fn open() -> Result<(), String> {
    ensure_target(MAC_TARGET)?;
    ios::open_project(&find()?)
}
