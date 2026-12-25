//! What nearly every app needs from the device: photos and files, a safe place
//! for secrets, notifications. Written with `#[native_module]`, like the
//! modules of an app.

use std::hash::BuildHasher;

use serde_json::Value;
use uxide_macros::native_module;

use crate::context::Context;
use crate::platform::{HttpDone, Request, guard, platform};

/// A small safe for secrets, such as the key a server gave the user: the
/// Keychain on iOS, an encrypted file with its key in the Keystore on Android.
///
/// A browser has nothing like it, so an app that is also for the web says
/// what to do there. Best is a cookie the page cannot read (`HttpOnly`).
///
/// ```
/// use uxide::prelude::*;
///
/// fn sign_in_again(token: Signal<Option<String>>) {
///     Secrets::get("token").or(|| storage::get("token")).then(move |saved| token.set(saved));
/// }
/// ```
#[native_module(ios = "UxideSecrets", android = "dev.uxide.Secrets")]
pub trait Secrets {
    fn get(key: String) -> Option<String>;
    fn set(key: String, value: String);
    fn remove(key: String);
}

/// Notifications the app shows by itself, now or later, also when it is closed.
/// (Messages that a server sends are not supported yet.)
///
/// Android needs `android.permission.POST_NOTIFICATIONS` in `uxide.toml`.
#[native_module(ios = "UxideNotifications", android = "dev.uxide.Notifications")]
pub trait Notifications {
    /// Asks the user, unless they have answered before. Returns whether the
    /// app may show notifications.
    fn ask() -> bool;
    /// Shows a notification in `seconds`, or at once for 0. One with the same
    /// `id` is replaced. A tap opens the app at `link`, an address like
    /// `/orders/7` (see [`crate::routes`]).
    fn show(id: String, title: String, text: String, seconds: u32, link: Option<String>);
    /// Removes a notification that is shown or still to come.
    fn cancel(id: String);
}

#[native_module(ios = "UxideFiles", android = "dev.uxide.Files", web = "UxideFiles")]
trait Files {
    fn pick_photo() -> Option<Value>;
    fn take_photo() -> Option<Value>;
    fn pick_file() -> Option<Value>;
}

/// A photo or a file the user chose. It is a copy that lives as long as the
/// app runs: upload it, or read and store it.
#[derive(Debug, Clone, PartialEq)]
pub struct PickedFile {
    /// Where the copy is. Give it to an `Image` as its `source` to show it.
    pub url: String,
    pub name: String,
    /// The kind of the file, like `image/jpeg`.
    pub mime: String,
    /// The size in bytes.
    pub size: u64,
}

impl PickedFile {
    fn from_answer(answer: &Value) -> PickedFile {
        let text = |name: &str| answer[name].as_str().unwrap_or_default().to_string();
        PickedFile {
            url: text("url"),
            name: text("name"),
            mime: text("mime"),
            size: answer["size"].as_f64().unwrap_or_default() as u64,
        }
    }

    /// Reads the whole file; `done` runs on the main thread with its bytes.
    pub fn read(&self, done: impl FnOnce(Result<Vec<u8>, String>) + 'static) {
        #[cfg(target_arch = "wasm32")]
        platform().http(Request::get(&self.url), Box::new(move |answer| done(answer.map(|answer| answer.body))));
        #[cfg(not(target_arch = "wasm32"))]
        {
            let path = crate::router::decode(self.url.trim_start_matches("file://"), false);
            done(std::fs::read(path).map_err(|error| format!("Could not read {}: {error}", self.name)));
        }
    }
}

fn receive(done: impl FnOnce(PickedFile) + 'static) -> impl FnOnce(Option<Value>) {
    move |answer| {
        if let Some(answer) = answer {
            done(PickedFile::from_answer(&answer));
        }
    }
}

/// Lets the user choose a photo; `done` runs if they do. No permission is
/// needed. On phones the photo arrives as an upright JPEG, at most 2560
/// pixels long and without the place where it was taken.
pub fn pick_photo(done: impl FnOnce(PickedFile) + 'static) {
    Files::pick_photo().then(receive(done));
}

/// Lets the user take a photo with the camera; `done` runs if they do. iOS
/// needs `NSCameraUsageDescription` in `uxide.toml`. Without a camera, the
/// user chooses a photo instead.
pub fn take_photo(done: impl FnOnce(PickedFile) + 'static) {
    Files::take_photo().then(receive(done));
}

/// Lets the user choose any file; `done` runs if they do.
pub fn pick_file(done: impl FnOnce(PickedFile) + 'static) {
    Files::pick_file().then(receive(done));
}

enum Field {
    Text(String),
    File(PickedFile),
}

/// Fields and files for a server, as a web form sends them.
///
/// ```
/// use uxide::prelude::*;
///
/// fn upload(photo: PickedFile, status: Signal<String>) {
///     let form = Form::new().text("title", "Receipt").file("photo", photo);
///     Request::post("/receipts").send_form(form, move |answer| status.set(format!("{answer:?}")));
/// }
/// ```
#[derive(Default)]
pub struct Form {
    fields: Vec<(String, Field)>,
}

impl Form {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn text(mut self, name: &str, value: impl Into<String>) -> Self {
        self.fields.push((name.to_string(), Field::Text(value.into())));
        self
    }

    pub fn file(mut self, name: &str, file: PickedFile) -> Self {
        self.fields.push((name.to_string(), Field::File(file)));
        self
    }
}

/// A text between quotes in the header of a field.
fn quoted(text: &str) -> String {
    text.replace('"', "%22").replace('\r', "%0D").replace('\n', "%0A")
}

impl Request {
    /// Sends `form` as the body (`multipart/form-data`). The files are read
    /// into memory first, so this is for photos and documents, not for films.
    pub fn send_form(self, form: Form, done: impl FnOnce(Result<crate::Response, String>) + 'static) {
        let context = Context::current();
        let done: HttpDone = Box::new(move |answer| context.run(|| done(answer)));
        // Unlike anything in the files.
        let random = std::hash::RandomState::new().hash_one(platform().now().to_bits());
        let boundary = format!("uxide-{random:016x}");
        add_fields(self, form.fields.into_iter(), boundary, Vec::new(), done);
    }
}

/// Adds the fields to `body` one after another, since reading a file takes a
/// while on some platforms, and then sends it.
fn add_fields(
    mut request: Request,
    mut fields: std::vec::IntoIter<(String, Field)>,
    boundary: String,
    mut body: Vec<u8>,
    done: HttpDone,
) {
    match fields.next() {
        Some((name, Field::Text(value))) => {
            let head = format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{}\"\r\n\r\n", quoted(&name));
            body.extend_from_slice(format!("{head}{value}\r\n").as_bytes());
            add_fields(request, fields, boundary, body, done);
        }
        Some((name, Field::File(file))) => {
            let head = format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{}\"; filename=\"{}\"\r\nContent-Type: {}\r\n\r\n",
                quoted(&name),
                quoted(&file.name),
                if file.mime.is_empty() { "application/octet-stream" } else { &file.mime },
            );
            file.read(move |contents| match contents {
                Ok(contents) => {
                    body.extend_from_slice(head.as_bytes());
                    body.extend_from_slice(&contents);
                    body.extend_from_slice(b"\r\n");
                    add_fields(request, fields, boundary, body, done);
                }
                Err(error) => guard(|| done(Err(error))),
            });
        }
        None => {
            body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
            request = request.header("Content-Type", &format!("multipart/form-data; boundary={boundary}"));
            request.body = Some(body);
            request.send(done);
        }
    }
}
