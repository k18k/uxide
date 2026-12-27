# The splash screen

This page sets the picture that people see until the first screen is there. Since 0.2.

Between the tap on the icon and the first screen, iOS, Android and the page of a web app show a picture on a color. Without any setting it is the icon of the app on `web.theme_color`, or on white, and on black in dark mode.

```toml
[splash]
image = "assets/splash.png"        # instead of the icon; any shape, also transparent
background = "#ffffff"
dark_image = "assets/splash-dark.png"
dark_background = "#111111"
size = 128                         # the longer side of the picture, in points
```

Android shows only what fits into a circle of 192 points: a square picture of 135 points, or a round one of 192. The simulator and some phones keep the old splash screen for a while after you have changed it; delete the app there to see the new one.

## Until the data is there

The splash screen goes away with the first screen. An app that would only show a spinner then can keep it a little longer:

```rust
use uxide::prelude::*;

#[component]
fn App() -> impl IntoView {
    let orders = query::<Vec<String>>("orders", || Request::get("/orders"));
    keep_splash_while(move || matches!(orders.get(), Load::Loading));
    ux! {
        Text { text: move || format!("{:?}", orders.get()) }
    }
}
```

The closure follows its signals. When it says `false` for the first time, or the component is gone, the splash screen fades out for good. Several components can wait, and the last one ends it.

It covers the whole app, so make sure that it ends: a request that fails does, one without a connection can take a minute. `cover` and `Spinner` are for everything that happens later.

## On the web

The picture is in the page itself, before any code runs, and the app follows as it arrives. When that takes longer than half a second, a line shows how far it is. If the code cannot be loaded, a button offers another try.

For something of your own, write the inside of the splash screen in HTML and name the file:

```toml
[web]
splash = "splash.html"
```

```html
<img src="assets/logo.svg" alt="" width="160" />
<p style="opacity: var(--progress)">Almost there</p>
```

`--progress` grows from 0 to 1 while the code arrives. The element around it has the id `splash` and fills the window with the background from `[splash]`.
