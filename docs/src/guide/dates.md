# Dates and times

This page shows how to let the user pick a date or a time, and what `Date` and `Time` can do. Since 0.1.1.

`pick_date` and `pick_time` open the system's calendar and clock:

```rust
use uxide::prelude::*;

#[component]
fn Reminder() -> impl IntoView {
    let day = signal(Date::today());
    let time = signal(Time { hour: 8, minute: 30 });
    ux! {
        Row {
            gap: 12,
            Button { on_click: move || pick_date(day.get_untracked(), move |picked| day.set(picked)), "{day}" }
            Button { on_click: move || pick_time(time.get_untracked(), move |picked| time.set(picked)), "{time}" }
        }
    }
}
# let app = uxide::headless::Headless::mount(Reminder);
# app.click("08:30");
# assert!(app.reply_native("Dates.pickTime", "17:45"));
# assert_eq!(app.buttons(), ["1970-01-01", "17:45"]);
```

The closure runs only if the user chose something.

A `Date` has `year`, `month` and `day`, a `Time` has `hour` and `minute`. Both can be compared and sorted, and serde and `{…}` write them as `2026-12-25` and `08:30`. They have no time zone: a birthday is the same day everywhere.

| | |
|---|---|
| `Date::today()`, `Time::now()` | Where the user is |
| `Date::at(milliseconds)`, `Time::at(milliseconds)` | The user's local date and time of a moment, counted from 1970 |
| `"2026-12-25".parse::<Date>()` | Reads one, and refuses a day that does not exist |

To write one for people, as in `25 gru 2026`, use [`format`](languages.md). Calculations, such as "in three weeks", are not included. The crates `jiff` and `chrono` have them.
