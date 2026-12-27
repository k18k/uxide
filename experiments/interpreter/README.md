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
- `tests/parts.rs`: two packages in one native app, see below.

What a component cannot do yet ends the package with a message that names it: `Canvas`, a `Gradient`, `cover`, and an `element_ref` given to a module. Three things do not work:

- `Native` with a closure in Rust for each platform, as the slider of the tour has it. It crosses by its name only. A phone shows "`StepSlider` has no iOS implementation" in its place. `Native` with names of classes in Swift and Kotlin crosses.
- A menu on an element.
- `global_signal`, context and the query cache are not shared with native code.

`Tabs`, `Tab`, `Stack` and `routes` stay native on purpose, so that there is one place that knows where the user is. A component can still push screens, open sheets and change the title bar.

## On real views

`phone` is an app that carries both packages. The same steps, with real touches and the keyboard, go through the screens compiled in and through those from a package, and leave a picture of each step:

```bash
cd experiments/interpreter/boundary/phone && uxide test ios
python3 compare.py ../target/uxide/phone-test/screenshots/ios
```

The same with `android`. On 2026-12-27, in an iPhone simulator with iOS 27.3 and an emulator with Android 17, all steps passed on both. Of 26 pictures these differ:

- The slider of the tour, see above: two pictures.
- What moves by itself: a spinner on both, and on Android a scroll bar that fades out (three pictures).
- The edge of an icon in a title bar on iOS, by 1 of 255.

All others are the same in every pixel below the status bar.

## Single components in packages

`base/tests/parts.rs` has the other shape: a native app in which only some components are patchable. `offer` and `cart` are a package each, with a memory of its own, and a native component mounts them among its own elements. They get values, signals that both sides can change, and closures.

- A patch of one replaces that one. The other package and the native code stay as they are.
- `Base::swap` puts a new version in place while the app runs, as a hot reload would. The component keeps what the native code gave it and loses its own state.

What a package costs:

```bash
cd experiments/interpreter/boundary && cargo build --release -p offer --target wasm32-wasip1
cargo run --release -p base --example cost -- target/wasm32-wasip1/release/offer.wasm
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
