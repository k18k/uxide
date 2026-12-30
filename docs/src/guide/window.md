# Apps in a window

This page shows what an app gets on a computer: a window, keys, the right mouse button and files of the user. [macOS](mac.md), [Linux](gtk.md) and [Windows](windows.md) have a page each about what is special there and how to ship.

The components stay as they are. Each element becomes a view of the system, and a click calls your closure directly: there is no browser and no second process in it.

## What is different on a computer

- `Tabs` are a list at the side of a wide window. `wide()` [follows the window](wide.md).
- A pushed screen has an arrow back, and keys go back too: `⌘[` on a Mac, `Alt+Left`, `Escape` and the side button of a mouse on Linux and Windows. `Escape` closes a sheet.
- Nobody swipes with a mouse. In a `List` the right button offers what `on_swipe` and `on_move` do, and a row can be dragged. `context_menu` opens with the right button.
- `shortcut` and `on_key` hear a key while the window is in front. [Keys](keys.md) has more. `shortcut_label("Ctrl+S")` is `⌘S` on a Mac, for a hint in the app.
- The `label` of an `IconButton` appears when the pointer rests on it.
- Text without a `font_size` is as large as the system writes it: 13 on a Mac and 14 on Windows, where the controls are smaller than on a phone. Sizes that you name stay.
- `haptic` and `lock_orientation` do nothing.

## The window

`window_title` says what stands over the window, and `before_close` may keep it open. Both do nothing on phones and in browsers so far.

```rust
use uxide::prelude::*;

#[component]
fn Editor() -> impl IntoView {
    let (text, saved) = (signal(String::new()), signal(String::new()));
    let is_saved = move || text.get() == saved.get();
    window_title(move || if is_saved() { "Letter" } else { "Letter (not saved)" });
    before_close(move || is_saved());
    ux! { TextInput { value: text, multiline: true, grow: 1, label: "Letter" } }
}
```

The next click on the button that closes the window asks again. `close_window()` closes it without asking. The app ends with its window. At the next start the window is as large as it was.

How large it is at first, and how small people can make it, stands in `uxide.toml` under each target that has a window:

```toml
[mac]
width = 900         # 1000 without this
min_width = 480     # 360 without this

[gtk]
width = 900
min_width = 480

[windows]
width = 900
min_width = 480
```

## Files of the user

`Folders` works in a folder that the user has chosen, on computers and phones; a browser does not have it:

```rust
use uxide::prelude::*;

async fn first_note() -> Result<String, String> {
    let Some(folder) = Folders::pick().or(|| None).await else { return Ok(String::new()) };
    let files = Folders::files(folder.clone(), vec![".md".into()]).or(|| Ok(Vec::new())).await?;
    let Some(first) = files.first() else { return Ok(String::new()) };
    let contents = Folders::read(folder, &first.name).or(|| Err("not here".into())).await?;
    Ok(String::from_utf8_lossy(&contents.0).into_owned())
}
```

`Folders::changes` tells when another program has changed something. The example [`folio`](https://github.com/k18k/uxide/tree/main/examples/folio) is an app for notes that is built on it.
