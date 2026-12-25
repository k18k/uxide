//! The `uxide` command: run and build an app on every platform without
//! opening Xcode, Android Studio or a web bundler.

mod android;
mod icons;
mod ios;
mod new;
mod project;
mod template;
mod util;
mod web;

use std::io::{BufRead, BufReader, Read};
use std::process::{Command, ExitCode, Stdio};

const USAGE: &str = "\
Usage: uxide <command>

  new <folder>
        Create a new app.

  run <platform> <platform>…   (or: run all)
        Run on several platforms at once, for example `run ios android web
        --watch`. Each line of output says which platform it is about.
        `--device` is for the iOS simulator here, or for Android when iOS
        is not among the platforms.

  run ios [--watch | --hot] [--device <simulator>]
        Build the app, install it in an iOS simulator and launch it.
        --watch   rebuild and restart after every saved change
        --hot     load changes to the app's code into the running app,
                  keeping its state
        --device  the simulator to use (default: a booted one)

  run android [--watch] [--device <serial>]
        Build the app, install it on the connected device or an emulator
        (started if none is running) and launch it.
        --device  which one, by its serial in `adb devices`; needed when
                  several are connected

  run web [--watch] [--port <number>] [--no-open]
        Build the app for the browser and serve it on a local address.
        --watch   rebuild and reload the page after every saved change

  build ios | android | web
        Make an optimized build to ship.

  check
        Compile the app for every platform in `app.platforms`, without
        building it. The quickest way to see that all of them work.

  open ios | android
        Open the generated project in Xcode or Android Studio (for signing
        and uploading).

  --version
        Print the version of this command.

The app's name, id, version and icon come from uxide.toml. The platform
projects are generated from it into `target/uxide/`; there is nothing to
maintain by hand.";

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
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
    let (mut watch, mut hot, mut open) = (false, false, true);
    let mut device = None;
    let mut port = 9000;
    let mut rest = arguments.iter();
    while let Some(argument) = rest.next() {
        match argument.as_str() {
            "--watch" | "-w" => watch = true,
            "--hot" => hot = true,
            "--no-open" => open = false,
            "--device" => {
                device = Some(
                    rest.next()
                        .ok_or("`--device` needs the name or id of a simulator, or the serial of an Android device")?
                        .clone(),
                )
            }
            "--port" => {
                let value = rest.next().ok_or("`--port` needs a number")?;
                port = value.parse().map_err(|_| format!("`{value}` is not a port number"))?;
            }
            "--help" | "-h" => {
                println!("{USAGE}");
                return Ok(());
            }
            "--version" | "-V" => {
                println!("uxide {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            flag if flag.starts_with('-') => return Err(format!("unknown option `{flag}`\n\n{USAGE}")),
            word => words.push(word),
        }
    }

    if let ["run", platforms @ ..] = words.as_slice()
        && (platforms.len() > 1 || platforms == ["all"])
    {
        let all: Vec<&str>;
        let platforms = if platforms == ["all"] {
            all = project::Project::find()?.config.app.platforms.iter().map(|platform| platform.name()).collect();
            &all[..]
        } else {
            platforms
        };
        return run_together(platforms, watch, hot, device.as_deref(), port, open);
    }

    match words.as_slice() {
        ["new", folder] => new::run(folder),
        ["run", "ios"] if hot => ios::run_hot(device.as_deref()),
        ["run", "ios"] => ios::run(device.as_deref(), watch),
        ["run", "android"] => android::run(device.as_deref(), watch),
        ["run", "web"] => web::run(watch, port, open),
        ["build", "ios"] => ios::build(),
        ["build", "android"] => android::build(),
        ["build", "web"] => web::build(),
        ["check"] => check(),
        ["open", "ios"] => ios::open(),
        ["open", "android"] => android::open(),
        [] => {
            println!("{USAGE}");
            Ok(())
        }
        _ => Err(format!("unknown command `{}`\n\n{USAGE}", words.join(" "))),
    }
}

/// `uxide check`: compiles the app for every platform it is for, without
/// building it. Finds, for example, a native module that needs a fallback.
fn check() -> Result<(), String> {
    let project = project::Project::find()?;
    let mut failed = Vec::new();
    for platform in &project.config.app.platforms {
        let target = match platform {
            project::Platform::Ios => ios::SIMULATOR_TARGET,
            project::Platform::Android => android::CHECK_TARGET,
            project::Platform::Web => web::TARGET,
        };
        util::ensure_target(target)?;
        println!("Checking {}…", platform.name());
        let mut check = Command::new("cargo");
        check.current_dir(&project.dir).args(["check", "--quiet", "-p", &project.package, "--lib", "--target", target]);
        let compiles = match platform {
            project::Platform::Web => web::run_cargo(&mut check)?,
            _ => util::succeeds(&mut check),
        };
        if !compiles {
            failed.push(platform.name());
        }
    }
    if failed.is_empty() {
        println!("The app compiles for every platform it is for.");
        Ok(())
    } else {
        Err(format!("does not compile for: {}", failed.join(", ")))
    }
}

/// Runs several platforms at once: one copy of this command per platform,
/// with every line of their output marked with the platform's name.
fn run_together(
    platforms: &[&str],
    watch: bool,
    hot: bool,
    device: Option<&str>,
    port: u16,
    open: bool,
) -> Result<(), String> {
    if let Some(unknown) = platforms.iter().find(|platform| !["ios", "android", "web"].contains(platform)) {
        return Err(format!("unknown platform `{unknown}`: choose from ios, android, web"));
    }
    let program = std::env::current_exe().map_err(|error| format!("could not find this command: {error}"))?;
    let width = platforms.iter().map(|platform| platform.len()).max().unwrap_or(0);

    let mut running = Vec::new();
    for platform in platforms {
        let mut command = Command::new(&program);
        command.args(["run", platform]);
        match *platform {
            "ios" => {
                // Hot reload exists on iOS only; the others restart instead.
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
                if watch || hot {
                    command.arg("--watch");
                }
            }
            _ => {
                if watch || hot {
                    command.arg("--watch");
                }
                if let Some(device) = device.filter(|_| !platforms.contains(&"ios")) {
                    command.args(["--device", device]);
                }
            }
        }
        let mut child = command
            // The child stops when this pipe closes, that is when this command ends.
            .env(FOLLOW, "1")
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
