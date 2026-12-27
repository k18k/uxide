# An interpreter on a phone

Steps 1 and 2 of [the plan for updates past the stores](https://github.com/k18k/uxide/issues/117). An experiment on a branch of its own: nothing here is a part of Uxide.

## How fast is `wasmi` on this phone?

`app` runs the same Rust code natively and as WebAssembly in `wasmi`, and shows both times. It takes about 15 seconds. The app is always built optimized.

```bash
cd experiments/interpreter/guest && cargo build --release --target wasm32-unknown-unknown
```

An Android phone, connected with a cable and with USB debugging on:

```bash
cd experiments/interpreter/app && cargo run --manifest-path ../../../Cargo.toml -p uxide-cli -- run android
```

An iPhone: build the project once for the simulator with `run ios` in place of `run android`, then open it in Xcode, choose your team and your phone, and press the run button, as in [the tutorial](https://k18k.github.io/uxide/tutorial/7-phone.html).

Start it from the home screen without the cable for the numbers that count: a debugger makes an app slower.

## What is left after a panic?

`rollback` is an app with three mistakes: a panic in a handler, inside of `update`, and in an effect. `rollback-host` runs it in `wasmi`, on a computer, and compares carrying on with going back to a copy of the memory from before the event.

```bash
cd experiments/interpreter/rollback && RUSTFLAGS="-C link-arg=--export=__stack_pointer" cargo build --release --target wasm32-wasip1
cd ../rollback-host && cargo run --release -- ../rollback/target/wasm32-wasip1/release/rollback.wasm
```

## What can a package use?

`probe` tries files, clocks, panics and threads; `probe-host` runs it in `wasmi` and shares one folder with it.

```bash
cd experiments/interpreter/probe && cargo build --release --target wasm32-wasip1
cd ../probe-host && mkdir -p data && cargo run --release -- ../probe/target/wasm32-wasip1/release/probe.wasm data
```

## An app as a package

`boundary` is the first piece of the real thing (steps 3 and 4 of the plan). `package` takes an app apart into data, `base` runs it in `wasmi` and builds real elements from that data, and `protocol` is what crosses between them. The backend under the base is `Headless`, unchanged. Uxide itself has only got a hidden module, `uxide::boundary`, with what the two halves need of its inside.

```bash
rustup target add wasm32-wasip1
cd experiments/interpreter/boundary && cargo test -p base
```

The most important tests run the same code twice, compiled into the test and from a package, and compare after each step what a person or the phone can notice: texts, buttons, pictures, lists, screens, sheets, dialogs, requests, calls of modules, the focus, and how often each text was written.

- `tests/tour.rs`: the screens of `examples/tour`, unchanged, under native tabs and title bars.
- `tests/same.rs`: a small app, and in `app/src/more.rs` what the tour does not use.
- `tests/drawn.rs`: `Canvas`, gradients, `cover`, menus, columns, routes, the theme and the language.
- `tests/shared.rs`: what one part of the app learns and the others have to know, see below.
- `tests/parts.rs`: two packages and native components in one app, see below.

Every element and every property crosses. `every_property` in `package/src/describe.rs` stops compiling when an element gets a property that is not sent. It cannot check `Frame`, which has private fields.

The package draws a `Canvas` for the size that the base tells it. It knows the theme, the language, the address and `app_info` of the app, and `go` opens a route of the native part.

A package has a copy of Uxide with a memory of its own, so what one part of the app learns has to be told to the others. `uxide::boundary::News` does that, in every direction: the address and the headers of `http`, the file of `load_flags`, `invalidate` and `clear_cache`, answers about permissions, and the words and languages. A package that starts later hears what is known by then.

What the phone has only once is put together in `base/src/merge.rs`: who keeps the screen or the splash screen on, how the phone is turned, the shortcuts, and who hears a key. A package that is replaced takes back what it wanted.

The app itself knows what lies over what, so `on_return`, `on_screen` and shortcuts in a package also follow screens that the package has not opened.

The backend may build a view long after the package has described it, such as in a tab that nobody has opened. Changes until then are kept (`Base::later`).

This does not work yet:

- `Native` with a closure in Rust for each platform, written straight into a patchable component. It crosses by its name only, and a phone shows "`StepSlider` has no iOS implementation" in its place. In a component of its own with `#[component(native)]` it works, as the slider of the tour does. `Native` with names of classes in Swift and Kotlin crosses either way.
- `use_context` in a package finds only what the package has provided, and `global_signal` is one for each part. A signal in a property works.
- The same query in two parts of an app makes two requests, and `set_query_data` changes only the answer of its own part. `invalidate` reaches all.
- `on_crash_report` belongs into the native part.
- A package can only use modules that are in the app already, and that includes menus.

`Tabs`, `Tab`, `Stack` and `routes` stay native on purpose, so that there is one place that knows where the user is. A component can still push screens, open sheets and change the title bar.

## On real views

`phone` is an app that carries both packages. The same steps, with real touches and the keyboard, go through the screens compiled in and through those from a package, and leave a picture of each step:

```bash
cd experiments/interpreter/boundary/phone && uxide test ios
python3 compare.py ../target/uxide/phone-test/screenshots/ios
```

The same with `android`. On 2026-12-27, in an iPhone simulator with iOS 27.3 and an emulator with Android 17, all steps passed on both. Below the status bar 36 of 37 pictures on iOS and 34 on Android were the same in every pixel. With the settings of a release build all steps pass, too, and the app from `uxide build android` shows its package in the emulator. In the one for an iPhone the components are still registered (`__init_offsets` has all seven); it was not started, since that needs a phone. The others:

- iOS: a menu, by 1 of 255.
- Android: what moves by itself, which is a spinner and a scroll bar that fades out.

## Single components in packages

`shop` is an app in one crate. Two of its components can be patched, each on its own, and one is always native:

```rust
use patch::component;

#[component(patchable = "offer")]
fn Offer(name: String, price: Price, count: Signal<u32>, on_buy: Rc<dyn Fn(u32)>) -> impl IntoView { … }

#[component(native)]
fn Stars(name: String, value: Signal<f64>, on_rate: Rc<dyn Fn(f64, String)>) -> impl IntoView { … }
```

They are used like any other component. The source is compiled into the app, and once more for each package, with `UXIDE_PACKAGE=offer`. Until `install("offer", …)` the app shows what was compiled into it. `#[component(patchable)]` alone means the package `main`.

- Values that serde can write, signals of them, and closures without an answer cross in both directions. Anything else is an error of the compiler at that property.
- `Offer` uses `Stars` from its package, and gets the real native one, with the signal and the closure of the package.
- A package tells which components it has and which native ones it needs, with their properties and the fields of every type in them. One that does not fit the app is refused before anything of it runs, with both versions in the message, and the app goes on with what it had. Without this check a field more would be read as garbage.
- A patch of one replaces that one. The other package and the native code stay as they are.
- `Base::swap` puts a new version in place while the app runs, as a hot reload would. The component keeps what the native code gave it and loses its own state.

Limits of the check: a type that reads itself from a text and accepts only a certain one, such as a color of its own, hides what follows it in the same struct (common dates, times, addresses and UUIDs are tried). Two patchable or native components cannot have the same name. The app finds its components through code that runs before `main`.

What a package costs:

```bash
cd experiments/interpreter/boundary && UXIDE_PACKAGE=offer cargo build --release -p shop --target wasm32-wasip1
cargo run --release -p base --example cost -- target/wasm32-wasip1/release/shop.wasm
```

## The package as machine code

`wasm2c` from [WABT](https://github.com/WebAssembly/wabt) 1.0.42 translates a package to C. It has to be built from its source: the program for a Mac needs OpenSSL from Homebrew, and the one for WASI stopped with an error on this package.

```bash
cd experiments/interpreter/guest && cargo build --release --target wasm32-wasip1
cd ../translated && wasm2c ../guest/target/wasm32-wasip1/release/guest.wasm -o guest.c -n guest
RUNTIME=path/to/wabt/share/wabt/wasm2c; HEADERS=path/to/wabt/include
clang -O2 -DWASM_RT_USE_MMAP=0 -I$HEADERS -I$RUNTIME -I. bench.c guest.c $RUNTIME/wasm-rt-impl.c $RUNTIME/wasm-rt-mem-impl.c -lm -o bench && ./bench
cargo run --release --manifest-path interpreted/Cargo.toml -- ../guest/target/wasm32-wasip1/release/guest.wasm
```
