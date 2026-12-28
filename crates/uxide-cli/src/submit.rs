//! `uxide submit`: uploads a release to a store.
//!
//! Talks to Google with `curl` and signs with `openssl`, which every Mac and
//! Linux computer has.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use crate::project::Project;
use crate::{android, ios};

const API: &str = "https://androidpublisher.googleapis.com";

pub fn run(platform: &str, track: Option<&str>) -> Result<(), String> {
    let project = Project::find()?;
    let app = &project.config.app;
    // Stores refuse a build number that they have seen, after the whole upload.
    let mark = project.generated("submitted").join(platform);
    if std::fs::read_to_string(&mark).is_ok_and(|last| last.trim() == app.build.to_string()) {
        return Err(format!(
            "build {} has been uploaded already: raise `build` in uxide.toml and build again",
            app.build
        ));
    }
    match platform {
        "ios" => ios::submit(&project)?,
        "mac" => crate::mac::submit()?,
        "android" => google(&project, track.unwrap_or("internal"))?,
        _ => return Err("this can be `uxide submit ios`, `mac` or `android`".to_string()),
    }
    crate::util::write_if_changed(&mark, app.build.to_string().as_bytes())
}

/// Uploads the bundle and puts it on a track.
fn google(project: &Project, track: &str) -> Result<(), String> {
    let bundle = android::bundle(project);
    if !bundle.is_file() {
        return Err("there is no bundle yet: run `uxide build android --bundle` first".to_string());
    }
    let built = std::fs::read_to_string(bundle.with_extension("build")).unwrap_or_default();
    if built != project.config.app.build.to_string() {
        return Err(format!(
            "the bundle is build {built}, but uxide.toml says {}: run `uxide build android --bundle` again",
            project.config.app.build
        ));
    }
    let account = std::env::var("UXIDE_GOOGLE_ACCOUNT")
        .map_err(|_| "set UXIDE_GOOGLE_ACCOUNT to the JSON file of a service account that may publish the app")?;
    let account = std::fs::read_to_string(&account).map_err(|error| format!("could not read {account}: {error}"))?;
    let account: Value =
        serde_json::from_str(&account).map_err(|error| format!("UXIDE_GOOGLE_ACCOUNT is not JSON: {error}"))?;
    let field =
        |name: &str| account[name].as_str().ok_or_else(|| format!("the file of the service account has no `{name}`"));
    let (address, key, tokens) = (field("client_email")?, field("private_key")?, field("token_uri")?);
    // For the tests of this command.
    let api = std::env::var("UXIDE_GOOGLE_API").unwrap_or_else(|_| API.to_string());

    println!("Uploading version {} ({}) to Google Play…", project.config.app.version, project.config.app.build);
    let assertion = token_request(address, key, tokens)?;
    let form = format!("grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Ajwt-bearer&assertion={assertion}");
    let answer = curl("POST", tokens, None, "application/x-www-form-urlencoded", Body::Text(&form))?;
    let token = answer["access_token"].as_str().ok_or("Google gave no access")?;

    let id = project.config.android_id();
    let edits = format!("{api}/androidpublisher/v3/applications/{id}/edits");
    let send = |method: &str, url: &str, body: Value| {
        curl(method, url, Some(token), "application/json", Body::Text(&body.to_string()))
    };
    let edit = send("POST", &edits, json!({}))?;
    let edit = edit["id"].as_str().ok_or("Google did not begin an edit")?;
    let upload = format!("{api}/upload/androidpublisher/v3/applications/{id}/edits/{edit}/bundles?uploadType=media");
    let uploaded = curl("POST", &upload, Some(token), "application/octet-stream", Body::File(&bundle))?;
    let build = uploaded["versionCode"].as_u64().ok_or("Google did not say which build it got")?;
    let release = |status: &str| json!({ "track": track, "releases": [{ "versionCodes": [build.to_string()], "status": status }] });
    let place = format!("{edits}/{edit}/tracks/{track}");
    let commit = format!("{edits}/{edit}:commit");
    let published = send("PUT", &place, release("completed")).and_then(|_| send("POST", &commit, json!({})));
    match published {
        Ok(_) => println!("Uploaded. Build {build} is on the track `{track}`."),
        // An app that was never published takes only drafts.
        Err(error) if error.contains("draft") => {
            send("PUT", &place, release("draft"))?;
            send("POST", &commit, json!({}))?;
            println!(
                "Uploaded build {build} as a draft on the track `{track}`: finish the release in the Play Console."
            );
        }
        Err(error) => return Err(error),
    }
    Ok(())
}

/// The signed text with which a service account asks for access.
fn token_request(address: &str, key: &str, tokens: &str) -> Result<String, String> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |now| now.as_secs());
    let claims = json!({
        "iss": address, "scope": "https://www.googleapis.com/auth/androidpublisher", "aud": tokens,
        "iat": now, "exp": now + 1800,
    });
    let header = json!({ "alg": "RS256", "typ": "JWT" });
    let text = format!("{}.{}", base64(header.to_string().as_bytes()), base64(claims.to_string().as_bytes()));
    let signature = sign(&text, key)?;
    Ok(format!("{text}.{}", base64(&signature)))
}

/// Signs a text. `openssl` wants the key as a file, so it is one for a moment,
/// which only this user can read.
pub fn sign(text: &str, key: &str) -> Result<Vec<u8>, String> {
    let file = std::env::temp_dir().join(format!("uxide-key-{}", std::process::id()));
    let failed = |error: std::io::Error| format!("could not sign with openssl: {error}");
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(&file).and_then(|mut file| file.write_all(key.as_bytes())).map_err(failed)?;
    let signed = Command::new("openssl")
        .args(["dgst", "-sha256", "-sign"])
        .arg(&file)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .and_then(|mut openssl| {
            if let Some(mut input) = openssl.stdin.take() {
                input.write_all(text.as_bytes())?;
            }
            openssl.wait_with_output()
        });
    let _ = std::fs::remove_file(&file);
    let signed = signed.map_err(failed)?;
    if signed.status.success() {
        Ok(signed.stdout)
    } else {
        Err(format!("openssl does not take the key: {}", String::from_utf8_lossy(&signed.stderr).trim()))
    }
}

enum Body<'a> {
    Text(&'a str),
    File(&'a Path),
}

/// Sends a request and reads the answer. What is secret goes to `curl` through
/// its input, because everybody can see the arguments of a program.
fn curl(method: &str, url: &str, token: Option<&str>, kind: &str, body: Body) -> Result<Value, String> {
    let quoted = |text: &str| text.replace('\\', "\\\\").replace('"', "\\\"");
    let mut settings =
        format!("url = \"{}\"\nrequest = \"{method}\"\nheader = \"Content-Type: {kind}\"\n", quoted(url));
    if let Some(token) = token {
        settings.push_str(&format!("header = \"Authorization: Bearer {}\"\n", quoted(token)));
    }
    match body {
        Body::Text(text) => settings.push_str(&format!("data-raw = \"{}\"\n", quoted(text))),
        Body::File(file) => settings.push_str(&format!("data-binary = \"@{}\"\n", quoted(&file.display().to_string()))),
    }
    let failed = |error: std::io::Error| format!("could not run curl: {error}");
    let mut curl = Command::new("curl")
        .args(["--silent", "--show-error", "--write-out", "\n%{http_code}", "--config", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(failed)?;
    if let Some(mut input) = curl.stdin.take() {
        input.write_all(settings.as_bytes()).map_err(failed)?;
    }
    let done = curl.wait_with_output().map_err(failed)?;
    if !done.status.success() {
        return Err(format!("could not reach Google: {}", String::from_utf8_lossy(&done.stderr).trim()));
    }
    let answer = String::from_utf8_lossy(&done.stdout);
    let (answer, status) = answer.rsplit_once('\n').unwrap_or((&answer, "0"));
    let answer: Value = serde_json::from_str(answer).unwrap_or_default();
    if status.starts_with('2') {
        return Ok(answer);
    }
    let reason = answer["error"]["message"].as_str().or(answer["error_description"].as_str());
    Err(format!("Google says no ({status}): {}", reason.unwrap_or("without a reason")))
}

/// Base64 for addresses, without the signs at the end.
pub fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut text = String::new();
    for three in bytes.chunks(3) {
        let number = three.iter().fold(0_u32, |number, byte| number << 8 | u32::from(*byte)) << (8 * (3 - three.len()));
        for position in 0..=three.len() {
            text.push(LETTERS[(number >> (18 - 6 * position) & 63) as usize] as char);
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::base64;

    #[test]
    fn base64_for_addresses_has_no_padding() {
        let all = ["", "a", "ab", "abc", "~~>?"].map(|text| base64(text.as_bytes()));
        assert_eq!(all, ["", "YQ", "YWI", "YWJj", "fn4-Pw"]);
    }
}
