# Quick reference

This page lists every element with its properties, every function of the prelude, every command of the CLI with its options, and every key of `uxide.toml`.

It is for looking things up. [Elements](elements.md), [uxide.toml](config.md) and [The uxide command](commands.md) explain the same with more words. A test compares this page with the code, so an element, a property, a command or a key that is not here does not exist.

## Elements and properties

- A **number** is `24` or `24.5`, in points if it is a size. A **text** is a `&str` or a `String`.
- **Follows** says "yes" where a property can follow signals: give it a closure without arguments, `opacity: move || …`, or a signal, `opacity: level`. `menu`, `context_menu`, `options` and `data` take a closure and no signal.
- Other properties are read once.

### Every visible element

All elements but `Tabs`, `Tab` and `Stack` have these too.

| Property | Type | Follows |
|---|---|---|
| `grow` | number: the share of the free space | |
| `width`, `height`, `min_width`, `max_width` | number | yes |
| `opacity` | number from 0 to 1 | yes |
| `offset_x`, `offset_y` | number | yes |
| `scale` | number, 1 is the natural size | yes |
| `rotate`, `flip` | number, in degrees | yes |
| `spin`, `pulse` | number, the milliseconds of one round; 0 stops | yes |
| `animate` | number, the milliseconds of a change | |
| `appear`, `disappear` | `Appear` | |
| `label` | text for screen readers | yes |
| `selected` | `bool`, for screen readers | yes |
| `menu`, `context_menu` | `[MenuItem::new("Rename", \|\| …), …]` | yes |
| `element_ref` | `ElementRef`, from `element_ref()` | |

### View, Row, ScrollView, Layers

| Property | Type | Follows |
|---|---|---|
| `padding`, `padding_x`, `padding_y`, `padding_top`, `padding_bottom`, `padding_start`, `padding_end` | number | |
| `gap` | number | |
| `align` | `Align` | |
| `justify` | `Justify` | |
| `background` | `Color` or `Gradient` | yes |
| `corner_radius`, `corner_radius_top`, `corner_radius_bottom` | number | |
| `shadow` | number | |
| `border`, `border_top`, `border_bottom`, `border_start`, `border_end` | number, the width of the line | |
| `border_color` | `Color` | yes |
| `text`, or a string | text: adds a `Text` | yes |
| `on_click`, `on_long_press` | `\|\| …` | |
| `on_drag` | `\|drag: Drag\| …` | |
| `on_pinch` | `\|pinch: Pinch\| …` | |
| `disabled` | `bool`: `on_click` and the gestures do nothing | yes |
| `animate_layout` | number, in milliseconds | |

Only for `Row`:

| Property | Type | Follows |
|---|---|---|
| `wrap` | `bool` | |

Only for `ScrollView`:

| Property | Type | Follows |
|---|---|---|
| `scroll` | `Scroll`, from `scroll_handle()` | |
| `stick_to_end` | `bool` | |
| `on_refresh` | `\|\| …` | |
| `refreshing` | `bool` | yes |

### Text

| Property | Type | Follows |
|---|---|---|
| `text`, or a string | text | yes |
| `font_size`, `line_height` | number | |
| `bold` | `bool` | |
| `weight` | `Weight` | |
| `font` | text: the name of the family | |
| `color` | `Color` | yes |
| `align` | `Align` | |
| `max_lines` | `u32` | |
| `max_scale` | number | |
| `selectable` | `bool` | |
| `spans` | list of `Span`; one with `.on_click(\|\| …)`, or `Span::link("text", "https://…")`, is a link | yes |

### Button

| Property | Type | Follows |
|---|---|---|
| `text`, or a string | text | yes |
| `on_click` | `\|\| …` | |
| `disabled` | `bool` | yes |

### TextInput

| Property | Type | Follows |
|---|---|---|
| `value` | `Signal<String>`, both ways | |
| `placeholder` | text | |
| `secure`, `multiline`, `autofocus`, `plain`, `bare` | `bool` | |
| `max_lines` | `u32` | |
| `keyboard` | `Keyboard` | |
| `content` | `ContentType` | |
| `return_key` | `ReturnKey` | |
| `font_size` | number | |
| `font` | text: the name of the family | |
| `weight` | `Weight` | |
| `focus` | `Focus`, from `focus_handle()` | |
| `on_submit`, `on_focus`, `on_blur` | `\|\| …` | |

### Switch

| Property | Type | Follows |
|---|---|---|
| `value` | `Signal<bool>`, both ways | |
| `checked` | `bool`, in place of `value`: what is saved | yes |
| `on_change` | `\|wanted: bool\| …`, for what the user changes | |

### Checkbox

| Property | Type | Follows |
|---|---|---|
| `value` | `Signal<bool>`, both ways | |
| `checked` | `bool`, in place of `value`: what is saved | yes |
| `on_change` | `\|wanted: bool\| …`, for what the user changes | |
| `text`, or a string | text | yes |
| `disabled` | `bool` | yes |

### Form

| Property | Type | Follows |
|---|---|---|
| `form` | `FormOf<T>`, from `form::<T>()` | |
| `on_submit` | `\|data: T\| …`, or a procedure: `api::orders::place` | |
| `on_done` | `\|answer\| …`, after a procedure in `on_submit` | |
| `text`, or a string | text: the button | yes |
| `disabled` | `bool` | yes |
| `gap` | number | |

### Field

Its `label` stands above it, in place of that of the struct.

| Property | Type | Follows |
|---|---|---|
| `of` | `SignUp::EMAIL`, made by `#[derive(Uxv)]`, `Order::ADDRESS.then(Address::CITY)`, `line.then(Line::COUNT)` | |
| `placeholder` | text | |
| `form` | `FormOf<T>`, only for two forms of one struct | |

### Slider

| Property | Type | Follows |
|---|---|---|
| `value` | `Signal<f64>`, both ways | |
| `min`, `max` | number; 0 and 1 without them | yes |
| `step` | number | |
| `on_release` | `\|value: f64\| …` | |
| `disabled` | `bool` | yes |

### Select, Segments, RadioGroup

| Property | Type | Follows |
|---|---|---|
| `value` | `Signal<T>` of any type with `Clone` and `PartialEq`, both ways | |
| `options` | `[(value, "Text"), …]`, or `["Text", …]` | yes |
| `disabled` | `bool` | yes |

Only for `Select`:

| Property | Type | Follows |
|---|---|---|
| `placeholder` | text | |

### IconButton

| Property | Type | Follows |
|---|---|---|
| `icon` | text: `icons::PLUS`, or path data | |
| `size` | number | |
| `color` | `Color` | yes |
| `on_click` | `\|\| …` | |
| `disabled` | `bool` | yes |

### Split

| Property | Type | Follows |
|---|---|---|
| `size` | `Signal<f64>`, both ways | |
| `min`, `max` | number | |
| `vertical` | `bool` | |

### ProgressBar

| Property | Type | Follows |
|---|---|---|
| `value` | number from 0 to 1; without it the end is unknown | yes |

### Spinner

It has only the properties of every visible element.

### Image

| Property | Type | Follows |
|---|---|---|
| `source` | text: an address, `asset("a.png")` or the `url` of a `PickedFile` | yes |
| `placeholder` | `Color` | |
| `corner_radius` | number | |
| `alt` | text for screen readers | |
| `on_load`, `on_error` | `\|\| …` | |
| `header` | two texts, so only as a method: `Image::new().source(url).header("Name", "value")` | |

### Icon

| Property | Type | Follows |
|---|---|---|
| `path` | text: one of [`icons`](elements.md#icon), or SVG path data for 24×24 | |
| `size` | number; 24 without it | |
| `stroke` | number; 2 without it | |
| `color` | `Color` | yes |

### Canvas

| Property | Type | Follows |
|---|---|---|
| `shapes` | `\|size: Size\| vec![Shape::…, …]` | yes |
| `on_hold` | `\|place: Option<Point>\| …` | |

`Shape`: `line(points, width, color)`, `area(points, fill)`, `dot(x, y, radius, fill)`, `bar(x, y, width, height)`, `path(data, fill)`, `text(text, x, y)`; then `.fill(…)`, `.hollow()`, `.stroke(width, color)`, `.dashed(length)`, `.corner_radius(…)`, `.opacity(…)`, `.font_size(…)`, `.weight(…)`, `.font("…")`, `.align(…)`. `.bounds()` is a `Bounds` with `x`, `y`, `width` and `height`.

### List

| Property | Type | Follows |
|---|---|---|
| `count` | `usize` | yes |
| `row` | `\|index: Signal<usize>\| ux! { … }` | |
| `on_select` | `\|index: usize\| …` | |
| `on_swipe` | `("Delete", \|index: usize\| …)` | |
| `on_move` | `\|from: usize, to: usize\| …` | |
| `columns` | `usize` | yes |
| `gap` | number, between items in `columns` | |
| `separators` | `bool` or `Separators::Inset(68.0)` | |
| `row_padding` | number | |
| `scroll` | `Scroll`, from `scroll_handle()` | |
| `stick_to_end` | `bool` | |
| `on_refresh` | `\|\| …` | |
| `refreshing` | `bool` | yes |

### Tabs

| Property | Type | Follows |
|---|---|---|
| `selected` | `Signal<usize>`, both ways | |

### Tab

| Property | Type | Follows |
|---|---|---|
| `title` | text | |
| `icon` | text: SVG path data, like `icons::HOME` | |
| `badge` | text | yes |

### Stack

| Property | Type | Follows |
|---|---|---|
| `title` | text | yes |
| `action` | `(icons::PLUS, "New", \|\| …)`, or `None` for the icon; may be repeated | |
| `hide_header` | `bool` | |

### Video

| Property | Type | Follows |
|---|---|---|
| `source` | text: an address or `asset("film.mp4")` | |
| `player` | `Player`, from `player(…)`, instead of a `source` | |
| `controls`, `autoplay`, `muted`, `repeat`, `cover` | `bool` | |

### Lottie

| Property | Type | Follows |
|---|---|---|
| `source` | text: an address or `asset("done.json")` | yes |
| `playing` | `bool` | yes |
| `speed` | number, 1 is the speed of the file | yes |
| `progress` | number from 0 to 1 | yes |
| `repeat`, `cover`, `ignore_reduced_motion` | `bool` | |
| `still` | number from 0 to 1 | |
| `on_end` | `\|\| …` | |
| `on_error` | `\|reason: String\| …` | |

### VideoFrames

| Property | Type | Follows |
|---|---|---|
| `feed` | `VideoFeed` | |
| `mirrored` | `bool` | yes |
| `whole` | `bool` | |

### WebView

| Property | Type | Follows |
|---|---|---|
| `source` | text: an address | yes |
| `html` | text: the page itself, instead of a `source` | yes |
| `page` | `WebPage`, from `web_page()` | |
| `before` | text: JavaScript that runs before the scripts of each page | |
| `media` | `bool`: the page may use camera and microphone | |
| `on_load` | `\|\| …` | |
| `on_error` | `\|reason: String\| …` | |
| `on_message` | `\|text: String\| …` | |
| `on_navigate` | `\|url: &str\| true` | |

### Native

[Your own element](../guide/native.md) is made with methods and placed in braces: `{Native::new("Chart").swift("Chart").kotlin("Chart").js("my-chart")}`.

| Property | Type | Follows |
|---|---|---|
| `swift`, `kotlin`, `js` | text: the class, or the name of the element | |
| `value` | `Signal<f64>`, both ways | |
| `data` | a number, a text, a list or a type with `#[derive(Uxv)]` | yes, as `.data_with(move \|\| …)` |
| `on_event` | `\|event: T\| …`, any type with `#[derive(Uxv)]` | |

## Values

| Type | Values |
|---|---|
| `Color` | `Text`, `SecondaryText`, `Background`, `Surface`, `Accent`, `OnAccent`, `Warning`, `Danger`, `Success`, `Separator`, `Custom("name")`, `Rgb(r, g, b)`, `Clear`; also `Color::hex(0xFF8800)`, `Color::rgba(r, g, b, 0.5)` and `.alpha(0.5)` |
| `Gradient` | `vertical`, `horizontal`, `diagonal`, `rising`, `radial`, each with `([color, color])` or `([(0.0, color), (1.0, color)])` |
| `Align` | `Start`, `Center`, `End`, `Stretch` |
| `Justify` | `Start`, `Center`, `End`, `SpaceBetween` |
| `Weight` | `Regular`, `Medium`, `Semibold`, `Bold` |
| `Keyboard` | `Text`, `Number`, `Decimal`, `Email`, `Phone`, `Url` |
| `ContentType` | `Name`, `Email`, `Password`, `NewPassword`, `OneTimeCode` |
| `ReturnKey` | `Done`, `Go`, `Next`, `Search`, `Send` |
| `Appear` | `Fade`, `Rise`, `Grow` |
| `Separators` | `None`, `Usual`, `Inset(points)` |
| `Mode` | `System`, `Light`, `Dark` |
| `Load` | `Loading`, `Ready(data)`, `Failed(error)` |
| `AppState` | `Active`, `Covered`, `Background` |
| `Access` | `Unknown`, `NotAsked`, `Granted`, `Denied`, `Restricted` |
| `Dismissed` | `ByUser`, `ByApp` |
| `Orientation` | `Portrait`, `Landscape` |
| `PlayerState` | `Loading`, `Paused`, `Playing`, `Ended`, `Failed(reason)` |
| `DateStyle` | `Short`, `Medium`, `Long`, `Full`, `DayMonth`, `MonthYear`, `Month`, `ShortMonth`, `Weekday`, `ShortWeekday` |

## Functions

All of these come with `use uxide::prelude::*;`. The [Rust API](api.md) has the exact signatures.

### State

| Function | Gives | |
|---|---|---|
| `signal(value)` | `Signal<T>` | A value that others follow: `get()`, `set(value)`, `update(\|value\| …)`, `with(\|value\| …)`, `get_untracked()`, `with_untracked(…)`, `is_alive()` |
| `memo(move \|\| …)` | `Signal<T>` | A value computed from signals |
| `effect(move \|\| …)` | | Runs now, and again when a signal it read changes |
| `batch(\|\| …)` | what the closure gives | Several changes, one update |
| `stored(value)` | `Stored<T>` | A value that does not change, for several closures: `get()`, `with(\|value\| …)` |
| `provide_context(value)` | | Hands a value to everything below the component |
| `use_context::<T>()` | `T` | That value; panics without one |
| `try_use_context::<T>()` | `Option<T>` | The same without a panic |

### Screens

| Function | Gives | |
|---|---|---|
| `push("Title", \|\| ux! { … })` | | Opens a screen with a way back |
| `pop()`, `pop_to_root()` | | Goes back one screen, or to the first |
| `replace("Title", \|\| ux! { … })` | | Puts a screen in place of all, without a way back |
| `on_return(move \|\| …)` | | Runs when the user comes back to this screen |
| `on_screen(\|screen\| …)` | | Runs for every screen that the user sees |
| `routes(current, open)` | | Gives the screens addresses, once, in the root component |
| `go(route)` | | Opens an address |
| `set_title(move \|\| …)` | | The title of this screen |
| `header_action(icon, "Label", \|\| …)` | `HeaderButton` | A button in the title bar: `.leading()`, `.destructive()` |
| `sheet(\|\| ux! { … })`, `dismiss()` | | Opens a sheet, closes the top one |
| `Sheet::open(\|\| ux! { … })` | `Sheet` | A handle: `dismiss()`, `is_open()`, `on_dismiss(\|by\| …)`, `modal(true)` |
| `cover(when, \|\| ux! { … })` | | Something over the whole app, such as a lock |
| `alert("Title", "Message")` | | A dialog that says something |
| `confirm("Title", "Message", move \|\| …)` | | A question; runs the closure after a yes |
| `Dialog::new("Title")` | `Dialog` | `.message(…)`, `.action("Delete")`, `.cancel("Keep")`, `.destructive()`, then `.show()`, `.ask(move \|\| …)` or `.await` |

### Data from a server

| Function | Gives | |
|---|---|---|
| `query(key, \|\| request)` | `Query<T>` | Loads and caches: `get()` is a `Load<T>`, `fetching()`, `refetch()` |
| `query_options(key, options, \|\| request)` | `Query<T>` | With `QueryOptions::new()`: `.stale_time(ms)`, `.refetch_every(ms)`, `.retries(n)` |
| `query_with(\|\| key, options, \|\| request)` | `Query<T>` | With a key that follows signals |
| `query_async(\|\| key, options, async \|\| …)` | `Query<T>` | With async code |
| `mutation(\|input\| request)` | `Mutation<I>` | A change: `run(input)`, `run_then(input, \|answer: T\| …)`, `pending()`, `error()` |
| `mutation_async(async \|input\| …)` | `AsyncMutation<I, T>` | The same for work with several steps, such as signing in |
| `Request::start(\|answer\| …)` | `Sending` | Sends it like `send`; `cancel()` stops it |
| `invalidate("prefix")`, `invalidate(api::todos::list)` | | Loads the keys again that start with it, or every answer of a procedure |
| `query_data(key)`, `set_query_data(key, value)` | `Option<T>` | Reads and changes the cache |
| `fetch_json(url)`, `fetch_json_with(\|\| url)` | `Resource<T>` | Loads without a cache: `get()` is a `Load<T>`, `reload()` |
| `Request::get(url)`, `post`, `put`, `delete`, `new(method, url)` | `Request` | `.header(…)`, `.json(&value)`, `.body(…)`, then `.await`, `.fetch::<T>()`, `.send(…)`, `.send_json(…)`, `.send_form(form, …)`, `.download(…)`, `.upload(…)` |
| `Response` | | `status`, `body`, `header(name)`, `text()`, `json::<T>()` |
| `FormData::new()` | `FormData` | `.text(name, value)`, `.file(name, file)` |
| `http::set_base_url(url)`, `http::set_header(name, value)` | | For every request to your server |
| `socket(url, \|message: T\| …)` | `Socket` | A WebSocket with JSON: `send(&value)`, `is_open()` |
| `socket_text(url, …)`, `socket_bytes(url, …)` | `Socket` | With texts or bytes: `send_text`, `send_bytes` |

### A server of your own

Everything here is in `rpc`, see [The RPC server](../guide/server.md). Write `use uxide::rpc::{self, mutation, query, subscription};`: the `query` and `mutation` of the prelude are for other servers.

| In the app | Gives | |
|---|---|---|
| `query(api::todos::list)`, `query(move \|\| api::todos::list(open.get()))` | `Query<T>` | Loads and caches the answer of a procedure; `query_options(options, call)` with `QueryOptions` |
| `mutation(api::todos::add)` | `rpc::Mutation` | `run(input).then(\|result\| …)`, `is_running()` is a signal, `error()` |
| `subscription(api::todos::added, \|message\| …)` | `rpc::Subscription` | `.on_start(\|\| …)`, `is_open()`, `error()`, `reopen()` |
| `api::todos::add(title)` | `rpc::Call` | `.await`, `.send(\|result\| …)`, `.header(…)`, `.key()` |
| `rpc::Failed<E>` | | `Refused(error)` is the procedure's own error, `Other(text)` anything else |

| In the server | |
|---|---|
| `#[rpc::query]`, `#[rpc::mutation]`, `#[rpc::subscription]` | An `async fn` that the app can call. The first argument is the context. Limits: `(max_body = …, time_limit = …)` |
| `rpc::router! { todos: { list, add } }` | Every procedure there is; makes `api::router(app)`, an `rpc::Service` |
| `#[rpc::root]`, `#[rpc::middleware]` | The first context, and a function that makes another one of it; with `next: rpc::Next<C>` it sees the answer too |
| `#[rpc::server]` | What follows is for the server alone |
| `rpc::Result<T>`, `rpc::Result<T, E>` | What a procedure returns; `E` has `#[derive(rpc::Error)]` |
| `rpc::Refusal::new(status, message)` | What the app is told; `?` makes a plain 500 of every other error |
| `rpc::Topic::new()` | Messages for a subscription: `.send(message)`, `.feed()`, `.feed_of(\|message\| …)`; both give an `rpc::Feed` |
| `uxide::server::run_blocking(router, address)`, `run(…).await` | Puts it [on the network](../guide/server.md#on-the-network); feature `server` |
| `.allow_origin(…)`, `.max_body(…)`, `.time_limit(…)`, `.max_streams(…)`, `.stream_time(…)` | Of an `rpc::Service`, see the [limits](../guide/server.md#limits); `.answer(request)` and `.reply(request)` for a web framework |
| `rpc::on_server_error(\|message\| …)` | The log of the server |

### Async code and time

| Function | Gives | |
|---|---|---|
| `spawn(async move { … })` | | Starts async code |
| `sleep(ms).await` | | Waits |
| `after(ms, move \|\| …)`, `every(ms, move \|\| …)` | | Runs later, or again and again while the screen is there |
| `answer(\|done\| …).await` | `Option<T>` | Awaits a function with a callback |
| `background(move \|\| …).await` | what the closure gives | Computes on another thread |
| `background_job(work, input)` | | The same with progress: `.on_report(…)`, `.stopper()`, `.await`. |
| `main_thread()` | `MainThread` | `.run(move \|\| …)` from another thread |
| `next_frame().await`, `on_frame(move \|time\| …)` | `f64` | The next frame; every frame |
| `timestamp()` | `f64` | The milliseconds since 1970 |

### The window and the keyboard

| Function | Gives | |
|---|---|---|
| `wide()` | `bool` | Room for a sidebar. Reactive |
| `window_size()` | `WindowSize` | `width` and `height`. Reactive |
| `text_scale()` | `f64` | How large the user wants texts. Reactive |
| `reduced_motion()` | `bool` | Whether the user wants less motion. Reactive |
| `app_active()`, `app_state()` | `bool`, `AppState` | Whether the app is in front. Reactive |
| `keyboard_visible()`, `hide_keyboard()` | `bool` | The keyboard on the screen. Reactive |
| `form::<T>()` | `FormOf<T>` | A form of a struct: `check((…))`, `submit()`, `fill(data)`, `fail(field, text)`, `fail_all(text)`, `refuse(&errors)`, `get(field)`, `set(field, value)`, `value()`, `is_changed()`, `is_running()`, and for lists `items(list)`, `add(list)` |
| `FormItem<T, Item>` | | An item of a list in a form, from `form.items(Order::LINES)`: `then(Line::COUNT)`, `remove()` |
| `set_form_words(\|issue\| …)` | | What forms say about mistakes |
| `focus_handle()` | `Focus` | For a `TextInput`: `take()`, `release()`, `is_focused()` |
| `scroll_handle()` | `Scroll` | For a `List` or a `ScrollView`: `to_start()`, `to_end()`, `to(points)`, `to_row(index)` |
| `on_key(\|key: Key\| …)` | | Hears a real keyboard |
| `shortcut("Ctrl+S", "Save", \|\| …)` | | Keys pressed together |
| `shortcut_label("Ctrl+S")` | `String` | `⌘S` on devices from Apple, for a hint |
| `window_title(\|\| …)`, `before_close(\|\| bool)`, `close_window()` | | The window of an app for a computer |
| `keep_screen_on(true)` | | The screen stays on while the component is there |
| `lock_orientation(Orientation::Landscape)` | | Turns the app while the component is there |
| `keep_splash_while(move \|\| …)` | | Keeps the splash screen |

### Looks and languages

| Function | Gives | |
|---|---|---|
| `set_theme(Theme::new()…)` | | `.color(role, light, dark)`, `.custom("name", light, dark)`, `.custom_alpha(…)`, `.font("Inter")` |
| `set_theme_mode(Mode::Dark)`, `theme_mode()` | `Mode` | Light, dark, or as the system |
| `t!("key", name: value)` | `String` | A text in the language of the user |
| `language()`, `locale()` | `String` | `pl` for texts; `pl-PL` for numbers and dates |
| `right_to_left()` | `bool` | Whether texts run that way |
| `format::number(…)` | `String` | Also `decimal`, `percent`, `currency`, `compact`, `compact_currency`, `date`, `date_as`, `time`, `ago` |
| `Plural::of("pl", 3)` | `Plural` | The form of a word after a number |
| `Words` | | The words of Uxide itself, for `uxide::set_words` |

### The device

| Function | Gives | |
|---|---|---|
| `storage::get(key)`, `set(key, value)`, `remove(key)`, `get_json(key)`, `set_json(key, &value)` | `Option<…>` | Small values that stay, not encrypted |
| `Secrets::get(key)`, `set(key, value)`, `remove(key)` | a native call | Encrypted values |
| `GuardedSecrets::get(key, reason, cancel)`, `set`, `has`, `remove` | a native call | Values behind a face or a finger |
| `Biometrics::unlock(reason, other_way)`, `available()` | a native call | Asks for a face or a finger |
| `Biometrics::unlock_with_code(reason)`, `has_code()` | a native call | The same, or the code of the phone |
| `Folders::pick()`, `files(folder, ends)`, `read(folder, name)`, `write(folder, name, contents)`, `rename`, `remove`, `changes(folder)` | a native call | [A folder that the user has chosen](../guide/window.md#files-of-the-user), not on the web |
| `Database::run(file, steps)`, `migrate(file, changes)`, `encrypted(file)` | a native call; `migrate` with `.await` | SQLite, with `Sql::new("… ?").bind(value)`, or `Sql::insert("table", &entry)` and `insert_or_replace` for a struct |
| `data_dir()`, `cache_dir()` | `Option<PathBuf>` | Folders for files; none on the web |
| `asset("a.png")` | `String` | The address of a file that ships with the app |
| `read_asset("a.json", \|file\| …)` | `Result<Vec<u8>, String>` | Its contents |
| `pick_photo(…)`, `take_photo(…)`, `pick_file(…)` | `PickedFile` | `url`, `name`, `mime`, `size`, `read(\|bytes\| …)` |
| `share("text")`, `share_file(name, mime, bytes)`, `save_file(name, mime, bytes, …)` | | Hands something out |
| `copy_to_clipboard("text")`, `open_url(url)`, `haptic()` | | |
| `pick_date(start, \|date\| …)`, `pick_time(start, \|time\| …)` | `Date`, `Time` | The pickers of the system. `Date::today()`, `Time::now()` |
| `Notification::new(id, "Title", "Text").show()` | | `.link("/orders/7")`, `.after(seconds)`, `.button(id, "Label")`, `.reply(id, "Label")`. [Notifications](../guide/files.md#notifications) |
| `Notifications::ask()`, `cancel(id)`, `badge(count)`, `register()`, `unregister()`, `on_token(…)`, `on_message(…)`, `on_wake(…)`, `on_button(…)` | | [Notifications](../guide/files.md) and [messages from a server](../guide/push.md) |
| `Permission::Camera.ask(\|granted\| …)`, `.access()` | `bool`, `Access` | Also `Microphone`, `Location`, `Contacts`, `Photos`, `Notifications`, `Tracking` |
| `open_app_settings().run()` | | Where the user can allow what they refused. Web, Linux and Windows need `.or(\|\| …)` before `.run()` |
| `player(source)` | `Player` | `play()`, `pause()`, `toggle()`, `seek(s)`, `position()`, `duration()`, `state()`, and [more](../guide/media.md) |
| `play_sound(source)` | | A short sound |
| `record_audio().await` | `Result<Recording, String>` | Records from the microphone |
| `sign_in(OAuth::new(url, id)…).await` | `Result<Code, SignInError>` | [Signs in](../guide/sign-in.md) in the browser |
| `sign_in_at(address, redirect).await` | `Result<String, SignInError>` | The same with an address that somebody else has made |
| `web_page()` | `WebPage` | For a `WebView`: `run(script)`, `post(text)`, `back()`, `reload()` |
| `element_ref()` | `ElementRef` | A name of an element, for native code |

A native call starts with `.then(|answer| …)`, `.run()` or `.await`. Where a platform lacks it, `.or(|| value)` or `.otherwise(|| …)` comes first.

### The app itself

| Function | Gives | |
|---|---|---|
| `app_info()` | `AppInfo` | `name`, `id`, `version`, `build`, `variant` |
| `app_value!("server")` | a text, a number or a `bool` | A value from `[values]` |
| `env("NAME")` | `Option<String>` | A value from `uxide run --env` |
| `load_flags(url)`, `flag(name, default)`, `flag_value(name, default)` | `bool`, `T` | Switches from a file on a server |
| `update_required()`, `open_store()`, `ask_for_review()` | `bool` | The app in the store |
| `on_crash_report(\|report\| …)` | `CrashReport` | What went wrong before |
| `open_inspector()` | | The inspector, in a debug build |

### Macros

| Macro | For |
|---|---|
| `ux! { … }` | Elements |
| `#[component]` | A function that is an element |
| `#[derive(Route)]` with `#[route("/orders/{id}")]` | Addresses of screens |
| `#[native_module(ios, android, web)]` | A trait whose functions are written in Swift, Kotlin or JavaScript |
| `#[rpc::query]`, `rpc::router!` and others | [A server of your own](#a-server-of-your-own) |
| `#[uxide::main]` | The function that calls `uxide::launch(App)` |
| `#[uxide::tests]` | The module with tests for a `Driver` |

### Types to name in your code

| Type | Is |
|---|---|
| `IntoView` | What a component returns: `-> impl IntoView` |
| `Children` | What is nested in a component |
| `Prop<T>`, `IntoProp` | A property that is fixed or follows signals |
| `Drag`, `Pinch` | What gestures tell: `x`, `y`, `done`; `scale`, `done` |
| `Point`, `Size`, `Shape` | For a `Canvas` |
| `Fill` | A `Color` or a `Gradient` |
| `Key` | `Char(char)`, `Enter`, `Backspace`, `Delete`, `Escape`, `Tab`, `Up`, `Down`, `Left`, `Right`, `Home`, `End`, `PageUp`, `PageDown` |
| `MenuItem` | `new("Title", \|\| …)`, then `.checked(bool)`, `.disabled(bool)`, `.destructive()` |
| `UserFolder`, `FolderFile` | A folder that the user has chosen, and a file in it: see `Folders` |
| `Handler` | A handler as a property of your own component: `on_done: Handler`, then `on_done.run()` |
| `Job<P>` | What the work of a `background_job` gets: `report(value)`, `is_cancelled()` |
| `Bytes` | Bytes for native code and from it |
| `Events<T>` | Many values of a native module: `.each(\|value\| …)` |

### Not in the prelude

Write `uxide::` before these:

| Function | |
|---|---|
| `on_cleanup(\|\| …)` | Runs when the screen or the branch of an `if` is removed |
| `untrack(\|\| …)` | Reads signals without following them |
| `global_signal(value)` | A signal that lives as long as the app |
| `clear_cache()` | Forgets every answer of a query, after signing out |
| `now()` | Milliseconds on a clock that only moves forward |
| `theme()` | The current theme |
| `set_words(words)`, `set_languages(…)` | The words of Uxide, and the languages of the app |
| `set_runtime(runtime)` | [Your own async runtime](../guide/async.md#your-own-runtime) |
| `headless::Headless`, `testing::Driver` | [Tests](../guide/testing.md) |
| `location`, `contacts`, `calls`, `scanning` | Modules for [location, contacts and calls](../guide/location.md) and for [codes](../guide/media.md#scanning-codes) |

## Commands

| Command | Options |
|---|---|
| `uxide new <folder>` | `--template tabs`, `sign-in` or `server`; `--ci github`; `--module` for a crate with native code |
| `uxide run <platform>…` | `--watch`, `--hot`, `--device <name or serial>`, `--inspect`, `--env NAME=value`, `--no-server`; for the web `--phone`, `--port <number>`, `--no-open` |
| `uxide run --preview` | `--port <number>`, `--env NAME=value`, `--no-server`: a QR code for [Uxide Preview](../guide/preview.md) |
| `uxide preview install ios`, `uxide preview install android` | `--device <name or serial>` |
| `uxide test <platform>…` | `--only <text>`, `--device <name or serial>` |
| `uxide build ios` | `--archive` for the App Store |
| `uxide build android` | `--bundle` for Google Play, `--test-key` to try it on a phone; `--arch arm64-v8a`, `armeabi-v7a`, `x86_64` or `all`, with commas between them |
| `uxide build web` | |
| `uxide build gtk` | `--arch x86_64`, `aarch64`, `armv7` or `all`, with commas between them |
| `uxide build windows` | `--msi` for an installer too |
| `uxide build mac` | `--archive` for the App Store |
| `uxide submit ios`, `uxide submit mac` | |
| `uxide submit android` | `--track internal`, `alpha`, `beta` or `production` |
| `uxide patch <platform>…` | `ios`, `android`; `--back` takes patches back |
| `uxide patch keys` | |
| `uxide check` | |
| `uxide fmt [<file>…]` | `--check`, `--stdin` |
| `uxide doctor` | |
| `uxide clean` | `--all` for everything that can be built again |
| `uxide open ios`, `uxide open android`, `uxide open mac` | |
| `uxide symbolicate <file>` | |
| `uxide upgrade [<version>]` | |
| `uxide ci github` | |

A platform is `ios`, `android`, `web`, `gtk`, `windows` or `mac`; `run` and `test` also take several, or `all`. `--variant <name>` works with `run`, `build`, `submit`, `test`, `check`, `open` and `symbolicate`, `--verbose` with every command. `uxide --version` and `uxide --help` stand alone.

Read from the environment:

| Variable | For |
|---|---|
| `UXIDE_VARIANT` | The same as `--variant` |
| `UXIDE_KEYSTORE_PASSWORD`, `UXIDE_KEY_PASSWORD` | Signing for Google Play |
| `UXIDE_GOOGLE_ACCOUNT` | `uxide submit android` |
| `UXIDE_APPLE_KEY`, `UXIDE_APPLE_KEY_ID`, `UXIDE_APPLE_ISSUER` | Signing and uploading for iOS with a key |
| `ANDROID_HOME`, `JAVA_HOME` | Where the Android SDK and Java are |
| `CHROME` | The browser for `uxide test web` |
| `BROWSER=none` | Opens no browser |

## Keys of uxide.toml

Paths are relative to `uxide.toml`.

### [app]

| Key | Type | Default |
|---|---|---|
| `name` | text | required |
| `id` | text like `com.example.notes` | required |
| `version` | text | `"1.0.0"` |
| `build` | whole number | `1` |
| `icon` | path of a square image | a gray icon |
| `platforms` | list of `"ios"`, `"android"`, `"web"`, `"gtk"`, `"mac"` | the first three |
| `scheme` | text like `notes` | none |
| `domains` | list of texts like `example.com` | none |
| `languages` | list of codes like `pl` | none |
| `assets` | path of a folder | none |
| `orientation` | `"any"`, `"portrait"`, `"landscape"` | `"any"` |

### [[font]]

| Key | Type | Default |
|---|---|---|
| `family` | text | required |
| `file` | path of a `.ttf` or `.otf` | required |
| `weight` | whole number | `400` |

### [splash]

| Key | Type | Default |
|---|---|---|
| `image` | path of a picture | the icon |
| `dark_image` | path of a picture | `image` |
| `background` | color like `"#1a73e8"` | `web.theme_color`, or white |
| `dark_background` | color | `background`, or black |
| `size` | whole number from 16 to 192 | `128` |

### [ios]

| Key | Type | Default |
|---|---|---|
| `id` | text | `app.id` |
| `deployment_target` | text | `"18.0"` |
| `team` | text | none |
| `devices` | list of `"iphone"`, `"ipad"` | both |
| `info` | table: `[ios.info]`; texts in a language: `[ios.info.pl]` | |
| `build_settings` | table of texts: `[ios.build_settings]` | |
| `entitlements` | table: `[ios.entitlements]` | |
| `frameworks` | list of texts | none |
| `privacy` | `[ios.privacy]` | |
| `package` | `[[ios.package]]` | |
| `xcframework` | `[[ios.xcframework]]` | |

### [ios.privacy]

| Key | Type | Default |
|---|---|---|
| `reasons` | table of lists: `DiskSpace = ["E174.1"]` | |
| `tracking` | `true` or `false` | `false` |
| `tracking_domains` | list of texts | none |
| `collected` | `[[ios.privacy.collected]]` | |

### [[ios.privacy.collected]]

| Key | Type | Default |
|---|---|---|
| `type` | text like `EmailAddress` | required |
| `purposes` | list of texts like `AppFunctionality` | required |
| `linked` | `true` or `false` | `false` |
| `tracking` | `true` or `false` | `false` |

### [[ios.package]]

| Key | Type | Default |
|---|---|---|
| `url` | text | this or `path` |
| `path` | path of a package | this or `url` |
| `version`, `exact`, `branch`, `revision` | text | exactly one of them with a `url` |
| `products` | list of texts | required |

### [[ios.xcframework]]

| Key | Type | Default |
|---|---|---|
| `path` | path of a framework | required |
| `embed` | `true` or `false` | `true` |

### [android]

| Key | Type | Default |
|---|---|---|
| `id` | text | `app.id` |
| `min_sdk` | whole number | `26` |
| `permissions` | list of texts | none |
| `dependencies` | list of texts | none |
| `internet` | `true` or `false` | `true` |
| `manifest` | XML for `<application>` | none |
| `signing` | `[android.signing]` | |
| `google_services` | path of a `google-services.json` | none |

### [android.signing]

| Key | Type | Default |
|---|---|---|
| `keystore` | path of a file | required |
| `alias` | text | required |

### [web]

| Key | Type | Default |
|---|---|---|
| `title` | text | `app.name` |
| `theme_color` | color | `"#ffffff"` |
| `lang` | code of a language | the first of `languages`, or `en` |
| `base` | text that starts and ends with `/` | `"/"` |
| `max_width` | whole number, in pixels | no limit |
| `head` | HTML for `<head>` | none |
| `splash` | path of a file with HTML | `[splash]` |
| `push_key` | text: the public VAPID key | none |

### [mac]

| Key | Type | Default |
|---|---|---|
| `id` | text | `ios.id` |
| `category` | text like `"public.app-category.productivity"` | none |
| `info` | table: `[mac.info]` | |
| `entitlements` | table: `[mac.entitlements]` | |
| `width` | whole number, in points, at the first start | `1000` |
| `height` | whole number, in points, at the first start | `720` |
| `min_width` | whole number, in points | `360` |
| `min_height` | whole number, in points | `300` |

### [gtk]

| Key | Type | Default |
|---|---|---|
| `architectures` | list: `"x86_64"`, `"aarch64"`, `"armv7"` | that of the computer |
| `categories` | list of names from freedesktop.org | `["Utility"]` |
| `summary` | text | `app.name` |
| `description` | text | `summary` |
| `license` | text, like `"MIT"` | none |
| `developer` | text | none |
| `homepage` | text: an address | none |
| `gnome` | text: a version of the GNOME runtime | `"50"` |
| `flatpak_permissions` | list of options for `finish-args` | none |
| `width` | whole number, in points, at the first start | `1000` |
| `height` | whole number, in points, at the first start | `720` |
| `min_width` | whole number, in points | `360` |
| `min_height` | whole number, in points | `300` |

### [windows]

| Key | Type | Default |
|---|---|---|
| `developer` | text | `app.name` |
| `width` | whole number, in points, at the first start | `1000` |
| `height` | whole number, in points, at the first start | `720` |
| `min_width` | whole number, in points | `360` |
| `min_height` | whole number, in points | `300` |

### [patchable]

Only for an app with [patches](../guide/patches.md).

| Key | Type | Default |
|---|---|---|
| `url` | text: the address of the folder with the files of `uxide patch` | required |
| `keys` | list of the public keys that `uxide patch keys` prints | required |

### [run]

| Key | Type | Default |
|---|---|---|
| `server` | name of a package, or `false` | the app's own program, if its `uxide` has the feature `server` |
| `env` | table of texts: `[run.env]` | |

### [values]

Any names, each with a text, a number, `true` or `false`, for `app_value!`.

### [variant.…]

The keys of `[app]`, and the other sections below it: `splash`, `ios`, `android`, `web`, `run`, `values` and `font`.
