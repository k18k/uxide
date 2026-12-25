# Screen readers

VoiceOver, TalkBack and the readers of browsers say what the elements hold. The native elements bring most of it; a few things only you can know:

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

- `label` is what is said for an element. All visible elements take it. Give one to buttons that are only an icon, to text fields and to switches.
- A container with `on_click` is one button that says the texts in it, unless it has a `label` or other controls inside.
- `selected` tells that this is the chosen one of several. It does not change how the element looks.
- An `Image` has [`alt`](../reference/elements.md#image). An `Icon` without a `label` is not read.
- In tests, `tap`, `type_text` and `submit` find elements by their `label` too, which shows whether it is there.

In a browser, a container with `on_click` can also be reached with the Tab key and pressed with Enter or Space.

Not there yet: text that follows the size chosen in the system on iOS, and a full audit.
