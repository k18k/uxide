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
///                     // Android has no scanner of its own: there the user types.
///                     if let Ok(Some(code)) = Scanner::scan("Point at the code").or(|| Ok(None)).await {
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
/// Among browsers, those based on Chromium can read codes on Android and on a Mac;
/// in others it fails with a reason. Android itself has no code for this, so the
/// compiler asks for a fallback there: see the
/// [guide](https://k18k.github.io/uxide/guide/media.html#scanning-codes).
#[native_module(ios = "UxideScanner", web = "UxideScanner")]
pub trait Scanner {
    /// `hint` stands below the picture. `None` if the user closed it.
    fn scan(hint: String) -> Result<Option<ScannedCode>, String>;
}
