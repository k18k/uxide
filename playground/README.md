# The playground

A page to change an example of Uxide and see it run, without installing anything. The server compiles the code to WebAssembly, and the app runs in the visitor's browser. It uses only the standard library.

On your own computer:

```bash
cd playground && cargo run --release
```

The first start compiles Uxide and its command from this repository, which takes a minute or two. After that an app takes 2 to 3 seconds on a new Mac.

A link made with *Copy link* holds the code itself, after the `#`. The server stores no accounts and no projects.

## On a server

```bash
docker build -f playground/Dockerfile -t uxide-playground .
```

```bash
docker run -d --restart=always -p 8080:8080 --memory 3g --cpus 2 --pids-limit 512 --cap-drop ALL --security-opt no-new-privileges uxide-playground
```

Put it behind a proxy that brings HTTPS, on **a domain where nothing else runs**, and set `-e BEHIND_PROXY=true` so that the limit counts visitors and not the proxy. Only then: without a proxy anybody could write that header.

| Variable | Default | |
|---|---|---|
| `PORT`, `HOST` | `8080`, `127.0.0.1` | Where it listens |
| `PLAYGROUND_BUILDERS` | 2 | Apps compiled at the same time. The image has two ready; more are prepared at the start |
| `PLAYGROUND_DIR` | `target/playground` | The projects it compiles in, and the built apps |
| `BEHIND_PROXY` | `false` | Believe the last address in `X-Forwarded-For` |
| `UXIDE` | the one of this repository | Another `uxide` command, 0.2 or newer |

## Code of strangers

It is compiled on the server and runs in browsers. What keeps that safe:

- **Compiling runs no code of the visitor.** One file is all they can write: no build script, no macro crate of their own, no dependency. A loop in a `const` is stopped after 40 seconds.
- **It can read files while compiling**, with `include_str!`. So there must be nothing secret in the container: do not mount anything into it and do not give it keys. The compiler gets an environment with six variables.
- **The app runs in a frame with an origin of its own**, also when its address is opened alone (`Content-Security-Policy: sandbox`). It has no access to the page around it or to cookies. `storage` keeps nothing there for the same reason.
- **Limits:** 64 KB of code, 12 builds a minute for each address, 10 people in the queue, the last 400 apps. Memory and processors are limited by the container.

An app can still show anything, such as a false sign-in form. That is why the domain should be one that nobody trusts with a password.

## Changing it

`src/page.html` is the page, `examples/` has the apps in its menu. The cheat sheet comes from the [quick reference](../docs/src/reference/quick.md) of the documentation, and the examples in it from `src/sheet.rs`. `uxide-playground check` builds them all.
