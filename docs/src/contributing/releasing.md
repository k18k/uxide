# Releasing

This page has the steps for maintainers to release a new version of Uxide. The three crates share one version and are released together.

A version on crates.io is permanent: it can be yanked, but not replaced or deleted at will.

GitHub publishes the crates when a version tag is pushed. crates.io trusts the workflow `release.yml` of this repository ([Trusted Publishing](https://crates.io/docs/trusted-publishing)), so no token is stored anywhere.

## Prepare

1. Set the version in two places: `[workspace.package]` in `Cargo.toml`, and the `uxide-macros` dependency (`=x.y.z`) next to it. Run `cargo check` to update `Cargo.lock`. `README.md` ("Version 0.9") and the first lines of `ROADMAP.md` name the version too, and so do `website/index.html` and `website/llms.txt`: `scripts/website.py` fails until they say the new one. The code in the steps of the website is for the released version, so change there what this version has changed.
2. In `CHANGELOG.md`, date the entry: `## 0.3.0 (2027-01-31)`. The release fails without it, and its text becomes the GitHub release.
   If a name has changed that apps use, add it to `RENAMED` in `crates/uxide-cli/src/upgrade.rs`, with this version: `uxide upgrade` writes the new one into their code.
3. In the documentation, what is new says "Since the next version", or "since" inside of a sentence. Write the number there, such as `0.3` for 0.3.0, or `0.3.1`. `index.md` explains these words and keeps them:

   ```bash
   grep -rli "since the next version" docs/src docs/support.toml --include='*.md' --include='*.toml' --exclude=releasing.md --exclude=index.md | xargs perl -pi -e 's/(S|s)ince the next version/$1ince 0.3/g'
   ```

   In `docs/support.toml` a new row says `since = "next"`: write the number there too. Then run `python3 scripts/support.py`, which makes the page of `docs/support.toml` again.

   Read `git diff` after it. While you work on the next version, write exactly these words beside everything new, so that this step finds it.
4. Read `docs/support.toml` beside the entry in `CHANGELOG.md`: everything new has a row, and what was missing before and is there now says so. Write `device` for what somebody has tried on a real phone or computer since the last version, with the version and the date in its note. CI finds a missing element or module, but not a state that is no longer true.
5. Run the checks, commit, push, and wait for CI to pass:

   ```bash
   scripts/check.sh
   ```

6. Start the slow checks on GitHub and wait for them. They also run every Monday:

   ```bash
   gh workflow run weekly.yml
   ```

   What needs a Mac runs on yours, because one of GitHub is hard to get:

   ```bash
   scripts/ios-release.sh
   ```

   GitHub tried macOS 26 too, and a window there differs from one on a newer macOS at the first start of an app. If you have such a Mac, run `scripts/mac.sh` on it.

7. Try a new app on iOS, Android and the web. CI covers only its tests and its web build.

## Publish

1. Tag the commit and push the tag, with the version you release:

   ```bash
   git tag v0.3.0 && git push origin v0.3.0
   ```

2. The [Release workflow](https://github.com/k18k/uxide/actions/workflows/release.yml) compares the tag, the version and the changelog, runs the tests and builds the packages. Then it waits. Look at the result and approve the `release` environment.
3. It publishes the crates and creates the GitHub release. Neither the tag nor the release can be changed afterwards.

If publishing stops halfway, run the failed jobs again: crates that are already on crates.io are skipped.

## Afterwards

1. Install the published command and create an app with it, outside this repository:

   ```bash
   cargo install uxide-cli && uxide new my-app
   ```

2. Check that [docs.rs/uxide](https://docs.rs/uxide) built the documentation.
3. Open [the playground](https://playground.uxide.dev/) some minutes after the workflow. It takes the new version [by itself](https://github.com/k18k/uxide/blob/main/hosting/README.md).

## uxpdf

`uxpdf` and `uxpdf-macros` have versions of their own, and the same workflow publishes them. Set the version in `crates/uxpdf/Cargo.toml`, add a dated entry to `crates/uxpdf/CHANGELOG.md`, run the checks and push. If `uxpdf-macros` has changed, give it a new version too, and set it in the dependency of `uxpdf`. Then push a tag that ends in `-uxpdf`, and approve the `release` environment as above:

```bash
git tag v0.1.1-uxpdf && git push origin v0.1.1-uxpdf
```

## uxv

`uxide` and `uxpdf` take uxv from crates.io. If it has changed since its last version, publish it first, and raise the version that their `Cargo.toml` asks for. A test fails until new projects take it too: `UXV` in `crates/uxide-cli/src/new.rs` and `crates/uxpdf/src/main.rs`. `docs/src/guide/patches.md` names it as well.

The same with `uxv` and `uxv-macros`, `crates/uxv/CHANGELOG.md` and a tag that ends in `-uxv`.

## The first release of a crate

crates.io can trust a workflow only for a crate that exists, so a new crate is published once by hand.

1. [Prepare](#prepare) the release.
2. Log in with a short-lived token from [crates.io/settings/tokens](https://crates.io/settings/tokens):

   ```bash
   cargo login
   ```

3. Package everything without uploading, then publish. Cargo uploads the crates in the order they depend on each other (this needs Rust 1.90 or newer):

   ```bash
   CARGO_TARGET_DIR="$(mktemp -d)" cargo publish --dry-run --locked -p uxide-macros -p uxide -p uxide-cli
   ```

   ```bash
   CARGO_TARGET_DIR="$(mktemp -d)" cargo publish --locked -p uxide-macros -p uxide -p uxide-cli
   ```

   The fresh folder matters: Cargo can reuse an older package of the same version and then miss your latest changes.

4. On crates.io, open Settings > Trusted Publishing of each crate and add GitHub with these values:

   | Field | Value |
   |---|---|
   | Repository owner | `k18k` |
   | Repository name | `uxide` |
   | Workflow filename | `release.yml` |
   | Environment | `release` |

   Then turn on the setting that requires Trusted Publishing, so that a leaked token cannot publish.

5. Delete the token on crates.io and on your computer:

   ```bash
   cargo logout
   ```

6. Push the tag, as for [any other release](#publish). The workflow sees that the crates are there and only creates the GitHub release.
