# Releasing

For maintainers. The three crates share one version and are released together.

A version on crates.io is permanent: it can be yanked, but not replaced or deleted at will.

## Prepare

1. Set the version in two places: `[workspace.package]` in `Cargo.toml`, and the `uxide-macros` dependency (`=x.y.z`) in `crates/uxide/Cargo.toml`. Run `cargo check` to update `Cargo.lock`.
2. In `CHANGELOG.md`, replace "unreleased" with the date.
3. First release only: in `README.md` and `docs/src/start.md`, replace the `cargo install --git …` command with `cargo install uxide-cli`.
4. Run the checks, commit, push, and wait for CI to pass:

   ```bash
   scripts/check.sh
   ```

5. Package everything without uploading. This also compiles each crate from its package:

   ```bash
   cargo publish --dry-run --locked -p uxide-macros -p uxide -p uxide-cli
   ```

   Cargo can reuse an older package of the same version, and then it misses your latest changes ("unresolved import"). A fresh folder avoids that, here and when you publish: put `CARGO_TARGET_DIR="$(mktemp -d)"` in front of the command.

6. Try a new app on iOS, Android and the web. CI covers only its tests and its web build.

## Publish

Log in once per computer with a token from [crates.io/settings/tokens](https://crates.io/settings/tokens):

```bash
cargo login
```

Cargo uploads the crates in the order they depend on each other (this needs Rust 1.90 or newer):

```bash
cargo publish --locked -p uxide-macros -p uxide -p uxide-cli
```

## Afterwards

1. Tag the commit and push the tag, with the version you released:

   ```bash
   git tag v0.1.0 && git push origin v0.1.0
   ```

2. Create a GitHub release from the tag, with the text from `CHANGELOG.md`.
3. Install the published command and create an app with it, outside this repository:

   ```bash
   cargo install uxide-cli && uxide new my-app
   ```

4. Check that [docs.rs/uxide](https://docs.rs/uxide) built the documentation.
