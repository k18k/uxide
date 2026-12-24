# kovar-cli

The `kovar` command: create, run and build [Kovar](https://github.com/k18k/kovar-rust-native) apps for iOS, Android and the web, without maintaining an Xcode or Gradle project.

```bash
cargo install kovar-cli
```

```bash
kovar new my-app
```

Then, inside `my-app`:

```bash
kovar run web --watch
```

`kovar --help` lists every command. The web needs nothing but Rust; iOS needs a Mac with Xcode; Android needs Android Studio with the NDK. The [project README](https://github.com/k18k/kovar-rust-native#readme) explains the rest.

## License

MIT or Apache-2.0, at your option.
