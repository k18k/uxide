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
