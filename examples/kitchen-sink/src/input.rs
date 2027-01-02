//! What one taps, types and chooses.

use uxide::prelude::*;
use uxv::Uxv;

use crate::checks::Card;

pub const ROWS: &[&str] = &[
    "`Button`",
    "`IconButton`",
    "`TextInput`",
    "`font`",
    "`max_lines`",
    "`Switch`",
    "`Checkbox`, `Slider`, `Select`, `Segments`, `RadioGroup`, `ProgressBar`",
    "Forms and controls",
    "`Form`, `Field`",
    "Menus, `menu` and `context_menu`",
    "`on_key`, `shortcut`",
    "`pick_date`, `pick_time`",
];

#[derive(Clone, Uxv)]
struct Person {
    #[uxv(min = 1, label = "Name")]
    name: String,
    #[uxv(email, label = "E-mail")]
    email: String,
    #[uxv(min = 18, label = "Age")]
    age: u32,
    #[uxv(label = "Send me news")]
    news: bool,
}

#[component]
pub fn Input() -> impl IntoView {
    let (count, off) = (signal(0), signal(false));
    let (name, note, code) = (signal(String::new()), signal(String::new()), signal(String::new()));
    let sent = signal(String::new());
    let (saved, chosen, pressed) =
        (signal(false), signal(String::from("nothing yet")), signal(String::from("no key yet")));
    let (date, time) = (signal(Date::today()), signal(Time::now()));
    shortcut("Ctrl+K", "Say hello", move || pressed.set("the shortcut".into()));
    on_key(move |key| {
        pressed.set(format!("{key:?}"));
        false
    });
    let choose = move |what: &'static str| move || chosen.set(what.into());
    let form = form::<Person>();
    ux! {
        Card {
            row: ROWS[0],
            how: "It counts each tap, and a quick double tap twice. The second one cannot be pressed while the switch is on.",
            Row {
                gap: 12,
                align: Align::Center,
                Button { on_click: move || count.update(|count| *count += 1), "Count" }
                Button { disabled: off, on_click: move || count.set(0), "Back to zero" }
                Switch { value: off, label: "Turn the button off" }
            }
            Text { "Counted {count}" }
        }
        Card {
            row: ROWS[1],
            how: "Only a picture, and a screen reader says \"Add one\".",
            IconButton { icon: icons::PLUS, label: "Add one", on_click: move || count.update(|count| *count += 1) }
        }
        Card {
            row: ROWS[2],
            how: "The text below follows each letter, with accents too. Return sends it. The keyboard covers no field, and a tap beside it closes it. The second field hides what is typed.",
            TextInput {
                value: name,
                placeholder: "Your name",
                content: ContentType::Name,
                on_submit: move || sent.set(name.get()),
            }
            TextInput { value: code, placeholder: "A number nobody sees", secure: true, keyboard: Keyboard::Number }
            Text { "Hello, {name}! Sent: {sent}" }
        }
        Card {
            row: ROWS[3],
            how: "The field has letters that are all equally wide, if this device has such a font.",
            TextInput { value: name, placeholder: "In another font", font: "Courier New" }
        }
        Card {
            row: ROWS[4],
            how: "It grows with each line until the third. Then it scrolls.",
            TextInput { value: note, placeholder: "Several lines", multiline: true, max_lines: 3 }
        }
        Card {
            row: ROWS[5],
            how: "It moves when you tap it, and with a finger that drags it.",
            Row {
                align: Align::Center,
                Text { grow: 1, text: move || if saved.get() { "On" } else { "Off" } }
                Switch { value: saved, label: "On or off" }
            }
        }
        Card { row: ROWS[6], how: "Each one changes the line above it.", Controls {} }
        Card {
            row: ROWS[7],
            how: "The same controls while they are off: gray, and a tap does nothing.",
            Checkbox {
                checked: true,
                disabled: true,
                on_change: |_| alert("Oh", "This must not open"),
                "Cannot be changed"
            }
            Slider { value: signal(0.5), disabled: true, label: "Cannot be moved" }
        }
        Card {
            row: ROWS[8],
            how: "Press Save at once: each mistake stands at its field, and the first one gets the cursor. Return goes to the next field.",
            Form { form: form, on_submit: move |person: Person| alert("Saved", &person.name), "Save" }
        }
        Card {
            row: ROWS[9],
            how: "The button opens a menu of the system. So does a long press on the line, or a right click.",
            Row {
                gap: 16,
                align: Align::Center,
                Button {
                    menu: [
                        MenuItem::new("Rename", choose("rename")).checked(true),
                        MenuItem::new("Cannot be chosen", choose("an error")).disabled(true),
                        MenuItem::new("Delete", choose("delete")).destructive(),
                    ],
                    "Actions"
                }
                View {
                    padding: 10,
                    border: 1,
                    border_color: Color::Separator,
                    corner_radius: 8,
                    context_menu: [MenuItem::new("Copy", choose("copy")), MenuItem::new("Move", choose("move"))],
                    Text { "Hold me" }
                }
            }
            Text { "Chosen: {chosen}" }
        }
        Card {
            row: ROWS[10],
            how: "With a real keyboard: press letters, Escape and arrows while no field has the cursor, then Ctrl+K, or ⌘K at Apple.",
            Text { "Pressed: {pressed}" }
        }
        Card {
            row: ROWS[11],
            how: "The calendar and the clock of the system, in your language.",
            Row {
                gap: 12,
                Button {
                    on_click: move || pick_date(date.get(), move |new| date.set(new)),
                    text: move || format::date_as(date.get(), DateStyle::Long),
                }
                Button {
                    on_click: move || pick_time(time.get(), move |new| time.set(new)),
                    text: move || format::time(time.get()),
                }
            }
        }
    }
}

#[component]
fn Controls() -> impl IntoView {
    let (agreed, loud) = (signal(false), signal(0.4));
    let (city, size, way) = (signal(None::<&'static str>), signal("M"), signal("train"));
    ux! {
        Text {
            text: move || {
                let agreed = if agreed.get() { "agreed" } else { "not agreed" };
                format!(
                    "{agreed}, {:.0} %, {}, {}, by {}",
                    loud.get() * 100.0,
                    city.get().unwrap_or("no city"),
                    size.get(),
                    way.get()
                )
            },
        }
        Checkbox { value: agreed, "I agree" }
        Slider { value: loud, min: 0, max: 1, step: 0.1, label: "Loudness" }
        Select {
            value: city,
            placeholder: "City",
            label: "City",
            options: [(Some("Oslo"), "Oslo"), (Some("Kraków"), "Kraków")],
        }
        Segments { value: size, label: "Size", options: ["S", "M", "L"] }
        RadioGroup { value: way, label: "Way", options: [("train", "By train"), ("bike", "By bike")] }
        ProgressBar { value: loud, label: "As loud as above" }
        ProgressBar { label: "Without an end" }
    }
}
