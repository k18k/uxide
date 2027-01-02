# Elements and layout

This page shows how to lay out a screen with rows and columns, and how to use texts, buttons, text fields, pictures and icons. [The reference](../reference/elements.md) lists every property.

## Columns and rows

`View` puts its children in a column, `Row` side by side. `ScrollView` is a column that scrolls.

```rust
use uxide::prelude::*;

#[component]
fn Contact() -> impl IntoView {
    ux! {
        Row {
            padding: 16,
            gap: 12,
            align: Align::Center,
            background: Color::Surface,
            corner_radius: 12,
            Icon { path: icons::USER, size: 32, color: Color::Accent }
            View {
                grow: 1,
                gap: 2,
                Text { bold: true, "Ada Lovelace" }
                Text { font_size: 14, color: Color::SecondaryText, "London" }
            }
            Icon { path: icons::CHEVRON_RIGHT, color: Color::SecondaryText }
        }
    }
}
# let app = uxide::headless::Headless::mount(Contact);
# assert_eq!(app.texts(), ["Ada Lovelace", "London"]);
```

- `padding` is the space inside, `gap` the space between children. For single sides there are `padding_x`, `padding_y`, `padding_top`, `padding_bottom`, `padding_start` and `padding_end`. Since 0.1.1.
- `align` places children across the direction of the container, `justify` along it.
- In a row, a child is as wide as its content. `grow: 1` makes it take the space that is left. When there is too little space, the longest texts go on in another line first, and short ones stay whole.
- `max_width: 280` keeps an element from getting wider: a text in it wraps there, and a short one stays narrow. With `align: Align::End` around it, that is a message bubble. There is `min_width` too. Since 0.1.2.
- Sizes are in points. `width`, `height` and their limits can follow signals: `width: move || window_size().width / 2.0`. Since 0.2.
- There are no margins and no absolute positions: use `gap`, `padding` and [`Layers`](motion.md#layers). Uxide keeps content away from the cutouts of a screen by itself, and there is no setting for it.

## Buttons

`Button` is the platform's plain button:

```rust
use uxide::prelude::*;

let busy = signal(false);
let button = ux! {
    Button { disabled: move || busy.get(), on_click: move || busy.set(true), "Save" }
};
```

For a button of your own design, give any container an `on_click`. It dims while pressed. `disabled` works for it too: taps do nothing, the container is dimmed, and screen readers say it. Since 0.1.2.

```rust
use uxide::prelude::*;

#[component]
fn PrimaryButton(label: String, action: fn()) -> impl IntoView {
    ux! {
        View {
            padding: 14,
            align: Align::Center,
            background: Color::Accent,
            corner_radius: 12,
            on_click: action,
            Text { bold: true, color: Color::OnAccent, "{label}" }
        }
    }
}
```

## Text to copy

`Text { selectable: true, "{account}" }` lets people select the text, or a part of it, and copy it. On Android it shows a "…" only with `max_lines: 1`. Since 0.1.2.

## Several looks in one text

`spans` gives a text in parts, each with a color, a weight or a font of its own. With a closure it follows signals. Since 0.5; on Android and the web since 0.6, before that the parts are one text with one look.

```rust
use uxide::prelude::*;

#[component]
fn Found() -> impl IntoView {
    ux! {
        Text {
            spans: [
                "It is in ".into(),
                Span::new("main.rs").font("monospace"),
                ", line ".into(),
                Span::new("12").bold().color(Color::Accent),
            ]
        }
    }
}
# assert_eq!(uxide::headless::Headless::mount(Found).texts(), ["It is in main.rs, line 12"]);
```

A `Span` also has `background`, `italic`, `underline`, `strike` and `font_size`.

### Links and mentions

A part with `on_click` can be tapped. `Span::link` is the short way to an address. Since 0.12.

```rust
use uxide::prelude::*;

#[component]
fn Message() -> impl IntoView {
    ux! {
        Row {
            on_click: || alert("Message", "Sent at 9:41"),
            Text {
                spans: [
                    "Ask ".into(),
                    Span::new("@ada").bold().color(Color::Accent).on_click(|| alert("Ada", "Online")),
                    " or read ".into(),
                    Span::link("the guide", "https://example.com/guide"),
                ]
            }
        }
    }
}
# let app = uxide::headless::Headless::mount(Message);
# assert!(app.click("the guide"));
# assert_eq!(app.opened_urls(), ["https://example.com/guide"]);
```

- A tap beside a link belongs to what is around the text: here to the row.
- It works in a text that is `selectable`, and in one that `max_lines` cuts.
- `Span::link` has the color of links and no line below it; `.underline()` adds one. A part with `on_click` looks as you say.
- Screen readers find each link, and a keyboard reaches it.
- In tests, `app.click("@ada")` and `app.tap("@ada").await` tap the part with these words.
- On Windows a link is shown and does nothing yet.

## Text fields and switches

Both are bound to a signal in two directions: typing changes the signal, and changing the signal changes the field.

```rust
use uxide::prelude::*;

#[component]
fn SignIn() -> impl IntoView {
    let email = signal(String::new());
    let password = signal(String::new());
    let remember = signal(true);
    let ready = move || email.get().contains('@') && password.get().len() >= 8;

    ux! {
        View {
            gap: 12,
            TextInput {
                value: email,
                placeholder: "Email",
                keyboard: Keyboard::Email,
                content: ContentType::Email,
            }
            TextInput {
                value: password,
                placeholder: "Password",
                secure: true,
                content: ContentType::Password,
            }
            Row {
                align: Align::Center,
                Text { grow: 1, "Remember me" }
                Switch { value: remember }
            }
            Button { disabled: move || !ready(), on_click: || haptic(), "Sign in" }
        }
    }
}

let app = uxide::headless::Headless::mount(SignIn);
assert_eq!(app.is_disabled("Sign in"), Some(true));
app.type_text("Email", "ada@example.com");
app.type_text("Password", "12345678");
assert_eq!(app.is_disabled("Sign in"), Some(false));
```

`keyboard` picks the keyboard, and `content` lets the system offer to fill the field in. A `label` names the field for [screen readers](accessibility.md).

### A field with your own look

A `TextInput` looks like a field of its platform. With `bare` only the text is left, and the frame is up to you. Since 0.2.

```rust
use uxide::prelude::*;

#[component]
fn Search(words: Signal<String>) -> impl IntoView {
    ux! {
        Row {
            padding: 12, gap: 8, align: Align::Center, corner_radius: 12, background: Color::Surface,
            Icon { path: icons::SEARCH, size: 20, color: Color::SecondaryText }
            TextInput { grow: 1, value: words, placeholder: "Search", bare: true }
        }
    }
}
# let app = uxide::headless::Headless::mount(|| ux! { Search { words: signal(String::new()) } });
# assert!(app.type_text("Search", "tea"));
```

## Pictures and icons

```rust
use uxide::prelude::*;

let picture = ux! {
    Image { source: "https://example.com/cat.jpg", width: 120, height: 120, corner_radius: 12 }
};

// One of the built-in icons, or the path of any icon drawn on a 24×24 grid.
let icon = ux! { Icon { path: icons::HEART, size: 24, color: Color::Danger } };
let line = ux! { Icon { path: "M4 12h16", stroke: 1.5 } };
```

Pictures from the network stay on the device for as long as their server allows with `Cache-Control`, and are shown from there when there is no connection. On iOS and Android they are decoded for the size on screen, so a list of photos from a camera does not fill the memory. `placeholder` is the color until the picture is there, and with `appear: Appear::Fade` it fades in. A GIF or an animated WebP moves, unless the user has turned animations off on the phone. Since 0.1.2.

`source` can follow a signal, as the rows of a `List` need. Since 0.1.2.

```rust
use uxide::prelude::*;

let list = ux! {
    List {
        count: 300,
        row: move |index| ux! {
            Image { source: move || format!("https://example.com/{}.jpg", index.get()), width: 56, height: 56 }
        },
    }
};
```

`uxide::clear_cache()` forgets the pictures on iOS and Android too. In a browser they are in the browser's own cache.

Icon sets like [Lucide](https://lucide.dev) work: copy the `d` attribute of the `<path>`.
