# Patches

This page shows how to correct or change a part of an app that is in the stores already, without a new version in the stores. Since 0.4.1.

You mark the components that a patch may replace. They are compiled into the app as a *package*, WebAssembly that the app runs in an interpreter, and a *patch* is a newer package. Everything else stays native: the views that a package shows are the same native views, and the other components of the app do not change.

It costs something, so mark what you expect to change, not the whole app:

- The app contains an interpreter and its packages. The package of a small app has about half a megabyte.
- The Rust code of a patchable component runs in the interpreter from the first day, not only after a patch, so that you test what your users get. It is many times slower than compiled code. For screens that show data and answer to taps you do not notice; a loop over a large picture belongs into the native part.

A web app needs none of this, because a page always loads its newest version. There the same components run compiled.

## Mark a component

```toml
[dependencies]
uxide = { version = "0.4.1", features = ["patchable"] }
serde = { version = "1", features = ["derive"] }
```

```rust,ignore (needs the feature patchable)
use std::rc::Rc;
use uxide::prelude::*;

#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Tea {
    name: String,
    price: f64,
}

#[component(patchable)]
fn Offer(tea: Tea, on_order: Rc<dyn Fn(u32)>) -> impl IntoView {
    let count = signal(1);
    let Tea { name, price } = tea;
    ux! {
        View {
            gap: 12,
            Text { "{count} × {name} for {price}" }
            Button { on_click: move || count.update(|count| *count += 1), "One more" }
            Button { on_click: move || on_order(count.get()), "Order" }
            Stars { count: 4 }
        }
    }
}

#[component(native)]
fn Stars(count: u8) -> impl IntoView {
    ux! { Text { "{count} of 5 stars" } }
}
```

You use it like any other component. A closure needs its type written out:

```rust,ignore (needs the feature patchable)
let on_order: Rc<dyn Fn(u32)> = Rc::new(move |number| ordered.update(|all| *all += number));
ux! {
    Offer { tea: Tea { name: "Green tea".into(), price: 4.5 }, on_order: on_order }
}
```

- What a patchable component calls, functions and components, goes into its package too, and a patch can change it.
- `#[component(native)]` makes an exception. It stays as it was built, also inside of a patchable component. Use it for a native element of your own or for something that has to be fast.
- `Tabs`, a `Stack` and `routes` can be inside of a patchable component too, since the next version. Before that only the screens in them can.
- With `#[component(patchable = "shop")]` the component goes into a package of its own, called `shop`. The others are in `main`. When a patch of one package fails, the others go on with theirs. Each package adds about half a megabyte to the app and to a patch, so one is enough for most apps.

### What goes in and out

The two sides share no memory. The properties of a patchable or a native component can be:

- a value that serde can write and read, such as a number, a `String`, a `Vec` or a struct of yours,
- a `Signal` of such a value, which both sides can read and change,
- an `Rc<dyn Fn(…)>` with such values and without an answer.

The compiler refuses everything else, such as `children: Children`. `use_context` and `global_signal` do not cross either: a package has its own. Hand the signal over as a property.

`storage`, requests, queries, dialogs, the theme and the modules of Uxide work in a package as they do in the app. These are different:

- `background` runs its work on the main thread. Keep long computations in the native part.
- `data_dir()` and `cache_dir()` are `None`.
- A query with the same key on both sides asks the server twice, and `set_query_data` changes only the answer on its own side. `invalidate` reaches both.
- `on_crash_report` belongs into the native part.
- `cfg(target_arch = "wasm32")` is true in a package. Where you mean a browser, write `cfg(all(target_arch = "wasm32", not(target_os = "wasi")))`. A crate that needs threads or C code may not compile for `wasm32-wasip1`.

## Prepare the app

Patches come from a folder on any server that hands out files over HTTPS. Uxide does not run one, and the server needs no code.

```bash
uxide patch keys
```

This makes two keys and prints what belongs into [`uxide.toml`](../reference/config.md#patchable). Fill in the address:

```toml
[patchable]
url = "https://example.com/patches"
keys = ["MFkwEwYH…", "MFkwEwYH…"]
```

The app takes only patches that one of the two keys has signed, so somebody who gets into your server cannot change your app. `daily.pem` signs. Move `spare.pem` to a safe place away from your computer: when the first one is lost or stolen, you sign with the other. The keys in the app cannot be changed by a patch. On a CI the text of the key comes from the variable `UXIDE_PATCH_KEY`.

Do this before the first release with patchable components. An app without an address or keys never gets a patch.

Then build for the stores with `uxide build ios --archive` and `uxide build android --bundle`, as [always](ship.md). The build writes `patches.lock` next to `Cargo.lock`: what a patch for this version has to fit. **Commit it.** Without it nobody can make a patch for this version. An archive made in Xcode has no packages, and stops with an error that says so.

## Send a patch

Change the code, try it with `uxide run`, and then:

```bash
uxide patch ios android
```

The command builds the packages, compares them with every version in `patches.lock`, and says which ones can take the patch. It writes the signed files to `target/uxide/<app>/patches/upload`. Copy what is in there to your address, for example with `rsync` or a commit to GitHub Pages. Keep the older files, since a phone may be loading one.

A patch can change everything inside of its components. It is refused, with the reason, when it does not fit:

- The properties of a patchable or a native component are different now.
- It uses a native component, or native code such as the camera, that the released app does not contain.
- The app was built with a version of Uxide that speaks to packages in another way.

Then the change needs a new version in the stores. The older versions stay as they are.

## What the phone does

The app looks for a patch a second after its start, and when the user comes back to it, at most once an hour. It checks the signature and the content, keeps the patch, and runs it from the next start on. A package in which nothing has changed is not loaded again (since the next version), so with several packages a small patch stays small. To offer it at once:

```rust,ignore (needs the feature patchable)
if uxide::patches::patch_ready() {
    Button { on_click: uxide::patches::apply_patch, "Load the new version" }
}
```

`apply_patch` builds the patchable components anew. They lose their own state and keep their properties, so what must stay belongs into `storage` or into a signal of the native part.

## When a patch is broken

- A patch that fails before its first screen is there is thrown away at once, and the one before it starts, in the end the package that the app was built with. The user sees no error.
- After that, a panic in a package closes the app, unlike one in the native part. A patch that closes the app twice within five seconds of its start is taken back, and so is one that worked before and then closes it three times.
- To take a patch back yourself, run `uxide patch ios android --back` and copy the files. The phones return to what came from the store.

None of this finds a wrong price or a button that does nothing. Try a patch before you send it: put it on a server of your own, with a [variant](variants.md) of the app that has another `url`.

## What the stores say

Both stores restrict code that an app loads. Apple allows interpreted code that does not change the main purpose of the app and does not go around the safety of the system. Google forbids loading native code, and makes an exception for code that runs in an interpreter with limited access to Android. Patches are made to stay within that: the package is interpreted, and it reaches only what the app you sent in already contains.

This is how we read the rules, not a promise. No app with patches has been through a review yet. Read the current [guidelines of Apple](https://developer.apple.com/app-store/review/guidelines/) (2.5.2) and the [policy of Google](https://support.google.com/googleplay/android-developer/answer/9888379), use patches for corrections, and send larger changes through the stores.

## While you develop

`uxide run` and `uxide test` build the packages too, and look for no patches. With `--hot` the patchable components run compiled, like the rest of the app, because that is faster to change. `uxide check` also checks that the packages compile. An app started from Xcode runs without packages as well.

Releases and patches are made on macOS or Linux.
