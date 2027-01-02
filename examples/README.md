# Examples

Each folder is a complete app: Rust in `src/lib.rs`, a name and an id in `uxide.toml`, and native code only where the app brings its own.

| Example | What it shows |
|---|---|
| [`weather`](weather) | Six cities from one request: a query, a theme with custom colors, a detail screen, dark mode. The shortest one, so start here. |
| [`cart`](cart) | English, Polish and Arabic: texts from files, plural forms, amounts and dates of the region, a layout from right to left. |
| [`courier`](courier) | An app for macOS, Linux and Windows: tries the API of a server. Areas to drag, menus on the right button, keys, tokens in the keyring, JSON in colors, a request to stop. `cargo app run mac` or `cargo app run gtk` starts it. |
| [`folio`](folio) | Notes in Markdown in a folder of the user, for computers and phones: the list, the text and the preview beside each other, or one screen after another. With search, and a question before unsaved words are lost. |
| [`gallery`](gallery) | Art from the Cleveland Museum of Art: tabs, queries, search, saved works, a settings sheet, and a star rating written in Swift, Kotlin, JavaScript and GTK. |
| [`kitchen-sink`](kitchen-sink) | Everything that Uxide can do, each thing on a card with two buttons to say whether it works, and a report at the end. With a server for rpc, files, a web socket and signing in. [In a browser](https://kitchen-sink.uxide.dev/). |
| [`shopping`](shopping) | The app of the [tutorial](https://docs.uxide.dev/tutorial/index.html), with one file for each chapter. |
| [`todos`](todos) | An app and its server in one crate: the app calls the functions in `src/api/`. With signing in, an error with a type, and new todos that appear by themselves. `uxide run` starts both. |
| [`tour`](tour) | Most of the framework in one app: posts with comments, a sign-in form, a counter, a long list, and a native slider. |

`courier` is for computers only, and `folio` for everything but the web. The others run everywhere: in a wide window `weather` and `gallery` put more beside each other, and `Tabs` move to the side by themselves.

Run one from its folder:

```bash
cd examples/weather && cargo app run web
```

`cargo app run ios --hot` and `cargo app run android --hot` work the same way, and `mac` and `gtk` open a window. The tests need no device:

```bash
cargo test -p weather
```
