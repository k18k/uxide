# 4. A list that stays

Load the page again, and the list is empty. Four lines change that:

```rust,ignore
use serde::{Deserialize, Serialize};

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Item { … }

let items = signal(storage::get_json::<Vec<Item>>("items").unwrap_or_default());
effect(move || items.with(|items| storage::set_json("items", items)));
```

- `storage` keeps small texts on the device, under a name. `get_json` reads one back as a list of items. The first time there is none, and `unwrap_or_default()` makes that an empty list.
- `serde` turns an `Item` into text and back. `uxide new` has put it into `Cargo.toml` already.
- An `effect` runs now, and again whenever a signal it reads changes. It is for things outside the screen, such as saving. For values use `memo`.

`storage` is right for settings and short lists. For thousands of rows there is a [database](../guide/database.md), and for passwords [`Secrets`](../guide/files.md).

There is a second kind of test now. `Headless` works without a device and can look behind the screen, here into the storage:

```rust,ignore
{{#include ../../../examples/shopping/chapters/4.rs}}
```

## Try

Add something, load the page again, and look. Then rename the field `done` to `bought` everywhere and load once more: the old data does not fit any more, so the list is empty. For an app that people use, `#[serde(alias = "done")]` on the field reads the old name too.
