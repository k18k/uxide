---
name: uxide-from-expo
description: Move an Expo or React Native app to Uxide, the Rust framework for iOS, Android and web apps. Use when asked to port, migrate, rewrite or convert an Expo or React Native app, or a part of it, to Uxide.
---

# Moving an Expo app to Uxide

Load the `uxide` skill too, or read https://raw.githubusercontent.com/k18k/uxide/main/skills/uxide/SKILL.md. It has the API; this page has the order of the work. The tables of what replaces what are in https://k18k.github.io/uxide/guide/expo.html: read them before the first screen.

## 0. Say whether it is a good idea

Read `app.json`, `package.json` and the folder `app/`. Tell the user before you write code:

- which packages have no counterpart in Uxide. Push messages, in-app purchases, maps, ads and background tasks have none; each needs a native module,
- that code can no longer be updated past the stores,
- the number of screens, and what you would move first.

Let them decide. Do not start a rewrite they have not asked for.

## 1. Set it up beside the old app

`uxide new` in a new folder; the old app stays as it is until the new one has replaced it. In `uxide.toml`:

- `id` is the `bundleIdentifier` and `package` of the old app, letter for letter. If the two differ, `id` goes under `[ios]` and `[android]` too. Another id is another app, and the users lose their data.
- `build` is higher than the last `buildNumber` and `versionCode`.
- `scheme`, `domains`, `[ios.info]` and the Android permissions come from `app.json` and its config plugins.

Never read or copy signing keys, and never print secrets from `.env`. Tell the user what they have to do with them.

## 2. Logic first

Move the files without UI, with their tests: types, parsing, calculations. Translate the tests before the code and let them pass. Compare results with the old code on real examples where money, dates or signatures are involved.

- `interface` → `struct` with `Clone, PartialEq, Serialize, Deserialize`; JSON in camelCase needs `#[serde(rename_all = "camelCase")]`.
- A union of texts → `enum`. `null` and `undefined` → `Option`. `throw` → `Result`.
- A `number` is `f64`, or `i64` for counts and for money in cents. Ask which one it is.

## 3. Data that is on the phones

- `expo-sqlite`: copy the file once in `main`, with its `-wal`; the function is on the page above. Keep the tables and go on counting `PRAGMA user_version`.
- `AsyncStorage` and `expo-secure-store`: see the page above. If something cannot be read, say so, and plan that the user signs in again.

## 4. Screens, one at a time

For each: read the old one, write the new one, write a `Headless` test for it, run it, compare it with the old one. Start with the shell, `Tabs` or `Stack` with `routes`, then the screen that is used most.

The mistakes that come up every time:

- **A component runs once.** `let total = a.get() + b.get();` in the body never changes. Use `memo`.
- A property that follows a signal is a closure: `disabled: move || …`.
- `useEffect` for loading becomes `query`, for a computed value `memo`. `effect` is left for storage and the like.
- `StyleSheet` objects become properties, colors become roles of `set_theme`. There are no margins and no absolute positions.
- Do not invent properties. If the `uxide` skill does not list one, it does not exist.

## 5. What is missing

List it with the size of the work. For each, choose with the user: leave it out, a crate with native code, or a `#[native_module]` in Swift and Kotlin. Do not fake a feature with a button that does nothing.

## 6. Before you say it is done

1. `cargo test` passes, with a test for every screen.
2. `uxide check` passes for every platform.
3. You looked at every screen on each platform you could run, in light and dark mode, and say which you could not.
4. The user installs the new version over the old one from the store and finds their data. Only they can do that; tell them how.
