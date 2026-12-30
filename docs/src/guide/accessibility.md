# Screen readers

This page shows what to add so that people with a screen reader or large text can use your app. VoiceOver, TalkBack and the readers of browsers say what the elements hold. The native elements bring most of it; a few things only you can know:

```rust
use uxide::prelude::*;

#[derive(Clone, Copy, PartialEq)]
enum Filter { All, Open }

#[component]
fn Entry() -> impl IntoView {
    let amount = signal(String::new());
    let filter = signal(Filter::All);
    ux! {
        View {
            // A button that is only an icon has nothing to say.
            Row { on_click: || pop(), label: "Delete the entry", Icon { path: icons::TRASH } }

            // The name stays when the placeholder is gone.
            TextInput { value: amount, placeholder: "0.00", label: "Amount" }

            // Which one is chosen is only a color otherwise.
            Row {
                gap: 8,
                View { on_click: move || filter.set(Filter::All), selected: move || filter.get() == Filter::All, Text { "All" } }
                View { on_click: move || filter.set(Filter::Open), selected: move || filter.get() == Filter::Open, Text { "Open" } }
            }
        }
    }
}

let app = uxide::headless::Headless::mount(Entry);
assert_eq!(app.labels(), ["Delete the entry", "Amount"]);
assert_eq!(app.is_selected("Open"), Some(false));
```

- `label` is what is said for an element. All visible elements take it. Give one to buttons that are only an icon, to text fields and to switches. Since 0.1.1.
- A `label` on a `View` or a `ScrollView` without `on_click` names the group, and what is in it is read by itself. On iOS nobody has listened to that with VoiceOver on a phone yet, and one tool did not see the texts inside ([#156](https://github.com/k18k/uxide/issues/156)). Leave the `label` out there if you need no name.
- A container with `on_click` is one button that says the texts in it, unless it has a `label` or other controls inside.
- `selected` tells that this is the chosen one of several. It does not change how the element looks. Since 0.1.1.
- An `Image` has [`alt`](../reference/elements.md#image). An `Icon` without a `label` is not read.
- In tests, `tap`, `type_text` and `submit` find elements by their `label` too, which shows whether it is there.

In a browser, a container with `on_click` can also be reached with the Tab key and pressed with Enter or Space.

## Without a name

The compiler warns about a tappable container that holds only an icon or a picture and has no `label`, and about a `TextInput` with neither a `label` nor a `placeholder`. Since 0.1.2.

```text
warning: use of deprecated function `…::button_without_a_name`: this button has no name
         for people who use a screen reader: add `label: "…"`
```

It cannot look into components. A test can. Since 0.1.2.

```rust
use uxide::prelude::*;

#[component]
fn Remove() -> impl IntoView {
    ux! { View { on_click: || {}, label: "Delete", Icon { path: icons::TRASH } } }
}

let app = uxide::headless::Headless::mount(Remove);
assert!(app.unnamed_controls().is_empty());
```

## Large text

Texts are as large as people set them in the system, and change at once when the setting does. Since 0.1.2 also on iOS and in browsers. Try your screens with a large size:

- Do not give a `height` to a container with text in it: it would cut the text off. Use `padding`.
- Use `wrap: true` for a `Row` of chips or buttons.
- `text_scale()` says how much larger than usual texts are. It is reactive: show a column instead of a row from 1.5 on, for example.
- `max_scale: 1.3` on a `Text` stops a single huge number from growing further. Leave text that people read alone.

In a browser the size is the browser's own text size. Tests change it with `app.set_text_scale(2.0)`.

## Less motion

Movements of Uxide stop for people who asked their system for less motion. For those that the app calculates itself, [`reduced_motion()`](motion.md#less-motion) says so. Since the next version.

## What is missing

Nobody has checked the framework as a whole for accessibility yet. Safari on an iPhone has a text size of its own, which Uxide does not follow.
