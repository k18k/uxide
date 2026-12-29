# Scrolling and the keyboard

This page shows how to keep a chat at its end, how to scroll from code, and how to move the cursor from field to field. Since 0.1.2, but for `autofocus`, which is older.

## Stay at the end

A chat shows its newest message: when it opens, when a message arrives, and when the keyboard makes the screen smaller. With `stick_to_end` a `ScrollView` or a `List` does that. Who has scrolled up to read stays there.

```rust
use uxide::prelude::*;

#[component]
fn Conversation(messages: Signal<Vec<String>>) -> impl IntoView {
    let text = signal(String::new());
    let field = focus_handle();
    let send = move || {
        messages.update(|messages| messages.push(text.get()));
        text.set(String::new());
        // Return closes the keyboard; keep it open for the next message.
        field.take();
    };
    ux! {
        View {
            ScrollView {
                stick_to_end: true, gap: 8, padding: 12,
                for (index, message) in messages.get().into_iter().enumerate() {
                    key: index,
                    View { align: Align::End, View { max_width: 280, padding: 10, background: Color::Surface, Text { "{message}" } } }
                }
            }
            TextInput { value: text, placeholder: "Message", focus: field, return_key: ReturnKey::Send, on_submit: send }
        }
    }
}

let app = uxide::headless::Headless::mount(|| ux! { Conversation { messages: signal(Vec::<String>::new()) } });
app.type_text("Message", "Hello");
app.submit("Message");
assert_eq!(app.texts(), ["Hello"]);
assert_eq!(app.focused().as_deref(), Some("Message"));
```

## Scroll from code

Give a `scroll_handle()` to one `ScrollView` or `List`:

```rust
use uxide::prelude::*;

#[component]
fn Names(names: Signal<Vec<String>>) -> impl IntoView {
    let scroll = scroll_handle();
    ux! {
        View {
            Button { on_click: move || scroll.to_row(40), "Go to 40" }
            List {
                scroll: scroll,
                count: move || names.with(Vec::len),
                row: move |index| ux! { Text { text: move || names.with(|names| names[index.get()].clone()) } },
            }
        }
    }
}
```

There are `to_start()`, `to_end()`, `to(points)` and, for a `List`, `to_row(index)`. They wait until the changes of the moment are on screen, so `to_end()` right after adding something shows it. A test sees where with `app.scrolled_to()`.

A `ScrollView` and a `List` scroll up and down. Nothing scrolls sideways yet; for chips or buttons use a `Row` with `wrap: true`.

## Focus

A `focus_handle()` belongs to one `TextInput`:

| | |
|---|---|
| `focus.take()`, `focus.release()` | Puts the cursor in or takes it out, with the keyboard |
| `focus.is_focused()` | Reactive |
| `on_focus`, `on_blur` | Handlers of the `TextInput`; the second is the place to check what was typed |
| `return_key: ReturnKey::Next` | What the return key says: `Done`, `Go`, `Next`, `Search` or `Send` |
| `autofocus: true` | Takes the cursor when the field appears |

For a form, let `on_submit` of each field take the focus of the next one.

A tap beside the fields closes the keyboard, on iOS and Android since the next version. A tap on a button, a row or anything else with a handler does not, so a chat stays open for the next message. Scrolling with a finger closes it on iOS.

`keyboard_visible()` is reactive, and `hide_keyboard()` closes the keyboard whichever field has it. The layout makes room for the keyboard by itself. In a test `app.focused()` names the field that has the cursor.
