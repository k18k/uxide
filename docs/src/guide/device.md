# Device and storage

This page lists the small things an app asks of the device, such as sharing a text or keeping the screen on, and shows how to store settings. These functions work the same on every platform. Call them from handlers and effects.

| | |
|---|---|
| `open_url("https://…")` | Opens the browser, or the app that handles the address |
| `share("text")` | Opens the system's share sheet; for files see [`share_file`](files.md#handing-out-files) |
| `copy_to_clipboard("text")` | Copies a text |
| `haptic()` | A short tap of the vibration motor, where there is one |
| `wide()`, `window_size()` | [How much room there is](wide.md) |
| `locale()` | The user's language and region, like `en-US` |
| `timestamp()` | This moment in milliseconds since 1970, for `Date::at` and to compare with a server. `now()` measures how long something takes. Since 0.1.2: `timestamp`. |
| `language()` | The language for the app's texts: the user's, if it is under `languages` in `uxide.toml`. Since 0.1.2. |
| `right_to_left()` | Whether that language is written from right to left. Since 0.1.2. |
| `set_words(…)` | Replaces "Back", "Cancel", "OK" and others that come from Uxide. It knows them in 27 languages. Since 0.1.2. |
| `app_active()` | [Whether the app is in front](files.md#in-front-or-in-the-background) |
| `keep_screen_on(true)` | Keeps the screen from switching off while the component that calls it is shown; also with a signal. A browser does it only on pages with HTTPS. Since 0.2. |
| `lock_orientation(Orientation::Landscape)` | Turns the app and keeps it so while the component that calls it is shown. On phones; a browser turns only a page that fills the screen, and tablets may ignore it. Since 0.2. |
| `ask_for_review()` | The system's window for rating the app, on iOS. The system decides whether it appears, at most three times a year, so call it after something went well and not from a button. Returns `false` elsewhere, since the window of Android needs a library of Google: offer a button with [`open_store`](after-release.md) there. Since 0.2. |
| `after(500, \|\| …)` | Runs once, after so many milliseconds |
| `every(1_000, \|\| …)` | Runs repeatedly while the screen that started it is shown |

## Storage

`storage` keeps small values between starts of the app:

```rust
use serde::{Deserialize, Serialize};
use uxide::prelude::*;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Settings {
    units: String,
}

#[component]
fn Units() -> impl IntoView {
    let saved = storage::get_json::<Settings>("settings");
    let units = signal(saved.map_or("metric".to_string(), |settings| settings.units));
    effect(move || storage::set_json("settings", &Settings { units: units.get() }));

    ux! {
        Button { on_click: move || units.set("imperial".to_string()), "Use miles" }
    }
}

let app = uxide::headless::Headless::mount(Units);
app.click("Use miles");
assert_eq!(app.stored("settings").as_deref(), Some(r#"{"units":"imperial"}"#));
```

`get_json` returns `None` when nothing is saved, and also when what is saved no longer fits the type.

> `storage` is not encrypted. Keep passwords and tokens in [`Secrets`](files.md#secrets), and records you search through in a [database](database.md).

## What to avoid

`std::thread`, `std::fs` and `std::time::Instant` do not work in a browser. For timing use `after`, `every` and `uxide::now()`.

For the camera, photos, files, secrets and notifications see [Photos, files, secrets, notifications](files.md). The location, contacts and calls have [a page](location.md) too.

## What is missing

Uxide has nothing for purchases in the app, maps, ads, Bluetooth, and work in the background. You can reach them from [your own native code](modules.md).
