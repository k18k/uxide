# Your own native elements

This page shows how to write an element of your own when the built-in ones are not enough: once for each platform, in its own language or in Rust. You use it like any other. To call native code that shows nothing, such as a payment library, see [your own native code](modules.md).

## In Swift, Kotlin and JavaScript

```rust
use uxide::prelude::*;

#[component]
fn Rating(stars: Signal<f64>) -> impl IntoView {
    Native::new("Rating")
        .swift("Rating")
        .kotlin("com.example.myapp.Rating")
        .js("app-rating")
        .value(stars)
}

let app = uxide::headless::Headless::mount(|| ux! { Rating { stars: signal(3.0) } });
assert_eq!(app.natives(), ["Rating"]);
```

The files go next to `src/` in your app, and Uxide copies them into the generated projects:

| Platform | File | What it holds |
|---|---|---|
| iOS | `ios/Rating.swift` | A `UIView` subclass marked `@objc(Rating)` |
| Android | `android/com/example/myapp/Rating.kt` | A `View` subclass with a `(Context)` constructor |
| Web | `web/rating.js` | A custom element registered as `app-rating` |

`value` ties a number to the element in both directions. For that, each side offers:

| Platform | To receive the number | To report a change |
|---|---|---|
| iOS | `@objc var value: Double` | call `@objc var onValue: ((Double) -> Void)?` |
| Android | `fun setValue(value: Double)` | `Bridge.emit(this, value)` |
| Web | a `value` property | dispatch an `input` event |

### When a number is not enough

`data` sends anything serde can write, such as the points of a chart. In `ux!` and with `data_with`, a closure sends it again when a signal changes. Since 0.1.1.

```rust
use uxide::prelude::*;

#[component]
fn Chart(points: Signal<Vec<f64>>) -> impl IntoView {
    Native::new("Chart").swift("Chart").kotlin("com.example.myapp.Chart").js("app-chart").data_with(move || points.get())
}
# let app = uxide::headless::Headless::mount(|| ux! { Chart { points: signal(vec![1.0]) } });
# assert_eq!(app.native_data("Chart").unwrap().to_string(), "[1.0]");
```

| Platform | To receive it |
|---|---|
| iOS | `@objc var data: String`, as JSON |
| Android | `fun setData(json: String)` |
| Web | a `data` property, which gets the value itself |

### Reports from the element

`on_event` runs with anything the element reports, as a type that serde reads. Since 0.1.2.

```rust
use serde::{Deserialize, Serialize};
use uxide::prelude::*;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Event {
    Connected,
    Failed(String),
}

#[component]
fn Call(status: Signal<String>) -> impl IntoView {
    Native::new("CallView").swift("CallView").kotlin("com.example.myapp.CallView").js("app-call").on_event(move |event| {
        status.set(match event {
            Event::Connected => "Connected".into(),
            Event::Failed(reason) => reason,
        })
    })
}

let status = signal(String::new());
let app = uxide::headless::Headless::mount(move || ux! { Call { status: status } });
app.native_event("CallView", Event::Failed("Busy".into()));
assert_eq!(status.get(), "Busy");
```

| Platform | To report something |
|---|---|
| iOS | call `@objc var onEvent: ((String) -> Void)?` with JSON |
| Android | `Bridge.emit(this, json)` |
| Web | `this.dispatchEvent(new CustomEvent("uxide", { detail: value }))` |

To call a function on one element, give it an `element_ref` and pass that to a [native module](modules.md).

`Rating` in [examples/gallery](https://github.com/k18k/uxide/tree/main/examples/gallery) has all three files.

## From Rust

For full control, build the platform's view in Rust:

```rust
use uxide::prelude::*;

let native = Native::new("Dial");

#[cfg(target_os = "ios")]
let native = native.ios(move |mtm| { /* create and return a UIView */ });

#[cfg(target_os = "android")]
let native = native.android("com.example.myapp.Dial", move |view| { /* connect it to signals */ });

#[cfg(all(target_arch = "wasm32", not(target_os = "wasi")))]
let native = native.web(move |document| { /* create and return an Element */ });
# let app = uxide::headless::Headless::mount(move || native);
# assert_eq!(app.natives(), ["Dial"]);
```

`StepSlider` in [examples/tour](https://github.com/k18k/uxide/blob/main/examples/tour/src/lib.rs) is written this way: a `UISlider`, a `SeekBar` and a range input, tied to one signal.

## Platform settings

A native element often needs a permission or a library. Add them in [`uxide.toml`](../reference/config.md): `[ios.info]`, `[[ios.package]]` and `frameworks` under `[ios]`, and `permissions`, `dependencies` and `manifest` under `[android]`.
