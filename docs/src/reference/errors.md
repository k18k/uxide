# Errors

This page has the exact text of the messages of Uxide, with what each one means and what to do.

Search it for a part of your message that is not a name of yours: `…` stands for what is different each time, such as a name, a path or a number. The messages are grouped by where you see them: the compiler, the `uxide` command, the running app, tests.

Messages of Rust itself, such as `borrow of moved value`, are in [Messages from the compiler](../guide/inspector.md#messages-from-the-compiler). Habits from other frameworks that lead to an error are in [What is different](../guide/differences.md).

## The compiler: `ux!`

- `` expected a property (`name: value,`), a text (`"..."`), a child element (`Name { ... }`), an `if`, a `match`, a `for` or a `{ expression }` ``: Something stands in `ux!` that none of these is, such as a tag in angle brackets, a number or a `let`. Compute values above `ux!`.
- `` expected `,` after the value of `…` ``: A comma is missing after a property. It is optional only between elements.
- `` `…` needs a value: `…: ...,` ``: The name of a property stands there alone. Only `name,` with a comma, for `name: name`, needs no value.
- `` expected `{` after `…`: write `… { ... }` ``: An element needs braces, also an empty one: `Spinner {}`.
- `` `…` is not an element: their names start with a capital letter, like `…` ``: `view { }` is `View { }`. HTML elements such as `div` do not exist; see [Elements](elements.md).
- `` expected an element, like `View { ... }` ``: Something else stands where the name of an element should be.
- ``expected the element to show for this case, or `{ ... }` with several``: After the `=>` of a `match` comes an element, a text in quotes, or braces with several of them. `_ => {}` shows nothing.
- ``expected `{` and the cases``: A `match` has no braces after its value.
- `` expected `{` ``: An `if`, an `else` or a `for` has no braces after it.
- `` a property belongs directly inside an element, like `View { padding: 8 }`, and not beside elements or inside `if` or `for` ``: Move the property into an element. To change it with a condition, give it a closure, `opacity: move || if on.get() { 1.0 } else { 0.5 }`. In a `for`, only `key` may stand there.
- `` of the macros only `t!` can stand here; put braces around another one: `{ name!(…) }` ``: Write `{ format!("…") }`, or a text with names in it: `"{name}"`.

## The compiler: components and properties

- `` a component property must be a plain name, like `title: String` ``: A parameter of a `#[component]` is a pattern such as `(a, b): (i32, i32)`. Give it a name and take it apart in the body.
- ``a component property cannot have an attribute, and none can be left out: for a value that may be missing take an `Option`, and write `name: None` ``: There is no `#[prop(optional)]` as in Leptos. A `///` comment is allowed, and an editor shows it.
- `` a component cannot take `self` ``: A component is a function of its own, not a method.
- ``the component `…` has the name of a type it takes: call it `…View`, for example, since `ux!` finds the properties of a component under its name``: Rename the component: `OrderView` for a `struct Order`.
- `function is expected to take 0 arguments, but it takes 1 argument`: `Name {}` stands in `ux!` without any property, but the component has some. Set all of them.
- `` missing field `…` in initializer of `…` ``: A property of the component is not set. All of them are required, `children` too.
- `` struct `…` has no field named `…` ``: The component has no such property. With `children`, it does not take nested elements: add the parameter `children: Children`.
- `this component has properties that are not set`: What stands in `ux!` with empty braces is not a function without parameters. `` set them here: `Name { property: value }` `` marks the place. For most components the compiler says `function is expected to take 0 arguments` instead.
- `` no method named `…` found for struct `uxide::…` ``: The element has no such property. The [quick reference](quick.md) lists those of each element; `margin`, `class` and `style` do not exist.
- `` no method named `…_with` found for struct `uxide::…` ``: The property exists, but it cannot follow signals: `padding: move || …` looks for `padding_with`. Give it a plain value, and change it with an `if` around the element.
- `` this property takes `…`, not `…` ``: The value has the wrong type. ``expected a `…`, a closure like `move || …` that returns one, or a signal of it`` marks the place. For a text write `"{number}"`.
- ``the trait bound `…: From<…>` is not satisfied``: The value of a property cannot be turned into its type. A plain number is an `i32`: write `7_u32` for a `u32`. A component that takes a `Signal<i32>` gets the signal, not `count.get()`.
- `` an `if` needs a `bool` or a `Signal<bool>`, not `…` ``: `not a condition` marks the place. The note is the way out: `` to show something for an `Option` or a `Result`, write `if let Some(value) = signal.get() { ... }` ``.
- ``the trait bound `…: uxide::IntoView` is not satisfied``: What stands in braces is not a view. A signal belongs into a text, `"{count}"`. A closure or an iterator becomes an `if` or a `for` without braces.
- `` can't compare `…` with `…` ``: The value of a `match` or an `if let`, or the items of a `for` with a `key`, need `#[derive(Clone, PartialEq)]`.
- `` `#[uxide::main]` goes on the function that starts the app, not on a component: `#[uxide::main] fn main() { uxide::launch(…); }` ``: The function has parameters, returns something or is a `#[component]`. Write one more function that calls `uxide::launch`.
- `` `#[uxide::wake]` goes on a function without arguments: `fn wake() { … }` ``: See [while the app is closed](../guide/push.md#while-the-app-is-closed).
- `` `#[uxide::tests]` needs the tests in the same file: `mod tests { … }` ``: It does not work on `mod tests;`. Move the tests into braces.

## The compiler: patches

For the components of the page [Patches](../guide/patches.md).

- `` expected `patchable`, `patchable = "name"` or `native` ``: Something else stands in the brackets of `#[component(…)]`.
- `` this cannot cross into a package: take a value with `#[derive(Uxv)]`, a `Signal` of one, or an `Rc<dyn Fn(…)>` ``: A property of a patchable or a native component has a type such as `Children`, a reference or `impl Fn`. See [What goes in and out](../guide/patches.md#what-goes-in-and-out).
- `` only an `Rc<dyn Fn(…)>` without an answer can cross into a package ``: The closure returns something. Give the component a `Signal` with the answer.

## The compiler: warnings

- ``a `Form` needs `on_submit`: a closure that gets the data, `|data| …`, or a procedure``: Write `on_submit: |data: SignUp| …`, or the name of a procedure such as `on_submit: api::orders::place`. See [Forms](../guide/forms.md).
- `` `on_submit` can do nothing with `…` ``: The closure returns something. End it with `;`, or return the call of a procedure.
- `` `on_done` needs a procedure in `on_submit` ``: Only a procedure has an answer. In a closure, do the rest at its end.
- `` `…` is no field of `…` ``: The field belongs to another struct than the form. Into a struct inside goes `Order::ADDRESS.then(Address::CITY)`, and into a list `line.then(Line::COUNT)` with a `line` from `form.items(Order::LINES)`.
- `` this button has no name for people who use a screen reader: add `label: "…"` ``: A container with `on_click` or `menu` has only an icon or a picture in it. Add a `label`; see [Screen readers](../guide/accessibility.md).
- `` this text field has no name for people who use a screen reader: add `label: "…"` ``: A `TextInput` has neither a `placeholder` nor a `label`.
- `` this control has no name for people who use a screen reader: add `label: "…"` ``: The same for a `Slider`, a `Select`, `Segments`, a `RadioGroup` or a `ProgressBar`.
- `` a native call starts with `.then(|answer| ...)` or `.run()` ``: Without one of them, or `.await`, a call such as `Secrets::set(…)` does nothing.
- `` listening starts with `.each(|value| ...)` ``: `Events` do nothing before that.
- `` a dialog appears with `show` or `ask` ``: Or with `.await`. A `Dialog` alone does nothing.
- `` nothing is sent without `.await`, `send`, or `query`, `mutation` and `subscription` ``: The call of a [procedure](../guide/server.md) only describes the request.
- `` without `run`, no later middleware and no procedure gets the request ``: A middleware has an `rpc::Next` and does nothing with it.
- `` return it from a procedure with `#[rpc::subscription]` ``: An `rpc::Feed` alone sends nothing.
- `` an answer arrives with `.await` ``: `answer(…)` alone waits for nothing.
- `` a reply arrives with `.await` ``: The same for `sleep`, `fetch`, `next_frame` and others.
- `` a choice arrives with `.await` ``: The same for a `Dialog` that is awaited.
- `` the result arrives with `.await` ``: The same for `background`.
- ``the work stops when this is dropped: `.await` its result``: A `background_job` runs only as long as something waits for it.

## The compiler: platforms and native modules

- `` this does not work on `…`, and the app is for it ``: A module or a component does not have one of the platforms in `#[uxide::main(…)]`, which need not be the one that you compile for. `needs a fallback here` marks the place: ``say what happens there: `.or(|| value)` or `.otherwise(|| action())` before this, `.or_nothing()` for events, or `else { … }` behind a component``. Or ``if the app is not meant for it, take it out of `#[uxide::main(…)]`, and inside of a component for some targets out of its `#[component(…)]` ``. See [Platforms without the module](../guide/modules.md#platforms-without-the-module).
- `this does not work on every platform, and only an app says which ones it is for`: The crate has no `#[uxide::main(…)]`, so it is a library for any app. ``a library is for any app: add `.or(|| value)`, `.otherwise(|| action())`, or `.or_nothing()` for events, or return the call to the app``.
- `` `Call<…>` is not a future ``, in a library: The same for a call with `.await`.
- ``say which platforms the app is for: `#[uxide::main(ios, android, web)]`. There are `gtk`, `mac` and `windows` too. The compiler asks for a fallback where something does not work on all of them``: The list is missing. An app from before 0.12 had it in `uxide.toml`; `uxide upgrade` moves it.
- ``the app is not for this platform: add it to `#[uxide::main(…)]` ``: It is compiled for a platform that is not in the list.
- `` list the platforms this module has code for: `#[native_module(ios, android)]` ``: The attribute is empty.
- `` `…` is not a target: there are `ios`, `android`, `web`, `gtk`, `mac` and `windows` ``, `not a target`, or ``write the targets like `ios, android`, or `not(web)` ``: What stands in `#[component(…)]` is the list of [targets](../guide/targets.md) that the component is for.
- ``` `…` is not for this target either: give it an `else` too ```: What stands behind an `else` is not for this [target](../guide/targets.md) itself.
- ``a component without a body has native code in the folders `gtk` and `windows`, so it is for them alone: `#[component(gtk)]` or `#[component(gtk, windows)]` ``: Only a widget of GTK or a control of WinUI is made this way. For the other platforms there is [`Native`](../guide/native.md).
- `the code for … belongs into …/….rs`: A `#[component(gtk)]` or `#[component(windows)]` without a body, or a `#[native_module]` with one of the two in its list, has its Rust code in this file beside `src/`.
- `` `…` is not `ios`, `android`, `web`, `gtk`, `mac` or `windows` ``: Another word stands in the list of `#[native_module(…)]`.
- ``the class has one name on both: the Mac runs the Swift for iOS``: `#[native_module]` has another name behind `mac =` than behind `ios =`. Write `mac` alone.
- `` a native module holds only functions, like `fn unlock(reason: String) -> bool;` ``: The trait has a constant or a type in it.
- `` the body is written in Swift, Kotlin or JavaScript; say what happens without it where you call it, with `.or(...)` ``: A function of the trait has a body. End it with `;`.
- `` a function of a native module has no `self` ``: Leave `self` out: the functions are called as `Module::name(…)`.
- `` an argument must be a plain name, like `reason: String` ``: An argument is a pattern.

- ``` `--cfg uxide_gtk` and `--cfg uxide_windows` build an app, and the feature `server` of `uxide` builds a server. Build the two on their own: the app without the feature, the server without the switch. ```: See [Separate builds](../contributing/architecture.md#a-server-and-an-app-are-separate-builds).
- ``` `--cfg uxide_gtk` is for Linux and `--cfg uxide_windows` for Windows only. `uxide run mac` builds an app for macOS without a switch. ```: A switch is set in a build for another system.

## The compiler: addresses

For `#[derive(Route)]`; see [Addresses](../guide/navigation.md#addresses).

- `` `Route` is for an enum with one variant for each address ``: It stands on a struct.
- `` `…` needs an address: `#[route("/...")]` ``: A variant has no `#[route(…)]`.
- `` an address starts with `/` ``: Write `"/orders"`.
- `` `…`: a `{field}` must fill a whole part of the address ``: `/order-{id}` does not work, `/order/{id}` does.
- `` `…`: after the `?` write `name={field}` ``: As in `"/search?text={text}"`.
- `` give the fields names, like `Order { id: u32 }` ``: A variant such as `Order(u32)` has no names for the address.
- `` `…` has no field `…`, or it is used twice ``: The address names a field that the variant lacks, or the same field again.
- `` `…` is not in the address: add `{…}` to it ``: The variant has a field that the address does not name.
- ``only a value after the `?` can be left out``: A field in the path is an `Option`. Move it behind the `?`, or make two variants.
- `` `…` already has this address ``: Two variants would open for the same link.

## The compiler: procedures of a server

For [`#[rpc::query]`](../guide/server.md) and what belongs to it.

- `this function takes 2 arguments but 1 argument was supplied` at `query(…)`, or `type mismatch in function arguments` at `mutation(…)`: Those of the prelude are for other servers. Write `use uxide::rpc::{mutation, query};`.
- `cannot find type …`, `unresolved import …` or `could not find … in …`, only when the app is built for a phone or a browser: Something for the server stands in a file that both share. Put `#[rpc::server]` before it.
- `` the procedure `…` is not in the router ``, with `nobody can call this`: `` add its name to `rpc::router! { … }`: only what is there has an address ``.
- `` no middleware makes the context `…` ``, with `a procedure cannot get this`: `` write one: `#[rpc::middleware] async fn check(app: App, request: &rpc::Request) -> rpc::Result<…>` ``, `` or put `#[rpc::root]` at `…` if every request begins with it ``.
- `` conflicting implementations of trait `Context` ``: Two middlewares make the same type, or one makes the root. Each type comes from one place.
- `` conflicting implementations of trait `From<…>` for type `uxide::rpc::Error<…>` ``: An error with `derive(rpc::Error)` implements `std::error::Error` too. Leave that out; a `Display` is fine.
- `` conflicting implementations of trait `Mounted` ``: The procedure is in the router twice.
- ``a rule of the server needs `&…`, and this procedure has only `…` ``: The input has a rule with `server = …` that asks for a context which this procedure does not have. Take that context as the first argument. See [Rules that ask the server](../guide/server.md#rules-that-ask-the-server).
- ``cannot find type `…` in this scope``, with ``a function named `…` exists``, at `server = …`: The function has no `#[rpc::server]`, or cannot be a rule: that is an `async fn` whose arguments are all references, the last one a context, and that returns `bool` or a `Result<(), …>`.
- `` `…` cannot be the error of a procedure ``, with `` this has no `derive(rpc::Error)` ``: `` write `#[derive(Uxv, rpc::Error)]` at `…` ``.
- `non-inline modules in proc macro input are unstable`: `#[rpc::server] mod …;` needs Rust 1.99. See [Procedures](../guide/server.md#procedures) for older ones.
- `` a procedure is an `async fn` ``, `a procedure has no generics: app and server need one type`, `` a procedure has no `self` ``: What the function has to look like.
- `` a procedure returns an `rpc::Result<…>`: `rpc::Result<()>` for nothing ``: It returns nothing. For something else, `` this returns `…` and not an `rpc::Result` ``: `` write `rpc::Result<…>` ``, `` `rpc::Result<Todo>`, or `rpc::Result<Todo, AddError>` with an error of its own ``.
- `` the first argument is the context, like `app: App`: it says who may call this ``: The function has no arguments.
- `` a procedure gets its context as a value, like `app: App` ``: It is borrowed.
- `` expected a plain name, like `id: u32` ``: An argument is a pattern.
- `` this travels between the app and the server: write … ``: An argument is borrowed or not a type of its own, such as `&str`. The message says what to write: `` `String` ``, `` a `Vec` ``, ``the type without `&` `` or `the type itself`.
- `` a procedure takes `max_body = 10 << 20`, `time_limit = Duration::from_secs(60)` and `max_rules = 5000` ``: Another word stands in the brackets of `#[rpc::query(…)]`.
- `` a subscription returns a feed and not `…` ``: `` write `rpc::Result<rpc::Feed<…>>` ``, `` `Topic::feed` gives one: `Ok(app.news.feed())` ``.
- `` this needs a procedure with `#[rpc::query]` ``, `` this needs a procedure with `#[rpc::mutation]` ``, `` this needs a procedure with `#[rpc::subscription]` ``: `query` got a mutation, for example. `` this procedure is a `…` `` says what it is.
- `` `Call<…>` is not a future ``, or `a subscription has no single answer`: `` listen to it with `subscription(…, |message| …)` `` in place of `.await`.
- `` expected a procedure, not `…` ``: `` expected the name of a function like `api::todos::add`, or a closure that calls one ``.
- `` `…` is neither a key nor a procedure ``: For `invalidate`: `` expected a text, or a function with `#[rpc::query]` like `api::todos::list` ``.
- `` a middleware is an `async fn` ``, `a middleware has no generics: it makes one type of context`, `` a middleware has no `self` ``: What the function has to look like.
- `` a middleware returns the context it makes: `rpc::Result<Session>` ``, `` write the context that this makes: `rpc::Result<Session>` ``: The macro has to see the type in the brackets.
- `` the first argument is the context that this one is made of, like `app: App` ``, `` a middleware gets its context as a value, like `app: App` ``: The first argument is missing or borrowed.
- `` after the context a middleware takes `request: &rpc::Request`, and then `next: rpc::Next<Session>` if it wants to see the answer too ``: It has other arguments.
- `` `#[rpc::root]` stands at the struct that every request begins with ``, `the root has no generics: there is one for the whole server`: It stands somewhere else, or at a struct with type parameters.
- `` `#[rpc::server]` takes nothing: what follows is for the server alone ``, `` `#[rpc::…]` takes nothing ``: Leave out the brackets.
- `` a router needs a procedure: `rpc::router! { todos: { list, add } }` ``: It is empty.
- `` a router has its procedures in braces: `todos: { list, add }` ``, `` expected `,`: a router holds names, like `todos: { list, add }` ``: Something else stands there.
- `` `…` is in this router twice ``: Each name can stand there once.
- `this name is a part of an address: write it in ASCII`: Give the function or the module a name without accents.
- `the error of a procedure has no generics`, `the error of a procedure is an enum or a struct`: For `derive(rpc::Error)`.

## The compiler: texts and values

For `t!`; see [Languages, numbers and dates](../guide/languages.md).

- `` `t!` needs to know the languages: add `languages = ["en"]` under [app] in uxide.toml ``: The list is missing or empty.
- `` there is no texts/….toml with the texts for `…` ``: Make the file next to `uxide.toml`, in the folder `texts`.
- `` texts/….toml has no `…` ``: The key is missing in this language. ``Did you mean `…`?`` follows if another key is similar.
- `` the text in texts/….toml needs `…`: `t!("…", …: …)` ``: The text has a `{name}` that the call does not give.
- `` no text of `…` has `{…}` ``: The call gives a value that no language uses. It may be misspelled.
- `` `…` has plural forms, so it needs a number: `t!("…", count: …)` ``: The keys end in `.one`, `.other` and so on.
- `texts/….toml needs … too`: A plural form is missing that this language has, such as `few` in Polish.
- `` expected `name: value`, like `t!("cart.items", count: 3)` ``: A value stands there without its name.
- `texts/….toml, line …: …`: The file cannot be read. What is wrong in the line follows, one of the next six.
- `` a section ends with `]` ``: As in `[cart]`.
- `` expected `key = "text"` ``: The line has no `=`.
- ``write a text on one line, with `\n` for a new one``: Texts between `"""` are not read.
- `` a text stands in quotes; plural forms are keys of their own, like `items.one` ``: The value is a number, a list or a table.
- `the text does not end`: The second quote is missing.
- `` `…` is there twice ``: Two lines have the same key.

For `app_value!`; see [Values for the code](../guide/variants.md#values-for-the-code).

- ``there is no `…` under [values] in uxide.toml``: Add it, or correct the name.
- ``only the variant `…` has `…`: add it under [values] in uxide.toml too``: The usual build needs a value as well.
- `` `…` in uxide.toml is not a text, a number or `true` ``: Lists, tables and dates cannot be read.

## The command: the project

Everything that stops the `uxide` command starts with `error:`. [`uxide doctor`](commands.md) finds most of what is missing on your computer.

- ``this is not inside a Cargo project (…). Create an app with `uxide new <name>`.``: Run the command in the folder of your app. The text in brackets is what Cargo says; it may also be a mistake in `Cargo.toml`.
- `this is not inside a Cargo project (…)`: The same, from `uxide upgrade`.
- ``no `uxide.toml` found next to a Cargo.toml here. Create an app with `uxide new <name>`.``: The project is not an app of Uxide, or the file has another name.
- `several apps in this workspace (…); run the command inside one of them`: Go into the folder of one app first.
- `` the package `…` has no library: its code must be in `src/lib.rs` ``: An app is a library. Move `src/main.rs` to `src/lib.rs` and mark its `main` with `#[uxide::main]`.
- ``this app is not for …: …:… says `#[uxide::main(…)]`. Add `…` there``: The list leaves this one out. Nothing was compiled.
- ``The app has `uxide` …, but this command is …. Install the same version: `cargo install uxide-cli --version …`, or let `uxide upgrade` raise both.``: It follows after another error, which may come only from the difference.
- `This command is …, but the app uses uxide …: …`: The same as a warning, and from `uxide doctor`. The command to run follows.
- ``the package `…` has a wrong [package.metadata.uxide]: …``: A dependency with native code describes itself wrongly. Tell its author.
- ``the module `…` wants the Swift package … in another version than uxide.toml or another module: … and …``: Two parts of the app need different versions of one package. Name one under `[[ios.package]]`.
- ``…: …. This command needs `uxide` …``: The command does not find its files in the crate `uxide`. Install the version of the command that the app has.
- `` unknown command `…` ``: The list of all commands follows.
- `` unknown option `…` ``: The same for something with `--`.
- ``unknown platform `…`: choose from ios, android, web, gtk, windows, mac``: Write it in small letters.
- `the app is still open, close it first (…)`: Windows does not overwrite a program that runs. It was started by another `uxide run windows`.
- `an app for Windows can only be built on Windows`: Its icon, its libraries and the runtime are only there.
- ``an installer for Windows takes versions up to 255.255.65535, and `version` in uxide.toml is …``: For `uxide build windows --msi`. Windows cannot compare larger numbers, such as a year. The folder and the `.zip` are there; for [the installer](../guide/windows.md#the-installer) write a smaller `version`.
- `there is no ….exe in the app`: Something has taken the program away while `uxide build windows` ran, such as a scanner for viruses. Build again.
- ``This kind of Rust needs the Build Tools of Visual Studio, which `winget install Microsoft.VisualStudio.2022.BuildTools` installs, with "Desktop development with C++". On a processor of Intel or AMD another kind needs nothing else: `rustup default stable-gnu```: There are two kinds of Rust for Windows, and [both work](../guide/windows.md).
- ``The Windows App Runtime is missing, which apps need to start: `winget install Microsoft.WindowsAppRuntime.…```: From `uxide doctor`. It is a part of Windows that Microsoft gives out on its own.
- `` `…` is missing ``, `there are no libraries for …`, `` `…` is not understood ``: The compiler asks `uxide` for a list of the functions of Windows, in place of the program `dlltool`. A newer compiler may ask in another way: [tell us](https://github.com/k18k/uxide/issues).
- `the app ended with …`: `uxide run gtk`, `uxide run windows` and `uxide run mac` end with the app. What went wrong is above it.
- `does not compile for: …`: From `uxide check`. The messages of the compiler are above it.
- `failed on: …`: From `uxide run` with several platforms. The reason is above it, behind the name of the platform.
- `the build failed`: Also `the build failed (see above)`: what went wrong is above it. `--verbose` shows all that Xcode and Gradle say.

An option without its value says what is missing:

- `` `--template` needs a name: tabs, sign-in or server ``: As in `--template tabs`.
- `` `--ci` needs the name of a host: `github` ``: As in `--ci github`.
- `` `--track` needs a name, such as `internal` ``: The track of Google Play.
- `` `--env` needs a name and a value, like `--env API_URL=http://localhost:8008` ``: The `=` is missing.
- `` `--device` needs the name or id of a simulator, or the serial of an Android device ``: `xcrun simctl list` and `adb devices` show them.
- `` `--variant` needs the name of one in uxide.toml, such as `staging` ``: See [Several builds of one app](../guide/variants.md).
- `` `--only` needs a part of a test's name ``: As in `--only greets`.
- `` `--port` needs a number ``: As in `--port 9001`.
- `` `--arch` needs architectures, such as `aarch64`, with commas between them ``: For `uxide build gtk` and `uxide build android`.
- `` `…` is not an architecture of Android: arm64-v8a, armeabi-v7a, x86_64 or all ``: `arm64-v8a` is for nearly every phone, `x86_64` for emulators on some computers.
- ```--arch` is for an APK: out of a bundle, Google Play gives every phone only its own part``: Leave it out with `--bundle`.
- ``say where: `uxide test ios`, `android`, `web`, `mac` or `all`. `cargo test` needs no device.``: `uxide test` needs a platform.
- `there is a … already`: The workflow of `uxide ci github` exists. Move it away to get a new one.
- ``there is no template `…`: choose from …``: `uxide new --template` knows `tabs`, `sign-in` and `server`.
- `` there is a workflow for `github` only, not for `…` ``: For another host, copy the steps from [Building in GitHub Actions](../guide/ci.md).
- `` `…` is not a port number ``: It has to be a number up to 65535.

From `uxide new`:

- `` `…` cannot be a package name: use letters, digits and `-`, starting with a letter ``: The name of the folder becomes the name of the package.
- ``there is a project in `…` already: it has a Cargo.toml, a uxide.toml or a src folder``: Choose another folder. Nothing was changed.
- `` `…` is a file ``: A folder is needed.
- `` `…` is not a folder name ``: Such as `/`.

## The command: uxide.toml

[uxide.toml](config.md) explains every key.

- ``unknown field `…`, expected one of …``: A key is misspelled or stands in the wrong section. The names that fit follow. After it, the command says so if its version and that of the app differ.
- `` missing field `…` ``: `name` and `id` under `[app]` are required, and some keys of the other sections.
- ``uxide.toml: `… = "…"` is not a valid id. Use at least two parts of letters, digits and underscores, each starting with a letter, like `com.example.notes`.``: For `app.id` or `android.id`. A `-` is not allowed on Android.
- ``uxide.toml: `ios.id = "…"` is not a valid id, like `com.example.notes`.``: It needs a dot, and only letters, digits, `-` and `.`.
- ``uxide.toml: `app.scheme = "…"` is not a scheme of your own. Use small letters and digits, like `notes`, for links like `notes://...`.``: Without `://`, and not `http` or `https`.
- ``uxide.toml: `ios.devices` is empty; name `iphone`, `ipad` or both``: Or leave the key out: then it is both.
- ``uxide.toml: `…` under [ios.build_settings] belongs to Uxide, which would not work with another value``: The command finds the app by it, or its own Swift needs it. For the name of the app there is `name` under `[app]`.
- ``uxide.toml: [ios.info.…] is for a language that `app.languages` does not name``: Add it to `languages` under `[app]`, or correct the name of the table.
- ``uxide.toml: `…` under [ios.info.…] must be a text``: No numbers, lists or tables in there.
- ``uxide.toml: `…` has a translation and no text under [ios.info], which all other languages get``: Write the text of the first language there.
- ``uxide.toml: `…` has no text in `…`: write it under [ios.info.…]``: With one translation, a text needs one in [each language](../guide/permissions.md#in-other-languages) of the app.
- `` uxide.toml: `…` in `app.domains` is not a plain domain, like `example.com` ``: Leave out `https://` and the path.
- `` uxide.toml: `web.base = "…"` must start and end with `/`, like `/app/` ``: Write both.
- ``uxide.toml: `web.push_key` is not a public key for Web Push (VAPID). It has 87 letters, digits, `-` and `_`, and starts with a `B`. The private one belongs only on your server.``: See [Messages from a server](../guide/push.md#web).
- `` uxide.toml: … under [[ios.package]] needs a `url` with one of `version`, `exact`, `branch` or `revision`, or a `path` ``: Name exactly one of the four, and none with a `path`.
- `` uxide.toml: `…` in [values] must be a text, a number, `true` or `false` ``: No lists, tables or dates.
- `` uxide.toml: `… = "…"` is not a color like `#1a73e8` ``: Six digits after the `#`; names of colors do not work.
- ``uxide.toml: `splash.size = …` must be between 16 and 192``: Android shows nothing larger.
- ``…: say which platforms the app is for, such as `#[uxide::main(ios, android, web)]`. There are `gtk`, `mac` and `windows` too``, or ``…: `…` is not a platform: there are `ios`, `android`, `web`, `gtk`, `mac` and `windows` ``: The list in the code is missing or has another name in it. The message begins with the file and the line.
- ``… and line … say something else about the platforms of the app``: There are two `#[uxide::main(…)]` with different lists.
- ``there is no `#[uxide::main(ios, android, web)]` in …: it stands before the function that calls `uxide::launch`, and says which platforms the app is for``: The command looks for it in the files beside `src/lib.rs` and below. Write it there as it is, not in a macro.
- ``unknown field `platforms` ``: The platforms stand in the code since 0.12. `uxide upgrade` moves them.
- ``uxide.toml: `app.name` is empty``: It is what people see under the icon.
- `` uxide.toml: there is no folder … for `app.assets` ``: Make the folder or correct the path, which starts at `uxide.toml`.
- `uxide.toml: the font … must be a .ttf or .otf file`: Convert a `.woff` first.
- `uxide.toml: could not read the font …: …`: The path starts at `uxide.toml`.
- `uxide.toml: could not read the icon …: …`: The same. It has to be a PNG.
- `uxide.toml: the icon … is …x…; it must be square`: Make both sides equally long, best 1024 pixels.
- `warning: the icon … is … pixels wide; use 1024 or more, or it will look soft on large screens`: The build goes on.
- `uxide.toml: could not read the splash image …: …`: As with the icon.
- ``uxide.toml: could not read `web.splash`, …: …``: It is a path of a file with HTML, not of a picture.
- ``uxide.toml: could not read `android.google_services`, …: …``: The reason follows; see the next three.
- `this is not the google-services.json of a Firebase project`: It is another file. Download it from the settings of the project in Firebase.
- ``it is for …, but this app is `…`. Add an Android app with this id to the Firebase project and download the file again.``: The id in Firebase and the one in `uxide.toml` differ. A variant with its own id needs its own app there.
- `` it has no value for `…` ``: The file is not complete. Download it again.
- `` the variant `…` needs a name of letters, digits, `-` and `_` ``: For `[variant.…]`.
- `in [variant.…]: …`: The mistake is in this variant, also when another one is built.
- ``there is no variant `…`: uxide.toml …. Add it as [variant.…].``: `--variant` or `UXIDE_VARIANT` names one that does not exist. The known ones are in the message.

- `` uxide.toml: `patchable.url = "…"` is not an address, like `https://example.com/patches` ``: It has to begin with `https://`, or with `http://localhost` for a test on this computer.
- `` uxide.toml: `patchable.keys` has to be a list of the keys that `uxide patch keys` prints ``: The list is empty, or one of the texts is not a key. A private key does not belong there.
- ``uxide … wrote this project last, and uxide … writes it anew. If you have not changed the version yourself, there are two on this computer: `which -a uxide`.``: After an upgrade this is as it should be. If it comes again and again, an older command from crates.io and one from a branch take turns, and each writes its own project for Xcode or Gradle.

## The command: patches

From `uxide patch`, and from `uxide build` for an app with [patches](../guide/patches.md).

- `` this app has no patchable components, see https://docs.uxide.dev/guide/patches.html ``: `uxide` in `Cargo.toml` lacks the feature `patchable`.
- `` the app has the feature `patchable` of `uxide` and no component with `#[component(patchable)]`: mark one, or take the feature out of Cargo.toml ``: The app would carry an interpreter for nothing.
- `` the package `…` does not compile (see above) ``: The patchable components are compiled for `wasm32-wasip1` too. A crate with threads or C code may not work there.
- `` the app has to compile for this computer too, as for `cargo test` (see above) ``: The command asks the app itself for its components and their properties.
- `could not load the app: …`, `the app does not say what it consists of: …`: That did not work. The app needs a function with `#[uxide::main]`.
- `` say for which phones: `uxide patch ios android` ``: No platform was named.
- `` patches are for `ios` and `android`, not for `…`: a page on the web is always the newest ``: Build the web app and upload it.
- `` say where the app looks for patches: [patchable] with `url` and `keys` in uxide.toml ``: `uxide patch keys` prints that section.
- `` there is no key in … or in …: `uxide patch keys` makes two ``: On a CI, put the text of `daily.pem` into the variable.
- `` the key in … is not one of `keys` under [patchable] in uxide.toml, so no phone would take the patch ``: It is the key of another app, or a new one. Phones know only the keys that their version was built with.
- `` there is no release in … yet: `uxide build` writes it ``: A patch has to fit a released version. The file `patches.lock` belongs into the repository.
- `` the package `…` does not start: … ``: The new package was tried on this computer.
- `no version of the app can take this patch: send a new one to the stores`: The lines above it say why for each version.
- `an app with patches can be released from macOS and Linux only`: Developing works on Windows too.

## The command: iOS

- `` no available iOS simulator is called `…` ``: `xcrun simctl list devices available` shows the names.
- `no iOS simulator is available; install one in Xcode`: Xcode > Settings > Components.
- `could not list simulators (…). Is Xcode installed?`: The command line tools alone are not enough. `uxide doctor` says how to choose Xcode.
- `warning: a change will take longer to load: …`: `--hot` could not write down how the app is compiled, so Cargo does it after every change. The reason stands behind it, such as a full disk.
- `Could not reload: …. Waiting for the next change.`: `--hot` goes on with the old code. Save again, or restart the command.
- ``the App Store takes only signed apps: set `team` under [ios] in uxide.toml, see https://docs.uxide.dev/guide/ship.html#ios``: For `uxide build ios --archive`.
- `a value under [ios.entitlements] has a variable that only Xcode knows: connect an iPhone to this Mac once, so that Xcode can sign the archive itself`: Without a registered device `uxide` writes the entitlements into the archive, and knows only `$(AppIdentifierPrefix)`, `$(TeamIdentifierPrefix)`, `$(PRODUCT_BUNDLE_IDENTIFIER)` and `$(CFBundleIdentifier)`. You can also write the value itself.
- ``there is no archive yet: run `uxide build … --archive` first``: `uxide submit` uploads what that command made.
- ``the archive is version … (…), but uxide.toml says … (…): run `uxide build … --archive` again``: `uxide.toml` was changed after the build.
- `the … failed (see above)`: Xcode could not export or upload the app. Its reason is above.
- `a key of App Store Connect needs all of UXIDE_APPLE_KEY, UXIDE_APPLE_KEY_ID and UXIDE_APPLE_ISSUER`: Only some of the three variables are set.
- `UXIDE_APPLE_KEY names …, which is not a file`: It is the path of the `.p8` file.
- `The app asks the user for something: say why with … under [ios.info] in uxide.toml.`: The App Store refuses an app without these texts.
- `The app uses … (…). The App Store wants the reason: say it with … under [ios.privacy.reasons] in uxide.toml, see https://docs.uxide.dev/guide/ship.html#what-apple-wants-to-know`: Code of yours or of a dependency uses a part of the system that Apple asks about.

## The command: macOS

- `an app for the Mac can only be built on a Mac`: The other platforms can be checked there all the same.
- `an app for the Mac can only be tested on a Mac`: `cargo test` runs the same tests on any computer.
- `the app has sent no picture`: The window of the test was not there yet, or the app has ended.
- ``the App Store takes only signed apps: set `team` under [ios] in uxide.toml, see https://docs.uxide.dev/guide/mac.html``: For `uxide build mac --archive`.
- ``Apple did not accept the app (see above); `xcrun notarytool log` has the reasons``: The app is built and signed, but other Macs would refuse to open it.
- ``the Keychain of a Mac wants a signed app: set `team` under [ios] in uxide.toml``: From `Secrets`, in an app that nobody has signed.

## The command: Android

- `the Android SDK was not found. Install Android Studio, or set ANDROID_HOME to the SDK folder.`: The usual folders were looked at too.
- `the Android NDK was not found. Install it in Android Studio: Settings > Languages & Frameworks > Android SDK > SDK Tools > NDK.`: The NDK compiles Rust for Android.
- `the NDK has no compiler for Android … (…)`: `min_sdk` is higher than this NDK knows, or too low. Install a newer NDK or change `min_sdk`.
- `no Android device is connected and no emulator exists. Create one in Android Studio's Device Manager.`: Or connect a phone with USB debugging.
- ``several devices are connected, choose one with `--device <serial>`:…``: The serials follow.
- `` `…` is not connected, and nothing else is ``: Look at the cable, and allow debugging on the phone.
- `` `…` is not connected. Connected:… ``: The serial is another one.
- `could not start the emulator: …`: Start it once in Android Studio to see why.
- `the emulator did not finish starting in four minutes`: Start it in Android Studio, then run the command again.
- `Google Play takes only signed bundles: name your key under [android.signing] in uxide.toml, see https://docs.uxide.dev/guide/ship.html#android`: For `uxide build android --bundle`.
- `` `--test-key` is for an APK that you try on a phone, and `--bundle` for Google Play ``: Choose one of them.
- `a key needs both UXIDE_KEYSTORE and UXIDE_KEY_ALIAS, or [android.signing] in uxide.toml`: One of the two is not set, and `uxide.toml` does not name it either.
- `the keystore … is not there`: The path under `[android.signing]` starts at `uxide.toml`.
- `the password of the keystore is not known: set UXIDE_KEYSTORE_PASSWORD`: It is read from the environment, so that it is in no file.
- ``the app's code would not start on phones with memory pages of 16 KB, because …. Does your Cargo configuration set `max-page-size`?``: Remove that setting from `.cargo/config.toml`.
- `… does not work on phones with memory pages of 16 KB, because …. Google Play refuses updates like that from February 2027. It comes from one of your Gradle dependencies: look for a newer version.`: The build goes on. The name is that of the library.
- ``there is no bundle yet: run `uxide build android --bundle` first``: `uxide submit android` uploads what that command made.
- ``the bundle is build …, but uxide.toml says …: run `uxide build android --bundle` again``: `uxide.toml` was changed after the build.
- ``build … has been uploaded already: raise `build` in uxide.toml and build again``: A store takes each number once.
- `set UXIDE_GOOGLE_ACCOUNT to the JSON file of a service account that may publish the app`: See [Keys for Google Play](../guide/ci.md#keys-for-google-play).
- `UXIDE_GOOGLE_ACCOUNT is not JSON: …`: It names the wrong file.
- `` the file of the service account has no `…` ``: The same: it is not the key of a service account.
- `Google says no (…): …`: The reason of Google follows. Often the account has no right to this app.
- `Google gave no access`: Google did not take the key of the service account.
- `Google did not begin an edit`: Try again; the answer of Google was not complete.
- `Google did not say which build it got`: Look in the Play Console whether it has arrived.
- `could not reach Google: …`: The network, or a proxy.
- `could not sign with openssl: …`: `openssl` is missing or does not start.
- `openssl does not take the key: …`: The `private_key` in the file of the account is damaged.
- `could not run curl: …`: `curl` is missing.
- `` this can be `uxide submit ios`, `mac` or `android` ``: The web is not submitted; see [Hosting a web app](../guide/hosting.md).
- ``No messages of a server on Android without `google_services`: https://docs.uxide.dev/guide/push.html#android``: The app calls `register` and has no Firebase project, so on Android it gets an error instead of a token. Name its `google-services.json` with `google_services` under `[android]`. The build goes on.

## The command: web

- `the build has made no …`: On Linux, with `--hot`: the app needs `src/lib.rs` with its code in it.
- `` could not run `cargo`: … ``: Rust is missing, or not in the `PATH`.
- `Could not load the new code. Stop `uxide run` and start it again.`: On Linux, with `--hot`. The terminal says more.
- `the server does not compile (see above)`: The [server](../guide/server.md#run-both) of the app has a mistake. `--no-server` runs the app without it.
- `` `server` under [run] names `…`, and this workspace has no such package ``: Write the `name` from the server's `Cargo.toml`.
- `` the package `…` has no program that could be the server: write `src/main.rs` ``: See [On the network](../guide/server.md#on-the-network).
- `` the package `…` has several programs (…): name the server in `default-run` in its Cargo.toml ``: `default-run = "my-server"` under `[package]`.
- `the server is gone`: Its package was taken out while `uxide run` was starting.
- `error: could not start the server: …`: The system says why.
- `The server has ended with …. The app starts without it.`: Its last lines, marked with `server |`, say why.
- `The server does not say where it listens. The app starts all the same.`: A server that is not made with `uxide::server` should print its address, or listen where `[run.env]` says.
- `could not listen on port …: …`: Something else uses the port, often another `uxide run web`. Stop it, or add `--port 9001`.
- `could not install wasm-bindgen`: `cargo install` failed; the reason is above. The first build needs the network.
- `could not find the wasm-bindgen version in Cargo.lock`: The file is not complete. `cargo update` writes it anew.
- `This computer is in no network, so a phone cannot reach it.`: `--phone` needs a network that both are in.
- `this computer is in no network, so a phone cannot reach it`: `uxide run --preview` needs a network that both are in.
- ``no port between 4747 and 4796 is free: name one with `--port` ``: Several previews are still running, or `--port` names a port that is free.
- `` `--preview` is for every phone that scans the code: write `uxide run --preview` ``: It takes no platform.
- ``say for which phone: `uxide preview install ios` or `android` ``: See [your app on a phone](../guide/preview.md).
- ``Uxide Preview is for `ios` and `android`, not for `…` ``: On this computer `uxide run` shows the app itself.
- ``an app on an iPhone has to be signed: set `team` under [ios] in the uxide.toml of your app, and run this in its folder``: Uxide Preview is signed with the same team.
- `there is no home folder`: Uxide Preview is built in `~/.cache/uxide`. Set `HOME`, or `XDG_CACHE_HOME` for another place.
- `could not open …: …`: The folder in which Uxide Preview is built. The system says why.
- `wasm-opt failed, so the code stays as it is: …`: The build is complete, only larger.
- ``No messages of a server on Android without `google_services`: https://docs.uxide.dev/guide/push.html#android``: The app calls `register` and has no Firebase project, so on Android it gets an error instead of a token. Name its `google-services.json` with `google_services` under `[android]`. The build goes on.

## The command: tests, format, versions

- ``this app has no tests for a device. They go into a module with `#[uxide::tests]`, see https://docs.uxide.dev/guide/testing.html``: Tests with `#[test]` run with `cargo test` only.
- `tests failed on: …`: The failed tests are above, with a picture of the screen.
- ``tests in a browser need Chrome, Chromium, Edge or Brave. If you have one elsewhere, name it in `CHROME`.``: The variable holds the path of the program.
- `nothing was heard of the app for … seconds: it has crashed or hangs`: Run the app with `uxide run` to see its messages.
- `the connection to the app is gone`: The app has ended, or the simulator was closed.
- ``Xcode's test tool has stopped; `--verbose` shows what it says``: The tool that touches the simulator did not start or has crashed.
- `Xcode's test tool does not answer`: Run the tests again. If it stays, restart the simulator.
- `the system shows nothing that is called …`: A test wanted to touch a question of the system that did not come, for example because it was answered before.
- `` run `uxide fmt` ``: `uxide fmt --check` found files that are not formatted. Their names are above.
- `` could not start rustfmt: …. Add it with `rustup component add rustfmt` ``: `uxide fmt` uses it.
- `` `…` is not a version like `…` ``: `uxide upgrade` takes a whole one, such as `0.2.0`.
- `could not ask crates.io for the newest version: …`: The network. `uxide upgrade <version>` does not ask.
- `` crates.io gave no version of `uxide` ``: Try again later, or name the version.
- `could not install uxide-cli …, so nothing was changed`: The reason of Cargo is above.
- `the upgrade stopped (see above)`: The new command has failed; the reason is above.
- `the files are changed, but cargo cannot find a set of versions: …`: Another dependency needs another version of `uxide`. `git diff` shows what was changed.
- ``this is not a report that `CrashReport::json` has written: …``: `uxide symbolicate` takes the JSON of a [crash report](../guide/after-release.md#crash-reports).
- `` there are no addresses to look up for `…` ``: The report is from a platform that has none.
- ``the names of version … (…) are not in …. `uxide build` keeps them there: use the computer that built it, or put the kept folder back.``: They belong to one build and cannot be made again.
- `could not start the inspector: …`: `--inspect` found no free port.

## The command: doctor

- `Rust was not found: …`: The address to get it follows.
- `… is too old, Uxide needs …: rustup update`: Run `rustup update`.
- `an app for Linux can only be built on Linux`: On another computer a virtual machine or a container with Linux does it.
- `` `…` is not an architecture of `--arch`: there are x86_64, aarch64, armv7 and all ``, `` `--arch` needs architectures: x86_64, aarch64, armv7 or all ``: Write them like `--arch x86_64,aarch64`. `arm64` is called `aarch64` here, as in Rust.
- ``say with `--arch` what to build for: there is no build for …, that of this computer``: An app can be built here, but not for this processor.
- `…/… is not what it was: its digest is another one`: A package that `uxide build gtk` has downloaded is not the one it expects. A proxy may have changed it; try another network.
- `neither HOME nor XDG_CACHE_HOME is set`: The libraries for `uxide build gtk` are kept in `~/.cache/uxide`, so one of the two has to be there.
- `no files in it`, `no loader for programs in the libraries`, `the program is not one for Linux`, `` `gzip` takes nothing ``, `` `gzip` was not written to ``: These should not happen. Please [tell us](https://github.com/k18k/uxide/issues).
- ``… for developers is missing. Ubuntu and Debian: `sudo apt install pkg-config libgtk-4-dev libsoup-3.0-dev`. Fedora: `sudo dnf install gtk4-devel libsoup3-devel`. Arch: `sudo pacman -S gtk4 libsoup3` ``: What an app for Linux is linked with. The command for your system is in the message.
- `iOS apps can only be built on a Mac`: Build it in [GitHub Actions](../guide/ci.md).
- ``Xcode does not work: install it from the App Store, open it once, and choose it with `sudo xcode-select -s /Applications/Xcode.app` (…)``: The command line tools alone are not enough.
- `No iOS simulator: get one …`: In Xcode, under Settings > Components.
- `Java was not found: …`: Where to get it follows.
- `Java … is too old, Android needs …: …`: `JAVA_HOME` decides which Java is used.
- `The Android NDK … does not work: …`: Install it again in Android Studio.
- `The Android NDK … cannot build for memory pages of 16 KB, which Google Play asks for: install a newer one in Android Studio`: SDK Tools > NDK.
- `one thing is missing (see ✗ above)`: Also `… things are missing (see ✗ above)`. Each line with ✗ says how to get it.
- `… things are missing (see ✗ above)`: The same with a number.

## The command: files and programs

The reason of the system follows after the colon, such as `No such file or directory` or `Permission denied`.

- `could not read …: …`, `could not read Cargo.lock: …`: The file is not there, or may not be read.
- `could not write …: …`, `could not write 404.html: …`: The disk is full, or the folder belongs to somebody else.
- `could not create …: …`: The same for a folder.
- `could not remove …: …`: Another program may use a file in it.
- `could not delete …: …`: The same.
- `could not copy …: …`, `could not copy the program: …`: The same.
- `could not find …: …`: A path that was built before is gone. Build again.
- ``could not run `…`: …``, `could not run cargo: …`, `could not run xcodebuild: …`, `could not run adb: …`: The program is not installed, or not in the `PATH`.
- `could not run …: …`: The same, such as for the browser of the tests.
- `` `…` failed ``: The program ended with an error and said nothing.
- `` could not install the Rust target `…`; run `rustup target add …` ``: The build needs the target. Rust from another source than rustup cannot add it.
- ``could not read `cargo metadata`: …``: Run `cargo metadata` to see what is wrong.
- `could not read the simulator list: …`: Xcode gave another answer than expected.
- `could not find this command: …`: The program `uxide` was moved while it ran.
- `could not start …: …`: The copy of the command for this platform did not start.
- `lost track of …: …`, `lost track of cargo: …`: The system does not tell how the program ended.
- `could not encode an icon: …`: The icon cannot be made smaller. Save it again as a PNG.
- `could not listen: …`: No port is free for the tests.
- `could not write an order: …`: The connection to Xcode's test tool is gone.
- `internal error: default icon: …`, `` internal error: `…` has an unfilled placeholder near `…` ``, `the library has no folder`, `the packages have no folder`, `openssl printed no hash: …`, `rustfmt takes no input`, `unknown order …`, `a page in a browser touches itself`: A mistake in Uxide. Please [report it](https://github.com/k18k/uxide/issues).

## The running app: a dialog

A panic in a handler shows `Something went wrong` with the message, the file and the line, and the app goes on. In a browser it stops. Some other mistakes use the same dialog.

- `a value could not be stored in …: …`: On Linux: the disk is full, or the folder belongs to somebody else.
- `… could not be opened: …`, `The file could not be opened: …`: On Linux: no program is set for this address, or the file is gone. The words of the system follow.
- `A secret could not be …. The keyring of this computer said: …. It needs a program such as GNOME Keyring or KWallet.`: `Secrets` on Linux. Without a desktop, as on a server or in a container, no keyring runs.
- ``a signal was read after the screen, or the `if` branch, that created it was removed: create it further up, or check `is_alive()` first``: Code that runs later, such as an answer or a timer of another screen, read a signal that is gone.
- ``a signal was used on another thread: read its value before the work starts, and come back with `main_thread().run(…)` to change it``: A signal belongs to the thread of the screen. Read its value before `background(move || …)` or `std::thread::spawn`, and take the result out: [Async code](../guide/async.md#long-computations).
- ``a signal was changed inside of `with` or `update` of the same signal: do it after that``: The closure of `with` still holds the value. Take a copy with `get()`, or compute the new value first and call `set` after it.
- ``a signal was read inside of `update` of the same signal: use the value that `update` gives you``: `count.update(|n| *n += count.get())` cannot work: `n` is the value.
- ``no `…` in the context: a component above this one must call `provide_context` with it``: Call `provide_context` in a component around this one, before its `ux!`. `try_use_context` gives an `Option` instead.
- ``there is no form of `…` here: call `form::<…>()` in this component or in one above it``: A `Field` looks for the [form](../guide/forms.md) of its struct.
- ``a form cannot show `…` of `…` by itself: put an element of yours into its `Field` ``: A map, a tuple, an enum with data, or a struct that contains itself, in the struct of a [form](../guide/forms.md#an-element-of-yours). Lay the form out with `Field`, and put your element into that one.
- ``a form does not know `…` in `…`: set `…` as a whole, with an element of yours``: The same kinds of values have no fields in a form, so `then` leads nowhere. Use `form.set(Order::EXTRA, …)` with the whole value.
- `no platform on this thread: this can only be called on the main thread, while the app is running`: `alert`, `storage`, `push` and others work after `uxide::launch` only, and on the main thread: [`main_thread().run(…)`](../guide/async.md#back-to-the-main-thread) leads there. In a test, mount a component first: `Headless::mount(App)`.
- `` `…()` was called on a thread that belongs to no app: in a test, ask for the folder on the thread of the test and hand the path over ``: Each test with `Headless` has a `data_dir()` and a `cache_dir()` of its own, and another thread does not know of which test it is. In an app every thread may ask.
- ``A notification has buttons, and nobody hears of them: call `Notifications::on_button` in the function with `#[uxide::wake]`.``: A press would do nothing. See [buttons](../guide/files.md#buttons). Only debug builds say this.
- ``Nothing can open `…`: call `routes(…)` in the root component.``: `go` was called, and no component on the screen has called [`routes`](../guide/navigation.md). Only debug builds say this. For a link from outside it is a line in the log.
- ``The app has no route for `…`: no address of the enum in `routes(…)` is like that.``: `go` got a route of another enum than the one in `routes`, or a link from outside names a screen that does not exist. Only debug builds say this.
- `` `push` needs a `Stack`: wrap the screen (or the tab's content) in `Stack { ... }`. ``, `` `replace` needs a `Stack`: wrap the screen (or the tab's content) in `Stack { ... }`. ``, on iOS `` `…` needs a `Stack`: wrap the screen (or the tab's content) in `Stack { ... }`. ``: The tab or the app has no `Stack` as its root.
- `` `…` is not available here. Say what happens without it, with `.or` or `.otherwise`. ``: The app has no native code for this module on this platform.
- `….…: …`, such as `Biometrics.unlock: add NSFaceIDUsageDescription under [ios.info] in uxide.toml`: A native module, its function, and what it reported. The reasons are under [native code](#the-running-app-native-code).
- `unexpected answer (…): …`: Native code answered with something that does not fit the type in Rust.
- `` `…` reported …, which is not a `…`: … ``: The same for `on_event` of a `Native` element.
- `` `…` is not a key: write a letter or a name such as `Escape`, with `Ctrl+`, `Shift+` or `Alt+` before it ``: The first argument of `shortcut` or `press_key`.
- `Unexpected message from …: …`: A message of a `socket` does not fit the type. The message is below it. Only debug builds say this.
- `Unexpected message of a subscription: …`: The same for `rpc::subscription`.
- `… could not be shared: …`: `share_file` could not write or open the file.
- `The animation … cannot be shown: …`: A `Lottie` without `on_error`. The reason follows; see below.
- ``the Android side failed in `Bridge.…` (see the device log for the Java exception)``: `adb logcat` shows the exception. Please [report it](https://github.com/k18k/uxide/issues).
- ``could not call `Bridge.…`: …``: The same: the Kotlin half of Uxide does not fit the Rust half. Stop `uxide run` and start it again.
- `the input of a job cannot be read again: …`: What goes into `background_job` has to be the same after it was written as JSON and read.
- `The work in the background failed`: A panic in `background` or in a job, without a message.
- `The app hit an unexpected error.`: A panic without a message.
- `The Rust app did not start`: iOS: `#[uxide::main]` does not call `uxide::launch`.
- ``The new code has no `uxide_main`. Is `#[uxide::main]` missing?``: iOS with `--hot`: the function with `#[uxide::main]` was removed.
- `Could not load the new code:`: iOS with `--hot`: stop the command and start it again.
- `` uxide: a `List` with `columns` has no `on_swipe` and no `on_move` ``: In the terminal. The two handlers are ignored; leave out `columns` to use them.

- `` The package `…` of this app does not fit it: … ``: The app and the package it carries come from different builds. Build it again with `uxide`.
- `` `…` cannot cross the boundary yet ``: A patchable component uses something that works only in the native part. Move it into a `#[component(native)]`.
- `a value cannot go to the other part of the app: …`: A mistake in Uxide. Please [report it](https://github.com/k18k/uxide/issues).
- `both sides have the same shape, but …`: A property of a patchable component could be written and not read again. A type with an `impl Uxv` of its own has to read what it writes.
- `property … is no value`, `property … is no signal`, `property … is no callback`: A mistake in Uxide. Please [report it](https://github.com/k18k/uxide/issues).

## The running app: in place of an element

A text like these stands on the screen where the element should be.

- `` `Tabs` must be the root element of the app ``: Put nothing around `Tabs`, or a whole layout with an `if` at the top.
- `` `Tab` belongs directly inside `Tabs` ``: A `Tab` stands in another element.
- `` `…` has no iOS implementation ``: A `Native` element without `.swift(…)`.
- `` `…` has no Android implementation ``: A `Native` element without `.kotlin(…)`.
- `` `…` has no web implementation ``: A `Native` element without `.js(…)`.
- ``iOS has no class `…`: put it in ios/ and mark it @objc(…)``: The name in `.swift(…)` and the one in `@objc(…)` have to be the same.
- `` `…` must be a UIView subclass ``: The class in Swift is something else.
- ``there is no Kotlin class `…`. Its file belongs in the android folder.``: The name in `.kotlin(…)` has the package in it, as in the first line of the file.
- ``Uxide: could not create `…`: …``: The class needs a constructor that takes a `Context`.
- `` `…` is not a valid element name ``: For `.js(…)`: small letters and at least one `-`, like `my-chart`.
- `` `…` has no Linux implementation ``: A `Native` element has Swift, Kotlin and JavaScript, but no GTK. Say so at its component with [`#[component(not(gtk))]`](../guide/targets.md).
- `` `…` has no Windows implementation ``: The same for Windows. Say so at its component with [`#[component(not(windows))]`](../guide/targets.md).
- `` `…` made something that is no `UIElement` ``: The function of a `#[component(windows)]` gave back an object that WinUI cannot place. Return a control, such as a `Button`.
- `The text could not be copied: …`: Another program on Windows had the clipboard open. Try again.
- `Windows cannot share this: …`: The share sheet did not open. It needs a window of the app in front.
- `The dialog for files cannot be opened: …`: Windows says why. It asks for files in a dialog of its own.
- `The notification could not be shown: …`: Windows says why. Notifications may be switched off for the app or for everything.
- `A secret could not be …: …`: Windows did not encrypt or decrypt it, or the folder for the app's data cannot be written. Secrets belong to one user on one computer, and cannot be read from a copy elsewhere.
- `The photo could not be kept: …`: The disk is full, or the folder for the cache cannot be written.
- `The sound cannot be played: …`: GStreamer or its plugin for this kind of file is not on the computer. It says which. On Windows the file is missing, or Windows cannot play its kind.
- ``` `uxide test` does not run apps for … yet: `cargo test` runs the same tests without a window ```, also with the name of the platform, ``` `uxide test` does not run apps for Linux yet: `cargo test` runs the same tests without a window ``` or ``` `uxide test` does not run apps for Windows yet: `cargo test` runs the same tests without a window ```: This is so for [Linux](../guide/gtk.md#what-is-missing-on-linux) and [Windows](../guide/windows.md#what-is-missing-on-windows).
- `` `…` is not there yet in apps for Linux, see https://github.com/k18k/uxide/issues/140 ``: The terminal says it once for each [module without code for Linux](../guide/gtk.md#what-is-missing-on-linux).
- `` `…` is not there yet in apps for Windows, see https://github.com/k18k/uxide/issues/139 ``: The backend for Windows [does not have it](../guide/windows.md). It stands in the place of an element, in the dialog or in the terminal.
- ``This app needs the Windows App Runtime, which is not on this computer: `winget install …`, or https://aka.ms/windowsappsdk. (…)``: Windows says the reason in the brackets. A released app offers to install it.
- `there is no secure connection to this server`: Neither of the two ways of Windows to talk to a server gets one. The certificate may be wrong, or the server wants something that this Windows does not have.
- `WinUI does not start: …`: The Windows App Runtime is there, and something in it fails.
- `Windows refused something: …`: A mistake in Uxide: [tell us](https://github.com/k18k/uxide/issues).
- ``the app did not use `…` when it was built: stop `uxide run` and start it again``: The element is new since `uxide run` was started, and its native half is not in the app yet.

## The running app: native code

From [modules of your own](../guide/modules.md) and from those of Uxide, in the dialog or in the `Err` of a call:

- ``the app did not use this when it was built: stop `uxide run` and start it again``: The same as above, for a function.
- ``no Swift class is marked `@objc(…)` and based on NSObject. Its file belongs in the ios folder.``: The name of the trait and the name in `@objc(…)` have to be the same.
- `` the Swift class has no `@objc func …(_ call: UxideCall)` ``: The function is missing, or has no `@objc`.
- ``there is no Kotlin class `…`. Its file belongs in the android folder.``: Its package is `modules`, unless the attribute names another.
- `` the Kotlin class `…` has no `fun …(call: Call)` ``: The function is missing or takes something else.
- `there is no uxide.modules.…`: No script in `web/` has set it, or it failed before that. The console of the browser says more.
- `uxide.modules.… has no function …`: The name differs from the one in Rust.
- `add … under [ios.info] in uxide.toml`: iOS ends an app that asks without giving a reason. Write the text that the user should read, as in `NSCameraUsageDescription = "Scan receipts"`.
- `say why the app wants it, with … under [ios.info] in uxide.toml`: The same, from `Permission`.
- `say why the app wants the location, with NSLocationWhenInUseUsageDescription under [ios.info] in uxide.toml`: The same, from `Location`.

## The running app: answers with an error

These arrive as the `Err` of a `Result` or in `Load::Failed`, for your app to show.

Requests:

- `The server answered …`: The status is not from 200 to 299. For a [procedure](../guide/server.md), the message of the server comes instead if it sent one.
- `The server refused this`: From a procedure with an error of its own, which has no `Display`, where only a text is shown, or in an app that does not know this error yet.
- `Something went wrong on the server`: A procedure has panicked or returned an error with `?`. The log of the server says which one.
- `The server took too long`, `This is too large: at most … bytes`, `Too many streams are open`, `The server has too many streams open`: The [limits](../guide/server.md#limits) of the server.
- ``… is not encrypted, and a release build sends nothing there: use https, or `http::allow_unencrypted` ``: `http::set_base_url` has an address with `http://`.
- `Unexpected answer: …`: The JSON does not fit the type. What is wrong follows, such as `title is missing`.
- `Could not reach the server`: There is no network, or in a browser the server does not allow requests from this page (CORS).
- `Not a valid address: …`: The address of the request is wrong. A path like `/posts` needs `http::set_base_url`.
- `This browser cannot make requests`: The browser refused to start a request.
- `Loading ended without a result`: The async code of a `query_async` was dropped before its end.
- `The connection was lost`: A download or an upload was interrupted.
- `The file is not there any more`: The system has deleted the file to upload. Let the user choose it again.
- `… is missing`, `… is not of the type …` and others, with status 422: From the server: an argument of a procedure breaks a [rule](../guide/server.md#the-input-is-checked).
- `The body has to be an object with the arguments`: The request was not made by the app.
- `There is no /rpc/…`: The server has no such procedure. It is older or newer than the app.
- `The body is not JSON: …`, `The body has to be application/json`, `Every call is a POST to /rpc/ and the name of a procedure`: The request was not made by the app.

Files, dates and the database:

- `…: status …`: `read_asset`: the file is not in the folder of `assets`, or the web server does not find it.
- `Could not read …: …`: `PickedFile::read`: the file is gone.
- `` `…` is not a date like 2026-12-25 or a time like 08:30 ``: Parsing a `Date` or a `Time`.
- `the columns are different: …`: `rows.read()` has another number of columns or other types than the `SELECT`.
- `There is no database here`: `Database::migrate` in a browser, which has none.
- `` `…` is from a newer version of the app ``: The database had more changes than the list of `migrate`. Never remove any from the list.
- `` `…` is not a file name ``: The name of a database has no `/`.
- ``the key of `…` is not on this device any more, so the file cannot be read``: `Database::encrypted`: `is_lost()` tells of it. Ask the user, then `delete()`.
- `` `…` cannot be read with its key: it is damaged, or was made with another key ``: The same.
- `` `…` is there already, so `…` was not moved into it ``: `encrypt_from` found an encrypted file. Decide which one to keep.
- `` `…` is open: encrypt it before the first call of `Database` for it ``: Call `encrypt_from` at the start of the app.
- `the copy is not complete, so the database stays as it was`: `encrypt_from` has changed nothing. Try again.
- `a browser keeps secrets only for pages with HTTPS`: `Secrets` works on `https://` and on `localhost`.
- `no fingerprint or face is set up`: Android, `GuardedSecrets`: the user has to set one up in the settings.
- `Face ID or Touch ID is not set up`: The same on iOS.

Camera, microphone, location, codes:

- `The app may not use the camera`: The user said no. Offer `open_app_settings()`.
- `The app may not use the microphone`: The same.
- `The app may not see the location`: The same.
- `This page cannot use the microphone`: Only pages with `https://`, and `localhost`, can.
- `The location is switched off`: For the whole device, in its settings.
- `The location is not known`: Without a sky or a network it takes longer. Try again.
- `This page cannot see the location`: Only pages with `https://`, and `localhost`, can.
- `This device has no camera`: As in the iOS simulator.
- `This browser cannot read codes`: Give `Scanner` an `.or(…)`, such as a field to type the code.
- `` there is no kind of code called `…` ``: The names for `scan_only` are in [Scanning codes](../guide/media.md#scanning-codes).
- `The camera does not answer: …`: Another app may be using it.
- `The microphone does not answer`: The same.
- `A recording is running already`: Stop it first.
- `Nothing is being recorded`: It has ended before.
- `The recording has ended already`: `stop` was called twice.
- `The recording was too short`: Android: it was stopped before anything was recorded.

Lottie:

- `there is no such file in the app`: `asset("…")` names a file that is not in the folder of `assets`.
- `this is not an address`: The `source` is empty or wrong.
- `it is not a Lottie file`: The file is something else.
- `there is no animation in the file`: The `.lottie` file has none in it.
- `the file is not complete`: Load it or export it again.
- `it needs the picture …, which is not in the file. Export it with its pictures inside, or as .lottie`: The JSON names a picture beside it.

Signing in and messages:

- `The sign-in was cancelled`: The user closed the page. Say nothing about it.
- `The answer does not belong to this sign-in`: Another page or an old answer came back. Start again.
- `The provider sent no code`: The provider does not use the way with a code. Look at its settings for your app.
- `The provider answered …`: It refused to give tokens. Often the address in `.redirect(…)` or the id is not the one it knows.
- `There is no browser on this device`: Android.
- `The page could not be opened`: iOS.
- `Signing in needs a page with https`: Or `localhost`.
- ``The browser did not open the window for signing in: call `sign_in` when something is tapped``: Browsers open windows only for a tap, before the first `await`.
- `the user does not allow notifications`: Offer `open_app_settings()`.
- ``the app has no google-services.json: name the file of your Firebase project with `google_services` under [android] in uxide.toml``: See [Messages from a server](../guide/push.md#android).
- `Firebase gives no token: …`: The device has no Google Play services, or no network.
- ``the app has no key for messages: put the public one into `push_key` under [web] in uxide.toml``: See [Messages from a server](../guide/push.md#web).
- `this browser takes no messages here. On an iPhone it does once the app is on the home screen`: Or the page has no HTTPS.

Databases:

- `` only a struct with named fields can be a row of `…` ``: `Sql::insert` takes the names of the columns from the fields, which a tuple or a number does not have.
- `` this cannot be a row of `…`: … ``: it says what is wrong.

## Tests

Of a `Driver`, in a module with `#[uxide::tests]`. The place in your test stands before the message, and what is on the screen after it: `…: …. On the screen: …`.

- `nothing to tap is called "…"`: No button, row or tab has this text or `label`. Also `nothing to touch is called "…"` and `nothing to press is called "…"`.
- `nothing to touch is called "…"`: The same on a device.
- `nothing to press is called "…"`: The same for `long_press`.
- `no field is called "…"`: No `TextInput` has this `placeholder` or `label`.
- `nothing offers "…"`: No open menu, `Select` or other control has this entry.
- `nothing is called "…"`: For `size`.
- `there is no screen to go back to`: `back` on the first screen.
- `"…" does not appear`: `see` has waited five seconds.
- `"…" does not go away`: The same for `see_no`.
- `the app does not ask for …`: `respond` found no request to this address. It has to be the whole address.
- `` the function with `#[uxide::main]` calls `uxide::launch` ``: It does not, or not at once.
- `the test waits for something that never happens`: An `await` in the test has no end.
- `the app has shown an error: …`: A handler has panicked during the test. The message of the panic follows.
- ``…: lost the connection to `uxide test`: …``: The command was stopped while the test ran.
