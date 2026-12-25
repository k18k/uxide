//! Files that ship inside the app.

use crate::context::Context;
use crate::platform::{Request, platform};

/// The address of a file from the folder that `assets` names in `uxide.toml`:
/// for the `source` of an `Image`, a `WebView` or native code.
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn Empty() -> impl IntoView {
///     ux! { Image { source: asset("images/empty.png"), width: 120, height: 120 } }
/// }
/// # let app = uxide::headless::Headless::mount(Empty);
/// # assert_eq!(app.images(), ["asset:images/empty.png"]);
/// ```
pub fn asset(path: &str) -> String {
    platform().asset(&encoded(path.trim_start_matches('/')))
}

/// Reads a file from the folder that `assets` names in `uxide.toml`. In a test
/// it is the file itself.
///
/// ```no_run
/// use uxide::prelude::*;
///
/// # let shown = signal(String::new());
/// read_asset("defaults.json", move |file| match file {
///     Ok(bytes) => shown.set(String::from_utf8_lossy(&bytes).into_owned()),
///     Err(error) => alert("Not found", &error),
/// });
/// ```
///
/// For a small text that is always needed, Rust's own `include_str!` is simpler.
pub fn read_asset(path: &str, done: impl FnOnce(Result<Vec<u8>, String>) + 'static) {
    let name = path.to_string();
    let request = Request::get(asset(path));
    // Without the base address and the headers for the app's server.
    let answered = move |answer: Result<crate::Response, String>| {
        done(match answer {
            Ok(answer) if (200..300).contains(&answer.status) => Ok(answer.body),
            Ok(answer) => Err(format!("{name}: status {}", answer.status)),
            Err(error) => Err(format!("{name}: {error}")),
        });
    };
    let context = Context::current();
    platform().http(request, Box::new(move |answer| context.run(|| answered(answer))));
}

/// Writes what an address may not contain, such as a space, as `%20`.
fn encoded(path: &str) -> String {
    let plain = |byte: u8| byte.is_ascii_alphanumeric() || b"/-_.~".contains(&byte);
    path.bytes().map(|byte| if plain(byte) { char::from(byte).to_string() } else { format!("%{byte:02X}") }).collect()
}

/// The file behind an address from [`asset`], for tests.
pub(crate) fn read_for_test(address: &str) -> Option<Result<Vec<u8>, String>> {
    let path = decoded(address.strip_prefix("asset:")?);
    let settings = std::fs::read_to_string("uxide.toml").unwrap_or_default();
    let folder = settings.lines().find_map(|line| line.trim().strip_prefix("assets")?.trim().strip_prefix('='));
    let folder = folder.and_then(|value| value.split('"').nth(1)).unwrap_or("assets").to_string();
    Some(std::fs::read(std::path::Path::new(&folder).join(path)).map_err(|error| error.to_string()))
}

fn decoded(path: &str) -> String {
    let mut bytes = Vec::new();
    let mut rest = path.bytes();
    while let Some(byte) = rest.next() {
        let digits = (byte == b'%').then(|| [rest.next(), rest.next()]);
        let code = digits.and_then(|digits| {
            let text: String = digits.into_iter().flatten().map(char::from).collect();
            u8::from_str_radix(&text, 16).ok()
        });
        bytes.push(code.unwrap_or(byte));
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

#[cfg(test)]
mod tests {
    use super::{decoded, encoded};

    #[test]
    fn a_name_with_spaces_and_accents_survives_an_address() {
        assert_eq!(encoded("zdjęcia/a b.png"), "zdj%C4%99cia/a%20b.png");
        assert_eq!(decoded(&encoded("zdjęcia/a b.png")), "zdjęcia/a b.png");
    }
}
