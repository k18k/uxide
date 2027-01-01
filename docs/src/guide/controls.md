# Choices and menus

This page shows the controls of a settings screen, one by one: sliders, choices, checkboxes, progress and menus. Since 0.2.

A form with rules for what goes in comes from a struct: see [Forms](forms.md). `TextInput` and `Switch` are in [Elements and layout](elements.md#text-fields-and-switches), the pickers for dates in [Dates and times](dates.md). Each control is the platform's own, tied to a signal both ways: the user changes the signal, and the signal changes the control.

```rust
use uxide::prelude::*;

#[component]
fn Settings() -> impl IntoView {
    let (volume, size) = (signal(0.5), signal(16));
    let country = signal(None);
    let (delivery, news) = (signal("By mail"), signal(false));
    ux! {
        ScrollView {
            padding: 16, gap: 16,
            Slider { value: volume, label: "Volume" }
            Segments { value: size, options: [(14, "Small"), (16, "Medium"), (20, "Large")], label: "Text size" }
            Select {
                value: country,
                options: [(Some("pl"), "Poland"), (Some("de"), "Germany")],
                placeholder: "Choose a country",
                label: "Country",
            }
            RadioGroup { value: delivery, options: ["By mail", "I collect it"], label: "Delivery" }
            Checkbox { value: news, "Send me news" }
        }
    }
}

let app = uxide::headless::Headless::mount(Settings);
app.choose("Germany");
assert_eq!(app.native_data("Select").unwrap()["picked"], 1);
```

| Element | For |
|---|---|
| `Slider` | A number between `min` and `max`, 0 and 1 by default, in whole `step`s if you want. `on_release` runs when the finger lets go: the place for a request |
| `Segments` | Two to four short values, all of them in sight |
| `Select` | One of many. It opens the menu of the system |
| `RadioGroup` | One of a few with longer texts, under each other |
| `Checkbox` | Yes or no in a form. For a setting that works at once use `Switch` |
| `ProgressBar` | How much is done, from 0 to 1. Without a `value` it only says that something goes on |

Give each a `label` for [screen readers](accessibility.md); the compiler reminds you. A `Checkbox` has its text. `disabled` works for all but `ProgressBar`, also with a closure.

## Saved elsewhere

A signal in `value` changes at once. When a database or a server has the last word, give a `Switch` or a `Checkbox` what is saved in `checked`, and do the work in `on_change`. Since 0.6.

```rust
use uxide::prelude::*;

#[component]
fn Lock() -> impl IntoView {
    let locked = signal(false); // What is saved.
    let save = move |wanted| {
        Biometrics::unlock("Change the lock", "Use the code").or(|| false).then(move |is_owner| {
            if is_owner {
                locked.set(wanted);
            }
        });
    };
    ux! { Switch { checked: locked, on_change: save, label: "Lock the app" } }
}
# let app = uxide::headless::Headless::mount(|| ux! { Lock {} });
# assert!(app.toggle(0));
# assert!(app.reply_native("Biometrics.unlock", true));
```

The switch goes back until `checked` has the new value, so it never shows something that is not saved. `on_change` also works beside `value`, and runs only when the user changes it.

## Options

An option is a pair: the value for your code, and the text for the user. The value can be anything with `Clone` and `PartialEq`, such as an enum. For texts the text alone is enough. With a closure the options follow signals:

```rust
use uxide::prelude::*;

#[derive(Clone, PartialEq)]
struct City { id: u32, name: String }

#[component]
fn Cities(cities: Signal<Vec<City>>, picked: Signal<Option<u32>>) -> impl IntoView {
    let options = move || cities.get().into_iter().map(|city| (Some(city.id), city.name)).collect::<Vec<_>>();
    ux! { Select { value: picked, options: options, placeholder: "Choose a city", label: "City" } }
}
# let (cities, picked) = (signal(vec![City { id: 7, name: "Kraków".into() }]), signal(None));
# let app = uxide::headless::Headless::mount(move || ux! { Cities { cities: cities, picked: picked } });
# app.choose("Kraków");
# assert_eq!(picked.get(), Some(7));
```

## Menus

`menu` lets a `Button` or a container open a menu of the system, and `context_menu` opens one on a long press or with the right button of a mouse. Every element has both:

```rust
use uxide::prelude::*;

#[component]
fn Message(text: String, pinned: Signal<bool>) -> impl IntoView {
    let status = signal(String::new());
    let actions = move || [
        MenuItem::new("Pin", move || pinned.set(!pinned.get())).checked(pinned.get()),
        MenuItem::new("Delete", move || status.set("Deleted".to_string())).destructive(),
    ];
    ux! {
        Row {
            context_menu: actions,
            gap: 8,
            Text { grow: 1, "{text}" }
            View { menu: actions, label: "More", padding: 8, Icon { path: icons::MORE } }
        }
        Text { text: status }
    }
}
# let app = uxide::headless::Headless::mount(|| ux! { Message { text: "Hi".to_string(), pinned: signal(false) } });
# app.choose("Delete");
# assert_eq!(app.texts(), ["Hi", "Deleted"]);
```

- `MenuItem::new(text, action)`, with `.checked(…)`, `.disabled(…)` and `.destructive()`.
- Nobody sees that a `context_menu` is there, so offer what is in it in another way too.
- An element with a `menu` does not need `on_click`. One with a `context_menu` can have it, but not `on_long_press`.
- There are no pictures in menus, and no menus in menus.

## In tests

| | |
|---|---|
| `app.choose("Germany")` | An option of a `Select`, `Segments` or `RadioGroup`, or an item of a menu |
| `app.slide("Volume", 0.8)` | A `Slider`, by its label |
| `app.click("Send me news")` | A `Checkbox`, a part of `Segments` or a radio button |

In a [test on a device](testing.md#the-same-test-on-real-views) it is `app.choose("Country", "Germany").await`: first what opens the list, then the entry.
