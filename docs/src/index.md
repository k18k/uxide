# Uxide

Write an app once, in Rust, and run it with each platform's own views: UIKit on iOS, Android views on Android, the DOM in the browser.

<div class="screens">
<figure><img src="images/gallery-ios.jpg" alt="The gallery example on iOS"><figcaption>iOS</figcaption></figure>
<figure><img src="images/gallery-android.jpg" alt="The gallery example on Android"><figcaption>Android</figcaption></figure>
<figure><img src="images/gallery-web.jpg" alt="The gallery example in a browser"><figcaption>Web</figcaption></figure>
</div>

All three come from [one source file](https://github.com/k18k/uxide/tree/main/examples/gallery).

```rust
use uxide::prelude::*;

#[component]
fn App() -> impl IntoView {
    let count = signal(0);

    ux! {
        Stack {
            title: "Counter",
            View {
                padding: 24,
                gap: 16,
                Text { font_size: 28, bold: true, "Count: {count}" }
                Button { on_click: move || count.update(|n| *n += 1), "Add one" }
            }
        }
    }
}

#[uxide::main]
fn main() {
    uxide::launch(App);
}
```

## How it works

A component is a function that runs **once**. `ux!` describes what the user will see and use, as a tree of elements, and Uxide creates one native view for each.

State lives in signals. `"Count: {count}"` is tied to that one label: when `count` changes, the label's text is set and nothing else happens. There is no virtual DOM, no re-rendering and no diffing.

## Is it ready?

Uxide is at version 0.1. It covers a typical app with lists, forms, tabs and a server behind it, and it has run in simulators, emulators and browsers, not yet on physical phones. The [roadmap](https://github.com/k18k/uxide/blob/main/ROADMAP.md) lists what exists and what is missing.

Next: [get started](start.md).
