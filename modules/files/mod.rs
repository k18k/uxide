//! Files that the user chooses, and forms that send them.

use std::hash::BuildHasher;

use uxide_macros::native_module;
use uxv::Json;

use crate::context::Context;
use crate::platform::{HttpDone, Request, guard, platform};

#[cfg(uxide_gtk)]
pub(crate) mod gtk;
#[cfg(uxide_windows)]
pub(crate) mod windows;

#[native_module(ios = "UxideFiles", android = "dev.uxide.Files", web = "UxideFiles", gtk = gtk, windows = windows, mac)]
trait Files {
    fn pick_file() -> Option<Json<'static>>;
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
    pub(crate) fn from_answer(answer: &Json<'_>) -> PickedFile {
        let text = |name: &str| answer[name].as_text().unwrap_or_default().to_string();
        PickedFile {
            url: text("url"),
            name: text("name"),
            mime: text("mime"),
            size: answer["size"].as_number::<f64>().unwrap_or_default() as u64,
        }
    }

    /// Reads the whole file; `done` runs on the main thread with its bytes.
    pub fn read(&self, done: impl FnOnce(Result<Vec<u8>, String>) + 'static) {
        #[cfg(target_arch = "wasm32")]
        platform().http(Request::get(&self.url), Box::new(move |answer| done(answer.map(|answer| answer.body))));
        #[cfg(not(target_arch = "wasm32"))]
        {
            done(std::fs::read(path_of(&self.url)).map_err(|error| format!("Could not read {}: {error}", self.name)));
        }
    }
}

/// The file at an address like `file:///home/ada/a%20b.png`, or like `file:///C:/a.png` and
/// `file://server/a.png` on Windows.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn path_of(url: &str) -> std::path::PathBuf {
    let path = crate::router::decode(url.trim_start_matches("file://"), false);
    if !cfg!(target_os = "windows") {
        return path.into();
    }
    match path.strip_prefix('/') {
        Some(path) => path.into(),
        // With a letter for the drive, but without the third stroke.
        None if path.as_bytes().get(1) == Some(&b':') => path.into(),
        None => format!("//{path}").into(),
    }
}

pub(crate) fn receive(done: impl FnOnce(PickedFile) + 'static) -> impl FnOnce(Option<Json<'static>>) {
    move |answer| {
        // No file is `null`, which is any JSON too.
        if let Some(answer) = answer.filter(|answer| !answer.is_null()) {
            done(PickedFile::from_answer(&answer));
        }
    }
}

/// Lets the user choose any file; `done` runs if they do.
pub fn pick_file(done: impl FnOnce(PickedFile) + 'static) {
    Files::pick_file().then(receive(done));
}

/// A name without folders in it.
pub(crate) fn file_name(name: &str) -> String {
    let name = name.replace(['/', '\\', '\0'], "-");
    if name.trim_matches('.').is_empty() { "file".to_string() } else { name }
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
///     let form = FormData::new().text("title", "Receipt").file("photo", photo);
///     Request::post("/receipts").send_form(form, move |answer| status.set(format!("{answer:?}")));
/// }
/// ```
#[derive(Default)]
pub struct FormData {
    fields: Vec<(String, Field)>,
}

impl FormData {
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
    pub fn send_form(self, form: FormData, done: impl FnOnce(Result<crate::Response, String>) + 'static) {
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
    use super::file_name;

    #[test]
    fn a_file_name_cannot_leave_its_folder() {
        assert_eq!(file_name("../a/b.csv"), "..-a-b.csv");
        assert_eq!(file_name(".."), "file");
    }
}
