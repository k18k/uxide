//! Reading QR codes and barcodes with the camera.

use serde::{Deserialize, Deserializer};
use serde_json::Value;
use uxide_macros::native_module;

/// What a code says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScannedCode {
    pub text: String,
    /// `qr`, `ean13`, `ean8`, `code128`, `code39`, `code93`, `itf`, `upce`, `codabar`,
    /// `datamatrix`, `pdf417` or `aztec`. The twelve digits of a UPC-A come as an
    /// `ean13` with a 0 before them.
    pub kind: String,
}

impl<'de> Deserialize<'de> for ScannedCode {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        let text = |name: &str| value[name].as_str().unwrap_or_default().to_string();
        Ok(ScannedCode { text: text("text"), kind: text("kind") })
    }
}

#[cfg(uxide_gtk)]
mod gtk;
#[cfg(uxide_windows)]
mod windows;

/// Reads one code with the camera.
///
/// ```
/// use uxide::prelude::*;
/// use uxide::scanning::Scanner;
///
/// #[component]
/// fn Ticket() -> impl IntoView {
///     let number = signal(String::new());
///     ux! {
///         View {
///             TextInput { value: number, placeholder: "Number of the ticket" }
///             Button {
///                 on_click: async move || {
///                     if let Ok(Some(code)) = Scanner::scan("Point at the code").await {
///                         number.set(code.text);
///                     }
///                 },
///                 "Scan"
///             }
///         }
///     }
/// }
/// # let app = uxide::headless::Headless::mount(Ticket);
/// # app.click("Scan");
/// # app.reply_native("Scanner.scan", serde_json::json!({ "text": "A-17", "kind": "qr" }));
/// ```
///
/// The camera fills the screen, with a button to close it, and closes with the first
/// code. iOS wants `NSCameraUsageDescription` under `[ios.info]` in `uxide.toml`.
/// On Android it brings along the library ZXing, whose license an app has to
/// mention: see the [guide](https://k18k.github.io/uxide/guide/media.html#scanning-codes).
/// Among browsers, those based on Chromium can read codes on Android and on a Mac;
/// in others it fails with a reason.
#[native_module(ios = "UxideScanner", android = "dev.uxide.Scanner", web = "UxideScanner", gtk = gtk, windows = windows, mac)]
pub trait Scanner {
    /// `hint` stands below the picture. `None` if the user closed it.
    fn scan(hint: String) -> Result<Option<ScannedCode>, String>;
    /// Passes over every other kind: `&["ean13", "ean8"]` for goods, so that the QR
    /// code beside the price is not in the way. The names are those of
    /// [`ScannedCode::kind`].
    fn scan_only(hint: String, kinds: &'static [&'static str]) -> Result<Option<ScannedCode>, String>;
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::headless::Headless;
    use crate::prelude::*;

    #[test]
    fn a_scanner_can_look_for_some_kinds_only_and_says_why_it_failed() {
        let app = Headless::mount(|| {
            let seen = signal(String::new());
            let scan = move || {
                Scanner::scan_only("The back of the book", &["ean13"]).then(move |code| seen.set(format!("{code:?}")));
            };
            ux! { View { Button { on_click: scan, "Scan" } Text { text: seen } } }
        });
        app.click("Scan");
        assert_eq!(app.native_calls(), [r#"Scanner.scanOnly({"hint":"The back of the book","kinds":["ean13"]})"#]);
        app.reply_native("Scanner.scanOnly", json!({ "text": "9783161484100", "kind": "ean13" }));
        assert_eq!(app.texts(), [r#"Ok(Some(ScannedCode { text: "9783161484100", kind: "ean13" }))"#]);
        app.click("Scan");
        app.reply_native("Scanner.scanOnly", json!(null));
        assert_eq!(app.texts(), ["Ok(None)"]);
        app.click("Scan");
        app.fail_native("Scanner.scanOnly", "The app may not use the camera");
        assert_eq!(app.texts(), [r#"Err("The app may not use the camera")"#]);
    }
}
