# Uxide

Uxide is a Rust framework for iOS, Android, web, [macOS](guide/mac.md), [Linux](guide/gtk.md) and [Windows](guide/windows.md) apps: you write an app once and run it with each platform's own views. Those are UIKit on iOS, Android views on Android, the DOM in the browser, the controls of the Mac on macOS, and GTK 4 on Linux.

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

#[uxide::main(ios, android, web)]
fn main() {
    uxide::launch(App);
}
```

[Try it in the playground](https://playground.uxide.dev/): change this example and see it run, without installing anything.

## How it works

A component is a function that runs **once**. `ux!` describes what the user will see and use, as a tree of elements, and Uxide creates one native view for each.

State lives in signals. `"Count: {count}"` is tied to that one label: when `count` changes, the label's text is set and nothing else happens. There is no virtual DOM, no re-rendering and no diffing.

## PDF documents too

[uxpdf](https://docs.uxide.dev/uxpdf/) is the same idea for paper: invoices, reports and tickets from components. It works [inside an app](guide/pdf.md), on a server, as a command and in the browser, where you can [try it now](https://docs.uxide.dev/uxpdf/playground/).

[![An invoice, a report with a chart and a résumé, made with uxpdf](images/uxpdf-templates.jpg)](https://docs.uxide.dev/uxpdf/templates.html)

## Is it ready?

Uxide is at version 0.11. It covers a typical app with lists, forms, tabs and a server behind it, and apps built with it have run on a real iPhone and a real Android phone, in simulators, emulators and browsers. Not every feature has been tried on a phone yet ([#156](https://github.com/k18k/uxide/issues/156)). [What works where](reference/support.md) says for every element and module on which platforms it is there, how it was tried, and which gaps will stay. The [roadmap](https://github.com/k18k/uxide/blob/main/ROADMAP.md) lists what comes.

It is for apps that people use after they sign in. For a marketing site or a blog use a tool made for websites: Uxide does not render pages on a server and has nothing for search engines, and neither is planned.

## Which version these pages are about

They describe the code in the repository, which can be ahead of the version on [crates.io](https://crates.io/crates/uxide). "Since 0.2" names the version that brought something. What has no such note has been there since 0.1.0, and "since the next version" stands beside what is not on crates.io yet.

Next: [get started](start.md).
