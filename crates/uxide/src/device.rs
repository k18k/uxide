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
/// In a browser they are encrypted with a key that cannot be read out. Files
/// taken from the computer are useless then, but a foreign script in the page
/// could still ask for them. A cookie the page cannot read (`HttpOnly`) is
/// safer, if you have a server of your own.
///
/// ```
/// use uxide::prelude::*;
///
/// fn sign_in_again(token: Signal<Option<String>>) {
///     Secrets::get("token").then(move |saved| token.set(saved));
/// }
/// ```
#[native_module(ios = "UxideSecrets", android = "dev.uxide.Secrets", web = "UxideSecrets")]
pub trait Secrets {
    fn get(key: String) -> Option<String>;
    fn set(key: String, value: String);
    fn remove(key: String);
}

/// Face ID, Touch ID or a fingerprint.
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn Lock(open: Signal<bool>) -> impl IntoView {
///     let unlock = move || {
///         // The second text is the button for another way in, such as a PIN.
///         Biometrics::unlock("Unlock your notes", "Use the PIN").then(move |ok| open.set(ok));
///     };
///     ux! { Button { on_click: unlock, "Unlock" } }
/// }
/// # let open = signal(false);
/// # let app = uxide::headless::Headless::mount(move || ux! { Lock { open: open } });
/// # app.click("Unlock");
/// # app.reply_native("Biometrics.unlock", true);
/// # assert!(open.get());
/// ```
///
/// iOS wants `NSFaceIDUsageDescription` under `[ios.info]` in `uxide.toml`. In
/// browsers nothing is available, and `unlock` answers `false`.
///
/// The answer only tells your code what to show. A value that must stay closed
/// without the user belongs into [`GuardedSecrets`].
#[native_module(ios = "UxideBiometrics", android = "dev.uxide.Biometrics", web = "UxideBiometrics")]
pub trait Biometrics {
    /// Whether the device has a sensor and the user has set it up.
    fn available() -> bool;
    /// Asks the user, with the reason. Answers whether they were recognized.
    fn unlock(reason: String, other_way: String) -> bool;
}

/// Secrets that the system gives out only after it has recognized the user by
/// face or fingerprint, unlike [`Secrets`], which the app can read at any time.
///
/// ```
/// use uxide::prelude::*;
///
/// fn open_notes(key: Signal<Option<String>>) {
///     GuardedSecrets::get("notes", "Unlock your notes", "Cancel").then(move |found| key.set(found));
/// }
/// # let app = uxide::headless::Headless::mount(|| { open_notes(signal(None)); "" });
/// # assert_eq!(app.native_calls().len(), 1);
/// ```
///
/// The values are gone when the user adds or removes a face or a finger, and
/// when they turn the lock of the phone off. So keep another way to the data,
/// such as signing in again. Browsers cannot do this, so an app for the web too
/// adds `.or(…)`.
#[native_module(ios = "UxideGuardedSecrets", android = "dev.uxide.GuardedSecrets")]
pub trait GuardedSecrets {
    /// Whether there is a value, without asking the user.
    fn has(key: String) -> bool;
    /// Asks the user, then answers with the value; `None` if they were not
    /// recognized, gave up, or there is none.
    fn get(key: String, reason: String, cancel: String) -> Option<String>;
    /// Stores a value, without asking. Fails without a sensor that is set up.
    fn set(key: String, value: String) -> Result<(), String>;
    fn remove(key: String);
}

/// Notifications the app shows by itself, now or later, also when it is closed.
/// (Messages that a server sends are not supported yet.)
///
/// The permission Android needs for it is added by itself.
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

/// The camera and the photos are modules of their own, so that an app without
/// them does not contain their code. Tests know all three as `Files`.
mod photos {
    use super::*;

    #[native_module(ios = "UxidePhotos", android = "dev.uxide.Photos", web = "UxidePhotos")]
    pub trait Files {
        fn pick_photo() -> Option<Value>;
    }
}

mod camera {
    use super::*;

    #[native_module(ios = "UxideCamera", android = "dev.uxide.Camera", web = "UxideCamera")]
    pub trait Files {
        fn take_photo() -> Option<Value>;
    }
}

#[native_module(ios = "UxideFiles", android = "dev.uxide.Files", web = "UxideFiles")]
trait Files {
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
    pub(crate) fn from_answer(answer: &Value) -> PickedFile {
        let text = |name: &str| answer[name].as_str().unwrap_or_default().to_string();
        PickedFile {
            url: text("url"),
            name: text("name"),
            mime: text("mime"),
            size: answer["size"].as_f64().unwrap_or_default() as u64,
        }
    }

    /// Opens the system's share dialog with this file.
    pub fn share(&self) {
        let name = self.name.clone();
        Exports::share_file(self.url.clone(), file_name(&self.name), self.mime.clone()).then(move |answer| {
            if let Err(error) = answer {
                platform().show_error(&format!("{name} could not be shared: {error}"));
            }
        });
    }

    /// Lets the user choose where to keep a copy; `done` gets `false` if
    /// they do not.
    pub fn save(&self, done: impl FnOnce(Result<bool, String>) + 'static) {
        Exports::save_file(self.url.clone(), file_name(&self.name), self.mime.clone()).then(done);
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
    photos::Files::pick_photo().then(receive(done));
}

/// Lets the user take a photo with the camera; `done` runs if they do. iOS
/// needs `NSCameraUsageDescription` in `uxide.toml`. Without a camera, the
/// user chooses a photo instead.
pub fn take_photo(done: impl FnOnce(PickedFile) + 'static) {
    camera::Files::take_photo().then(receive(done));
}

/// Lets the user choose any file; `done` runs if they do.
pub fn pick_file(done: impl FnOnce(PickedFile) + 'static) {
    Files::pick_file().then(receive(done));
}

#[native_module(ios = "UxideExports", android = "dev.uxide.Exports", web = "UxideExports")]
trait Exports {
    fn share(name: String, mime: String, data: String) -> Result<(), String>;
    fn save(name: String, mime: String, data: String) -> Result<bool, String>;
    fn share_file(url: String, name: String, mime: String) -> Result<(), String>;
    fn save_file(url: String, name: String, mime: String) -> Result<bool, String>;
}

/// Bytes as text, for the way to the native side.
fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for three in bytes.chunks(3) {
        let byte = |index: usize| u32::from(three.get(index).copied().unwrap_or(0));
        let bits = byte(0) << 16 | byte(1) << 8 | byte(2);
        for position in 0..4 {
            let letter = LETTERS[(bits >> (18 - 6 * position) & 63) as usize];
            text.push(if position <= three.len() { letter as char } else { '=' });
        }
    }
    text
}

/// A name without folders in it.
pub(crate) fn file_name(name: &str) -> String {
    let name = name.replace(['/', '\\', '\0'], "-");
    if name.trim_matches('.').is_empty() { "file".to_string() } else { name }
}

/// Opens the system's share dialog with a file, such as an export.
///
/// ```
/// use uxide::prelude::*;
///
/// fn export(rows: &[(String, f64)]) {
///     let lines: String = rows.iter().map(|(name, sum)| format!("{name},{sum}\n")).collect();
///     share_file("report.csv", "text/csv", lines);
/// }
/// ```
///
/// The file goes through memory, so this is for documents, not for films. A
/// browser that cannot share files downloads it.
pub fn share_file(name: &str, mime: &str, contents: impl Into<Vec<u8>>) {
    Exports::share(file_name(name), mime, base64(&contents.into())).then(|answer| {
        if let Err(error) = answer {
            platform().show_error(&error);
        }
    });
}

/// Lets the user choose where to save a file. `done` gets `Ok(false)` when
/// they cancel. A browser downloads it without asking.
pub fn save_file(
    name: &str,
    mime: &str,
    contents: impl Into<Vec<u8>>,
    done: impl FnOnce(Result<bool, String>) + 'static,
) {
    Exports::save(file_name(name), mime, base64(&contents.into())).then(done);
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

#[cfg(test)]
mod tests {
    use super::{base64, file_name};

    #[test]
    fn bytes_become_base64() {
        for (bytes, text) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foobar", "Zm9vYmFy")] {
            assert_eq!(base64(bytes.as_bytes()), text);
        }
        assert_eq!(base64(&[0xFB, 0xFF, 0xFE]), "+//+");
    }

    #[test]
    fn a_file_name_cannot_leave_its_folder() {
        assert_eq!(file_name("../a/b.csv"), "..-a-b.csv");
        assert_eq!(file_name(".."), "file");
    }
}
