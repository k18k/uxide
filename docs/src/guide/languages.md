# Languages, numbers and dates

This page shows how to write numbers, amounts and dates the way the user is used to, and how to translate an app. Since 0.1.2.

## Amounts and dates

`format` writes numbers, amounts and dates the way the user is used to them. The system does the writing, so the app carries no rules of its own. It is useful in an app with one language too:

```rust
use uxide::prelude::*;

#[component]
fn Invoice(total: f64, due: Date) -> impl IntoView {
    let (total, due) = (format::currency(total, "PLN"), format::date(due));
    ux! { Text { "{total}, {due}" } }
}
# let due = Date { year: 2026, month: 12, day: 25 };
# let app = uxide::headless::Headless::mount(move || ux! { Invoice { total: 12345.67, due: due } });
# assert!(app.texts()[0].ends_with("12,345.67, Dec 25, 2026"));
```

| | English | Polish |
|---|---|---|
| `format::number(12345.678)` | 12,345.678 | 12 345,678 |
| `format::decimal(2, 1)` | 2.0 | 2,0 |
| `format::percent(0.256)` | 26% | 26% |
| `format::currency(12345.67, "EUR")` | €12,345.67 | 12 345,67 € |
| `format::compact(21700)` | 21.7K | 21,7 tys. |
| `format::compact_currency(21700, "EUR")` | €21.7K | 21,7 tys. € |
| `format::date(day)` | Dec 25, 2026 | 25 gru 2026 |
| `format::date_as(day, DateStyle::Full)` | Friday, December 25, 2026 | piątek, 25 grudnia 2026 |
| `format::date_as(day, DateStyle::Month)` | December | grudzień |
| `format::time(time)` | 5:30 PM | 17:30 |
| `format::ago(ms)` | 4 minutes ago, yesterday, in 3 weeks | 4 minuty temu, wczoraj, za 3 tygodnie |

The other styles of a date are `Short`, `Medium`, `Long`, `DayMonth`, `MonthYear`, `ShortMonth`, `Weekday` and `ShortWeekday`. `ago` takes milliseconds like those of `timestamp()`. Since 0.2: `ago`. The platforms can differ in details, such as a space in `1250,00`. Tests always write like the United States.

The formats go with `language()`: they are Polish if the app has Polish texts and the user reads Polish. An app that says nothing about its languages follows the phone.

## Texts in several languages

Name the languages in `uxide.toml`, the usual one first:

```toml
[app]
languages = ["en", "pl"]
```

Each has a file next to `src/`:

```toml
# texts/en.toml
hello = "Hello, {name}!"
your_name = "Your name"

[cart]
items.one = "{count} item"
items.other = "{count} items"
```

```toml
# texts/pl.toml
hello = "Cześć, {name}!"
your_name = "Twoje imię"

[cart]
items.one = "{count} rzecz"
items.few = "{count} rzeczy"
items.many = "{count} rzeczy"
```

`t!` picks the text. In `ux!` it stands where a text can stand, and follows the signals it reads:

```rust,ignore (t! reads the files in texts/ of an app)
use uxide::prelude::*;

#[component]
fn Welcome(name: Signal<String>, items: Signal<u32>) -> impl IntoView {
    ux! {
        Text { t!("hello", name: name.get()) }
        Button { on_click: move || items.update(|items| *items += 1), t!("cart.items", count: items.get()) }
        TextInput { value: name, placeholder: t!("your_name") }
    }
}
```

Elsewhere it is a `String`. **The app does not compile** if a language lacks a text, a plural form or a value, or if `t!` passes a value that no text shows.

A text stands on one line, in quotes. `{count:.1}` works like in `format!`; for amounts and dates pass a text from `format`.

The questions of iOS for the camera and the like have [their own texts](permissions.md#in-other-languages) in `uxide.toml`.

### Plural forms

A text with forms needs `count`, a whole number. English has `one` and `other`, Polish `one`, `few` and `many`, Arabic all six: `zero`, `one`, `two`, `few`, `many`, `other`. The compiler says which ones a language needs.

Without files, `Plural::of("pl", count)` tells the form.

## From right to left

In Arabic, Hebrew, Persian and Urdu the whole layout is mirrored: `Align::Start` is on the right, a `Row` begins there, and so does the way back. Nothing has to be done for it. Drawings in a `Canvas`, pictures and `Drag` are not mirrored; `right_to_left()` says whether to turn an arrow.

## Trying it

In a test:

```rust
use uxide::prelude::*;
use uxide::headless::Headless;

let app = Headless::mount_in("ar-EG", || ux! { Text { text: language() } });
assert_eq!(app.texts(), ["ar"]);
```

On a phone, choose the language of the app in the system's settings. The app starts again with it. The browser takes the first language of its own settings.

The example [`cart`](https://github.com/k18k/uxide/tree/main/examples/cart) is in English, Polish and Arabic.
