//! The `uxide` command: run and build an app on every platform without
//! opening Xcode, Android Studio or a web bundler.

mod android;
mod ci;
mod clean;
mod doctor;
mod elf;
mod entry;
mod firebase;
mod fmt;
mod gtk;
mod hot;
mod icons;
mod inspector;
mod ios;
mod mac;
mod new;
mod patch;
mod preview;
mod privacy;
mod program;
mod project;
mod qr;
mod server;
mod settings;
mod sha256;
mod splash;
mod submit;
mod symbolicate;
mod template;
mod test;
mod upgrade;
mod util;
mod web;
mod windows;
mod xcode;

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read};
use std::process::{Command, ExitCode, Stdio};
use std::sync::atomic::Ordering;

const USAGE: &str = "\
Usage: uxide <command>

  new <folder>
        Create a new app. `new .` creates it in the current folder, for example
        in a fresh clone of an empty repository.
        --template    with more than one screen: `tabs`, `sign-in` for an area
                      that opens after signing in, or `server` for a list with
                      details and its server in Rust
        --ci github   with a workflow, as `ci` writes it
        --module      a crate with native code of its own instead, and an app to
                      try it: `uxide new --module uxide-pedometer`

  ci github
        Write a workflow that tests every push, and signs and uploads the app
        for every tag.

  run <platform> <platform>…   (or: run all)
        Run on several platforms at once, for example `run ios android web
        --watch`. Each line of output says which platform it is about.
        `--device` is for the iOS simulator here, or for Android when iOS
        is not among the platforms.

        An app with a server in Rust: the server starts first, on every
        platform, and ends with this command. `server` under [run] in
        uxide.toml says which one, and --no-server leaves it out.

  run ios [--watch | --hot] [--device <simulator>]
        Build the app, install it in an iOS simulator and launch it.
        --watch   rebuild and restart after every saved change
        --hot     load changes to the app's code into the running app,
                  keeping its state
        --device  the simulator to use (default: a booted one)

  run android [--watch | --hot] [--device <serial>]
        Build the app, install it on the connected device or an emulator
        (started if none is running) and launch it.
        --device  which one, by its serial in `adb devices`; needed when
                  several are connected

  run web [--watch | --hot] [--phone] [--port <number>] [--no-open]
        Build the app for the browser and serve it on a local address.
        --watch   rebuild and reload the page after every saved change
        --hot     the same, and the app keeps its state and its screens
        --phone   also serve it to other devices in your network, and show a
                  QR code that opens it on a phone

  run gtk [--watch | --hot]
        Build the app as a program for this computer and open its window.
        --watch   rebuild and restart after every saved change
        --hot     load changes of the app's code into the running app

  run windows [--watch | --hot]
        Build the app as a program for this computer and open its window.
        --watch   rebuild and restart after every saved change
        --hot     the same, and the app keeps its state and its screens

  run mac [--watch | --hot]
        Build the app as a program for this Mac and open its window.
        --watch   rebuild and restart after every saved change
        --hot     load changes of the app's code into the running app

  run --preview [--port <number>]
        Show the app on a phone without building it for that phone: scan the
        QR code with the app Uxide Preview. Changes load by themselves, and
        the app keeps its state. Code of your own in Swift or Kotlin is left
        out.

  preview install ios | android [--device <name or serial>]
        Put the app Uxide Preview on your phone. On an iPhone that needs
        `team` under [ios] in the uxide.toml of your app; without an iPhone
        it goes into a simulator.

  With every `run`:
        --inspect  show the elements and signals of the running app, and what
                  has changed why, on a page in your browser
        --env <NAME>=<value>   what `uxide::env(NAME)` returns in the app;
                  may be repeated, and `[run.env]` in uxide.toml does the same

  test ios | android | web …   (or: test all)
        Run the tests in the module with `#[uxide::tests]` on a simulator, an
        emulator or in a browser without a window, with real touches.
        `cargo test` runs the same tests without a device.
        --only <text>   only the tests with this in their name
        --device        as with `run`

  build ios | android | web | gtk | windows | mac
        Make an optimized build to ship. For Windows a folder with the app, and
        an archive of it; an installer only with --msi. For Linux packages for Debian and
        Ubuntu, Fedora and openSUSE, and Arch, an archive for others, and a
        manifest for Flatpak; for the Mac an image to open.
        --archive   iOS and Mac: signed for the App Store
        --bundle    Android: signed for Google Play
        --test-key  Android: signed with the debug key of this computer, to try
                    it on a phone
        --msi       Windows: an installer too
        --arch <names>  with commas between them. gtk: x86_64, aarch64, armv7 or
                        all; this computer's without it. Android: arm64-v8a,
                        armeabi-v7a, x86_64 or all; all without it

  submit ios | mac | android
        Upload that build: to TestFlight, or to a track of Google Play.
        --track <name>  Android: internal (the default), alpha, beta or
                        production

  patch ios android
        Make a newer version of the components with `#[component(patchable)]`
        for the app that is in the stores already, signed and ready to upload
        to your server.
        --back   take the patches back: phones return to what was in the store

  patch keys
        Make the two keys that sign patches, and say what to write into
        uxide.toml.

  symbolicate <file>
        Name the functions and lines in the JSON of a `CrashReport`.

  doctor
        Check that everything the app's platforms need is installed, and say
        how to get what is missing.

  clean [--all]
        Delete old builds of the app to make space on the disk: release builds,
        the generated projects and those of --hot. The names for crash reports
        stay.
        --all    everything that can be built again; the next build takes long

  upgrade [<version>]
        Take the newest version of Uxide, or this one: installs this command in
        it, raises it in the project, and writes code anew where names have
        changed.

  check
        Compile the app for every platform in `#[uxide::main(…)]`, without
        building it. The quickest way to see that all of them work.

  fmt [--check] [<file>…]
        Format the Rust files of the workspace: `cargo fmt`, and the inside of
        `ux!` too. --check changes nothing and fails if there is something to do.
        --stdin formats what an editor sends.

  open ios | android | mac
        Open the generated project in Xcode or Android Studio (for signing
        and uploading).

  --variant <name>
              Another build of the app, as `[variant.<name>]` in uxide.toml
              describes it: with run, build, submit, test, check, open and
              symbolicate.
  --verbose   Show everything that Xcode and Gradle print.
  --version   Print the version of this command.

The app's name, id, version and icon come from uxide.toml. The platform
projects are generated from it into `target/uxide/`; there is nothing to
maintain by hand.";

fn main() -> ExitCode {
    let arguments: Vec<String> =
        std::env::args_os().skip(1).map(|argument| argument.to_string_lossy().into_owned()).collect();
    if let [first, library, ..] = arguments.as_slice()
        && first == patch::DESCRIBE
    {
        return match patch::load(library) {
            Ok(()) => ExitCode::SUCCESS,
            Err(message) => {
                eprintln!("{message}");
                ExitCode::FAILURE
            }
        };
    }
    // During `--hot`, Cargo runs this command in the place of the compiler. See `hot`.
    if let Some(folder) = std::env::var_os(hot::RECORD) {
        let asked: Vec<_> = std::env::args_os().skip(1).collect();
        return hot::as_compiler(folder.as_ref(), &asked);
    }
    // Without Visual Studio, Rust asks this command for libraries of Windows. See `windows::prepare`.
    let asked: Vec<_> = std::env::args_os().skip(1).collect();
    if windows::is_for_rust(&asked) {
        return match windows::write_imports(&asked) {
            Ok(()) => ExitCode::SUCCESS,
            Err(message) => {
                eprintln!("{message}");
                ExitCode::FAILURE
            }
        };
    }
    match run(&arguments) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}

/// Set for the copies of this command that `run` with several platforms starts.
const FOLLOW: &str = "UXIDE_FOLLOW";

fn run(arguments: &[String]) -> Result<(), String> {
    if std::env::var_os(FOLLOW).is_some() {
        // Started by another `uxide`: stop when it does, however it ends.
        std::thread::spawn(|| {
            let _ = std::io::copy(&mut std::io::stdin(), &mut std::io::sink());
            std::process::exit(0);
        });
    }
    let mut words = Vec::new();
    let (mut watch, mut hot, mut open, mut phone, mut inspect) = (false, false, true, false, false);
    let mut env = BTreeMap::new();
    let mut device = None;
    let mut only = None;
    let (mut for_store, mut track, mut ci, mut template) = (None, None, None, None);
    let (mut as_module, mut only_check, mut from_stdin, mut back) = (false, false, false, false);
    let mut with_server = true;
    let mut as_preview = false;
    let mut port = None;
    let (mut architectures, mut test_key, mut msi, mut all) = (None, false, false, false);
    let mut rest = arguments.iter();
    while let Some(argument) = rest.next() {
        match argument.as_str() {
            "--watch" | "-w" => watch = true,
            "--hot" => hot = true,
            "--no-open" => open = false,
            "--no-server" => with_server = false,
            "--phone" => phone = true,
            "--preview" => as_preview = true,
            "--inspect" => inspect = true,
            "--archive" | "--bundle" => for_store = Some(argument.as_str()),
            "--test-key" => test_key = true,
            "--msi" => msi = true,
            "--all" => all = true,
            "--arch" => {
                let names =
                    rest.next().ok_or("`--arch` needs architectures, such as `aarch64`, with commas between them")?;
                architectures = Some(names.as_str());
            }
            "--module" => as_module = true,
            "--template" => {
                template = Some(rest.next().ok_or("`--template` needs a name: tabs, sign-in or server")?.as_str());
            }
            "--check" => only_check = true,
            "--stdin" => from_stdin = true,
            "--back" => back = true,
            "--ci" => ci = Some(rest.next().ok_or("`--ci` needs the name of a host: `github`")?.as_str()),
            "--track" => track = Some(rest.next().ok_or("`--track` needs a name, such as `internal`")?.as_str()),
            "--verbose" => util::VERBOSE.store(true, Ordering::Relaxed),
            "--env" => {
                let pair = rest.next().and_then(|pair| pair.split_once('='));
                let (name, value) =
                    pair.ok_or("`--env` needs a name and a value, like `--env API_URL=http://localhost:8008`")?;
                env.insert(name.to_string(), value.to_string());
            }
            "--device" => {
                device = Some(
                    rest.next()
                        .ok_or("`--device` needs the name or id of a simulator, or the serial of an Android device")?
                        .clone(),
                )
            }
            "--variant" => {
                let name = rest.next().ok_or("`--variant` needs the name of one in uxide.toml, such as `staging`")?;
                let _ = project::VARIANT.set(name.clone());
            }
            "--only" => only = Some(rest.next().ok_or("`--only` needs a part of a test's name")?.clone()),
            "--port" => {
                let value = rest.next().ok_or("`--port` needs a number")?;
                port = Some(value.parse().map_err(|_| format!("`{value}` is not a port number"))?);
            }
            "--help" | "-h" => {
                println!("{USAGE}");
                return Ok(());
            }
            "--version" | "-V" => {
                println!("uxide {}", crate::project::VERSION);
                return Ok(());
            }
            flag if flag.starts_with('-') => return Err(format!("unknown option `{flag}`\n\n{USAGE}")),
            word => words.push(word),
        }
    }

    // It serves the network by itself, and for its own port.
    phone |= as_preview;
    let wanted_port = port;
    let port = port.unwrap_or(9000);
    // The command line wins over the environment, which a CI may prefer.
    if let Some(name) = std::env::var("UXIDE_VARIANT").ok().filter(|name| !name.is_empty()) {
        let _ = project::VARIANT.set(name);
    }

    let options = Together { watch, hot, open, phone, inspect, port, device: device.as_deref(), env: env.clone() };

    // Before anything is compiled, the server too.
    if let ["run" | "test" | "build" | "open", platforms @ ..] = words.as_slice() {
        let wanted: Vec<_> = platforms.iter().filter_map(|name| project::Platform::named(name)).collect();
        if !wanted.is_empty() {
            let project = project::Project::find()?;
            wanted.into_iter().try_for_each(|platform| project.require(platform))?;
        }
    }
    if matches!(words.first(), Some(&("run" | "test" | "build"))) && std::env::var_os(FOLLOW).is_none() {
        clean::warn();
    }
    if let [command @ ("run" | "test"), platforms @ ..] = words.as_slice()
        && (platforms.len() > 1 || platforms == ["all"] || (*command == "test" && !platforms.is_empty()))
    {
        let all: Vec<&str>;
        let platforms = if platforms == ["all"] {
            all = project::Project::find()?.entry.platforms.iter().map(|platform| platform.name()).collect();
            &all[..]
        } else {
            platforms
        };
        if *command == "test" {
            let _ = project::ENV.set(env);
            return test::run(platforms, only.as_deref(), device.as_deref());
        }
        let _ = project::ENV.set(env);
        let server = if with_server { server::start(&project::Project::find()?, watch || hot, phone)? } else { None };
        return run_together(platforms, &options).map(|()| stay(server.is_some()));
    }

    let inspect = inspect && words.first() == Some(&"run");
    if inspect {
        let port = inspector::start(open)?;
        env.insert("UXIDE_INSPECT".to_string(), format!("http://localhost:{port}{}", inspector::place()));
        let _ = project::INSPECT.set(port);
    }
    let _ = project::ENV.set(env);
    // It ends when this function does.
    let server = match words.as_slice() {
        ["run"] if as_preview && with_server => server::start(&project::Project::find()?, true, phone)?,
        ["run", _] if with_server => server::start(&project::Project::find()?, watch || hot, phone)?,
        _ => None,
    };
    let stays = inspect || server.is_some();

    match words.as_slice() {
        ["new", folder] if as_module => new::run_module(folder),
        ["new", folder] => {
            new::run(folder, template)?;
            ci.map_or(Ok(()), |host| ci::write(host, std::path::Path::new(folder), None))
        }
        ["run"] if as_preview => preview::run(wanted_port),
        ["run", ..] if as_preview => {
            Err("`--preview` is for every phone that scans the code: write `uxide run --preview`".to_string())
        }
        ["preview", "install", platform] => preview::install(platform, device.as_deref()),
        ["preview", ..] => Err("say for which phone: `uxide preview install ios` or `android`".to_string()),
        ["ci", host] => ci::run(host),
        ["run", "ios"] if hot => ios::run_hot(device.as_deref()),
        ["run", "ios"] => ios::run(device.as_deref(), watch).map(|()| stay(stays)),
        ["run", "android"] if hot => android::run_hot(device.as_deref()),
        ["run", "android"] => android::run(device.as_deref(), watch).map(|()| stay(stays)),
        ["run", "web"] => {
            let way = match (hot, watch) {
                (true, _) => web::Way::Hot,
                (_, true) => web::Way::Watch,
                _ => web::Way::Once,
            };
            web::run(way, port, open, phone)
        }
        ["run", "gtk"] if hot => gtk::run_hot(),
        ["run", "gtk"] => gtk::run(watch),
        ["build", "gtk"] => gtk::build(architectures.map(gtk::Processor::read).transpose()?),
        ["run", "windows"] => windows::run(match (hot, watch) {
            (true, _) => program::Way::Hot,
            (_, true) => program::Way::Watch,
            _ => program::Way::Once,
        }),
        ["build", "windows"] => windows::build(msi),
        ["run", "mac"] if hot => mac::run_hot(),
        ["run", "mac"] => mac::run(watch),
        ["build", "mac"] => mac::ship(for_store == Some("--archive")),
        ["open", "mac"] => mac::open(),
        ["build", "ios"] => ios::build(for_store == Some("--archive")),
        ["build", "android"] => android::build(for_store == Some("--bundle"), test_key, architectures),
        ["submit", platform] => submit::run(platform, track),
        ["patch", "keys"] => patch::make_keys(),
        ["patch", platforms @ ..] if !platforms.is_empty() => patch::run(platforms, back),
        ["patch"] => Err("say for which phones: `uxide patch ios android`".to_string()),
        ["symbolicate", report] => symbolicate::run(report),
        ["build", "web"] => web::build(),
        ["test"] => {
            Err("say where: `uxide test ios`, `android`, `web`, `mac` or `all`. `cargo test` needs no device."
                .to_string())
        }
        ["check"] => check(),
        ["fmt"] if from_stdin => fmt::stdin(),
        ["fmt", paths @ ..] => fmt::run(paths, only_check),
        ["doctor"] => doctor::run(),
        ["clean"] => clean::run(all),
        ["upgrade"] => upgrade::run(None),
        ["upgrade", version] => upgrade::run(Some(version)),
        ["open", "ios"] => ios::open(),
        ["open", "android"] => android::open(),
        [] => {
            println!("{USAGE}");
            Ok(())
        }
        _ => Err(format!("unknown command `{}`\n\n{USAGE}", words.join(" "))),
    }
}

/// Keeps the inspector's page and the server going after the app has started.
fn stay(stays: bool) {
    if stays {
        println!("Press Ctrl-C to stop.");
        loop {
            std::thread::park();
        }
    }
}

/// `uxide check`: compiles the app for every platform it is for, without
/// building it. Finds, for example, a native module that needs a fallback.
fn check() -> Result<(), String> {
    let project = project::Project::find()?;
    let mut failed = Vec::new();
    for platform in &project.entry.platforms {
        if *platform == project::Platform::Gtk
            && let Err(reason) = gtk::libraries()
        {
            // The others can be checked all the same, on a Mac for example.
            println!("Linux was NOT checked: {reason}");
            continue;
        }
        if *platform == project::Platform::Windows && !cfg!(windows) {
            println!("Windows was NOT checked: that can only be done on Windows");
            continue;
        }
        let target = match platform {
            project::Platform::Ios => ios::SIMULATOR_TARGET,
            project::Platform::Android => android::CHECK_TARGET,
            project::Platform::Web => web::TARGET,
            project::Platform::Gtk | project::Platform::Windows => "",
            project::Platform::Mac => ios::MAC_TARGET,
        };
        println!("Checking {}…", platform.name());
        let mut check = Command::new("cargo");
        check.current_dir(&project.dir).args(["check", "--quiet", "-p", &project.package, "--lib"]);
        let is_program = matches!(platform, project::Platform::Gtk | project::Platform::Windows);
        if is_program {
            let flags =
                if *platform == project::Platform::Windows { windows::prepare(&mut check)? } else { Vec::new() };
            program::switch(&mut check, *platform, &flags);
            // Apart from the builds without the switch, which would be thrown away each time.
            check.arg("--target-dir").arg(program::target(&project, *platform));
        } else {
            util::ensure_target(target)?;
            check.args(["--target", target]);
            if *platform == project::Platform::Android {
                android::aim_check(&mut check, &project);
            }
        }
        check.envs(project.build_env());
        if is_program {
            check.env("UXIDE_PACKAGES", "");
        }
        let compiles = match platform {
            project::Platform::Web => web::run_cargo(&mut check)?,
            _ => util::succeeds(&mut check),
        };
        if !compiles {
            failed.push(platform.name());
        }
    }
    if project.packages().is_some() {
        util::ensure_target(patch::TARGET)?;
        println!("Checking its packages…");
        let mut check = Command::new("cargo");
        check.current_dir(&project.dir).args(["check", "--quiet", "-p", &project.package, "--lib"]);
        if !util::succeeds(check.args(["--target", patch::TARGET]).envs(project.build_env())) {
            failed.push("packages");
        }
    }
    if failed.is_empty() {
        println!("The app compiles for every platform it is for.");
        Ok(())
    } else {
        Err(format!("does not compile for: {}", failed.join(", ")))
    }
}

/// The options of `run` for several platforms.
struct Together<'a> {
    watch: bool,
    hot: bool,
    open: bool,
    phone: bool,
    inspect: bool,
    port: u16,
    device: Option<&'a str>,
    env: BTreeMap<String, String>,
}

/// Runs several platforms at once: one copy of this command per platform,
/// with every line of their output marked with the platform's name.
fn run_together(platforms: &[&str], options: &Together) -> Result<(), String> {
    let Together { watch, hot, open, phone, inspect, port, device, ref env } = *options;
    const ALL: [&str; 6] = ["ios", "android", "web", "gtk", "windows", "mac"];
    if let Some(unknown) = platforms.iter().find(|platform| !ALL.contains(platform)) {
        return Err(format!("unknown platform `{unknown}`: choose from {}", ALL.join(", ")));
    }
    let program = std::env::current_exe().map_err(|error| format!("could not find this command: {error}"))?;
    let width = platforms.iter().map(|platform| platform.len()).max().unwrap_or(0);

    let mut running = Vec::new();
    for platform in platforms {
        let mut command = Command::new(&program);
        command.args(["run", platform]);
        if let Some(variant) = project::VARIANT.get() {
            command.args(["--variant", variant]);
        }
        for (name, value) in env {
            command.args(["--env", &format!("{name}={value}")]);
        }
        if inspect {
            command.arg("--inspect");
        }
        if util::VERBOSE.load(Ordering::Relaxed) {
            command.arg("--verbose");
        }
        match *platform {
            "ios" => {
                command.args(if hot {
                    &["--hot"][..]
                } else if watch {
                    &["--watch"][..]
                } else {
                    &[]
                });
                if let Some(device) = device {
                    command.args(["--device", device]);
                }
            }
            "web" => {
                command.args(["--port", &port.to_string()]);
                if !open {
                    command.arg("--no-open");
                }
                if phone {
                    command.arg("--phone");
                }
                if watch || hot {
                    command.arg(if hot { "--hot" } else { "--watch" });
                }
            }
            _ => {
                if watch || hot {
                    command.arg(if hot { "--hot" } else { "--watch" });
                }
                if let Some(device) = device.filter(|_| !platforms.contains(&"ios")) {
                    command.args(["--device", device]);
                }
            }
        }
        let mut child = command
            // The child stops when this pipe closes, that is when this command ends.
            .env(FOLLOW, "1")
            .env(server::STARTED, server::started())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| format!("could not start {platform}: {error}"))?;
        let label = format!("{platform:<width$} |");
        let readers = [
            child.stdout.take().map(|stream| relay(stream, label.clone())),
            child.stderr.take().map(|stream| relay(stream, label)),
        ];
        running.push((*platform, child, readers));
    }
    let _inputs: Vec<_> = running.iter_mut().map(|(_, child, _)| child.stdin.take()).collect();

    // Ctrl-C reaches the children too, since they share this terminal.
    let mut failed = Vec::new();
    for (platform, mut child, readers) in running {
        let finished = child.wait().map_err(|error| format!("lost track of {platform}: {error}"))?;
        for reader in readers.into_iter().flatten() {
            let _ = reader.join();
        }
        if !finished.success() {
            failed.push(platform);
        }
    }
    if failed.is_empty() { Ok(()) } else { Err(format!("failed on: {}", failed.join(", "))) }
}

/// Prints each line of `stream` behind `label`.
fn relay(stream: impl Read + Send + 'static, label: String) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        for line in BufReader::new(stream).lines().map_while(Result::ok) {
            println!("{label} {line}");
        }
    })
}
