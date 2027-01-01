# The playground

A page to change an example of Uxide and see it run, without installing anything. The server compiles the code to WebAssembly, and the app runs in the visitor's browser: when *Run* or Ctrl+S is pressed, and 5 seconds after the last change. Before that, `uxide fmt` lays the code out.

It runs at **[playground.uxide.dev](https://playground.uxide.dev/)**.

The editor is [Monaco](https://github.com/microsoft/monaco-editor), the one of VS Code, with suggestions, hints and mistakes from rust-analyzer. The server itself uses only the standard library.

On your own computer:

```bash
cd playground && cargo run --release
```

The first start compiles Uxide and its command from this repository, which takes a minute or two, and downloads Monaco (15 MB, checked against a fixed checksum). Visitors get it from the playground and not from a CDN. Phones, and a playground that could not download it, have a plain field with the same colors.

Suggestions need `rustup component add rust-analyzer rust-src`. Without it the playground uses the rust-analyzer of the VS Code extension, if you have that, or none. After that an app takes 2 to 3 seconds on a new Mac.

A link made with *Copy link* holds the code itself, after the `#`. The server stores no accounts and no projects.

## On a server

```bash
docker build -f playground/Dockerfile -t uxide-playground .
```

```bash
docker run -d --restart=always -p 8080:8080 --memory 4g --cpus 2 --pids-limit 512 --cap-drop ALL --security-opt no-new-privileges uxide-playground
```

One rust-analyzer answers all visitors. It takes 0.8 to 1.6 GB. On a server with 4 GB in all, or beside other services, use [`compose.yaml`](compose.yaml): one app is compiled at a time, and the container has no way to the internet. The proxy sends the domain to `172.31.77.2:8080`, and has to wait up to 90 seconds for an answer. The workflow *Playground image*, started by hand, builds the image that it names.

A server without a public address takes [`compose.tunnel.yaml`](compose.tunnel.yaml) too, which adds a [tunnel of Cloudflare](https://developers.cloudflare.com/tunnel/) to `http://172.31.77.2:8080`. Its token is `TUNNEL_TOKEN` in a `.env` file beside it, and only the tunnel has it:

```bash
docker compose -f compose.yaml -f compose.tunnel.yaml up -d
```

Put it behind a proxy that brings HTTPS, on **a domain where nothing else runs**, and set `-e BEHIND_PROXY=true` so that the limit counts visitors and not the proxy. Only then: without a proxy anybody could write that header.

| Variable | Default | |
|---|---|---|
| `PORT`, `HOST` | `8080`, `127.0.0.1` | Where it listens |
| `PLAYGROUND_BUILDERS` | 2 | Apps compiled at the same time. The image has two ready; more are prepared at the start |
| `PLAYGROUND_DIR` | `target/playground` | The projects it compiles in, and the built apps |
| `BEHIND_PROXY` | `false` | Believe the last address in `X-Forwarded-For` |
| `UXIDE` | the one of this repository | Another `uxide` command, 0.2 or newer |
| `RUST_ANALYZER` | the one of rustup or VS Code | Another `rust-analyzer` command. Empty for none: the editor then has no suggestions, and the server needs about a gigabyte less. Such a server builds the image with `--build-arg RUST_ANALYZER=` |

## Code of strangers

It is compiled on the server and runs in browsers. What keeps that safe:

- **Compiling runs no code of the visitor.** One file is all they can write: no build script, no macro crate of their own, no dependency. A loop in a `const` is stopped after 40 seconds. rust-analyzer only reads the code, and starts again if an answer takes more than 5 seconds.
- **No `unsafe`, and no `wasm_bindgen`.** After the compiler, wasm-bindgen runs on the server and does what the module tells it: sections and exports that only `unsafe` code or its own macro can write, with names of files that it then writes. So the project forbids `unsafe_code`, which no attribute in the code can allow again, and code that names `wasm_bindgen` is not built. `uxide-playground check` tries six ways around it, also when the image is built.
- **It can read files while compiling**, with `include_str!`. So there must be nothing secret in the container: do not mount anything into it and do not give it keys. The compiler gets an environment with six variables.
- **The app runs in a frame with an origin of its own**, also when its address is opened alone (`Content-Security-Policy: sandbox`). It has no access to the page around it or to cookies. `storage` keeps nothing there for the same reason.
- **Limits:** 64 KB of code, 24 builds and 600 questions to rust-analyzer a minute for each address, 10 people in the queue, the last 400 apps. Memory and processors are limited by the container.

An app can still show anything, such as a false sign-in form. That is why the domain should be one that nobody trusts with a password: on uxide.dev, where ours runs, nobody signs in anywhere. It [updates itself](../hosting/README.md) after each release.

## Changing it

`src/page.html` is the page, `examples/` has the apps in its menu. The cheat sheet comes from the [quick reference](../docs/src/reference/quick.md) of the documentation, and the examples in it from `src/sheet.rs`. `uxide-playground check` builds them all, and asks rust-analyzer a question. A new version of Monaco is two lines in `src/monaco.rs`.
