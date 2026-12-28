# uxide-cli

The `uxide` command: create, run and build [Uxide](https://github.com/k18k/uxide) apps for iOS, Android, the web, macOS and Linux, without maintaining an Xcode or Gradle project.

```bash
cargo install uxide-cli
```

```bash
uxide new my-app
```

Then, inside `my-app`:

```bash
uxide run web --watch
```

`uxide --help` lists every command. The web needs nothing but Rust; iOS needs a Mac with Xcode; Android needs Android Studio with the NDK. The [documentation](https://k18k.github.io/uxide/) explains the rest.

## License

MIT or Apache-2.0, at your option.
