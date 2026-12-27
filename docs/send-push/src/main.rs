//! Sends one message to one device, see README.md.

use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use send_push::{Apple, Firebase, Message, Outcome, Request, Web, outcome};
use serde_json::Value;

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let (file, title, text, link) = match arguments.as_slice() {
        [command] if command == "keys" => {
            let (public, private) = Web::keys()?;
            println!("VAPID_PUBLIC={public}\nVAPID_PRIVATE={private}");
            println!(
                "The public one is also `push_key` under [web] in uxide.toml. Keep the private one on your server."
            );
            return Ok(());
        }
        [file, title, text] => (file, title, text, None),
        [file, title, text, link] => (file, title, text, Some(link.clone())),
        _ => return Err("send-push keys\nsend-push <token.json> <title> <text> [<link>]".into()),
    };
    let token: Value = serde_json::from_str(&read(file)?).map_err(|error| format!("{file}: {error}"))?;
    let value = |name: &str| token[name].as_str().ok_or_else(|| format!("{file} has no `{name}`"));
    let message = Message { title: title.clone(), text: text.clone(), link, data: Vec::new() };
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|error| error.to_string())?.as_secs();
    let request = match value("service")? {
        service @ ("apns" | "apns-sandbox") => {
            let key = read(&env("APNS_KEY")?)?;
            let apple = Apple::new(&key, &env("APNS_KEY_ID")?, &env("APNS_TEAM")?, &env("APNS_TOPIC")?)?;
            apple.request(&apple.proof(now)?, value("token")?, service == "apns-sandbox", &message)
        }
        "fcm" => {
            let firebase = Firebase::new(&read(&env("FIREBASE_ACCOUNT")?)?)?;
            let (status, answer) = send(&firebase.sign_in(now)?)?;
            let answer: Value = serde_json::from_str(&answer).unwrap_or_default();
            let access =
                answer["access_token"].as_str().ok_or_else(|| format!("Google answered {status}: {answer}"))?;
            firebase.request(access, value("token")?, &message)
        }
        "web" => {
            let web = Web::new(&env("VAPID_PUBLIC")?, &env("VAPID_PRIVATE")?, &env("VAPID_SUBJECT")?)?;
            web.request(value("token")?, &message, now)?
        }
        other => return Err(format!("`{other}` is not a service I know")),
    };
    let (status, answer) = send(&request)?;
    match outcome(status, &answer) {
        Outcome::Sent => println!("Sent."),
        Outcome::Gone => println!("This token is not valid any more ({status}): delete it. {answer}"),
        Outcome::Refused(why) => return Err(why),
    }
    Ok(())
}

fn env(name: &str) -> Result<String, String> {
    std::env::var(name).map_err(|_| format!("set {name}, see README.md"))
}

fn read(file: &str) -> Result<String, String> {
    std::fs::read_to_string(file).map_err(|error| format!("{file}: {error}"))
}

/// Sends a request with curl, which is on every computer and knows HTTP/2.
/// Returns the status and the answer.
fn send(request: &Request) -> Result<(u16, String), String> {
    // Over its input, since others on this computer can see the arguments.
    let text = |text: &str| text.replace('\\', "\\\\").replace('"', "\\\"");
    let mut config = format!("url = \"{}\"\n", text(&request.url));
    for (name, value) in &request.headers {
        config.push_str(&format!("header = \"{name}: {}\"\n", text(value)));
    }
    let body = std::env::temp_dir().join(format!("send-push-{}", std::process::id()));
    std::fs::write(&body, &request.body).map_err(|error| format!("{}: {error}", body.display()))?;
    config.push_str(&format!("data-binary = \"@{}\"\n", text(&body.display().to_string())));
    let mut curl = Command::new("curl")
        .args([
            "--silent",
            "--show-error",
            "--http2",
            "--max-time",
            "30",
            "--write-out",
            "\n%{http_code}",
            "--config",
            "-",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|error| format!("could not run curl: {error}"))?;
    if let Some(mut input) = curl.stdin.take() {
        input.write_all(config.as_bytes()).map_err(|error| error.to_string())?;
    }
    let done = curl.wait_with_output();
    let _ = std::fs::remove_file(&body);
    let done = done.map_err(|error| error.to_string())?;
    let answer = String::from_utf8_lossy(&done.stdout).into_owned();
    let (answer, status) = answer.rsplit_once('\n').ok_or("curl gave no answer")?;
    match status.parse() {
        Ok(status) if status > 0 => Ok((status, answer.to_string())),
        _ => Err("the service cannot be reached".into()),
    }
}
