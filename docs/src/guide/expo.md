# Moving an Expo app

This page shows how to move an Expo app to Uxide, in the order that worked for real apps, and says when to stay with Expo. For a coding agent there is a skill with the same steps:

```bash
npx skills add k18k/uxide --skill uxide-from-expo
```

## When not to move

Uxide is young. Stay with Expo if one of these is true:

- The app needs **in-app purchases**, maps or ads, and you do not want to write the native part. There is [a way to do it](modules.md), but no finished package.
- You fix bugs with updates **past the stores** (EAS Update). Uxide has [switches](after-release.md) to turn a feature off, and [patches](patches.md) for the components you mark, not for the whole app. No app with them has been through a store's review yet.
- Your users have phones older than iOS 18 or Android 8, or you count on many years of others using the same framework.
- Nobody in the team wants to write Rust.
- The app works, and nothing is wrong with it. A rewrite costs weeks and gives the user the same app.

Good reasons are logic that is in Rust already or should be, a web version that must be small and fast, or tests of whole screens that take no time.

## The order

### 1. The logic first, with its tests

Move what has no screen: calculations, parsing, the rules of your data. Take the tests along and let them pass. This needs no UI, and you find out how Rust feels before anything depends on it.

| TypeScript | Rust |
|---|---|
| `interface` | `struct` with `#[derive(Clone, PartialEq, Uxv)]` |
| `"a" \| "b"`, a tagged union | `enum` |
| `T \| null`, `T?` | `Option<T>` |
| `throw`, `Promise` that rejects | `Result<T, String>` |
| Zod | `#[derive(Uxv)]` of [uxv](https://docs.rs/uxv) on the struct, with its [rules](server.md#the-input-is-checked) |
| `camelCase` in JSON of a server that you keep | `#[uxv(rename_all = "camelCase")]` on the struct. A server in Rust with the same struct needs none |
| `date-fns` | `Date`, `Time`, [`format`](languages.md) with `ago` for "4 minutes ago", and the crate `jiff` for calculations |

### 2. Keep the identity of the app

An update must be the same app for the store and for the phone, or the data is gone.

| Expo | Uxide |
|---|---|
| `ios.bundleIdentifier`, `android.package` in `app.json` | `id` under `[app]` in `uxide.toml`. If the two differ, use `id` under `[ios]` and `[android]` |
| `version` | `version` |
| `ios.buildNumber`, `android.versionCode` | `build`, higher than the last one in either store |
| `scheme`, associated domains | `scheme`, `domains` |
| `ios.infoPlist` | `[ios.info]` |
| `android.permissions` | `permissions` under `[android]` |
| `app.config.js`, build profiles in `eas.json` | [`[variant.staging]`](variants.md) and `--variant staging` |
| the keystore of EAS | `eas credentials` downloads it; see [Shipping](ship.md) |

### 3. Take the data over

**expo-sqlite.** The file only has to move, once:

```rust
use std::path::Path;

use uxide::prelude::*;

/// Moves the database of the Expo app to where `Database` looks for it. Call it
/// in `main`, before anything reads the database.
fn take_over_database(name: &str) -> std::io::Result<()> {
    let Some(data) = data_dir() else { return Ok(()) }; // the web
    // expo-sqlite: Documents/SQLite on iOS, files/SQLite on Android.
    let old = if cfg!(target_os = "ios") { data.join("../../Documents/SQLite") } else { data.join("SQLite") };
    let new = if cfg!(target_os = "android") { data.join("../databases") } else { data };
    if !old.join(name).exists() || new.join(name).exists() {
        return Ok(());
    }
    std::fs::create_dir_all(&new)?;
    // The last changes can still be in the file with `-wal`.
    for end in ["-wal", "-shm", ""] {
        let file = format!("{name}{end}");
        if Path::new(&old.join(&file)).exists() {
            std::fs::copy(old.join(&file), new.join(&file))?;
        }
    }
    Ok(())
}
# let app = uxide::headless::Headless::mount(|| "");
# let data = data_dir().unwrap();
# std::fs::create_dir_all(data.join("SQLite")).unwrap();
# std::fs::write(data.join("SQLite/app.db"), "old").unwrap();
# take_over_database("app.db").unwrap();
# assert_eq!(std::fs::read(data.join("app.db")).unwrap(), b"old");
```

Then `Database::run("app.db", …)` works on the tables that are there. If your app kept its version in `PRAGMA user_version`, go on counting there.

**AsyncStorage** has another place on each platform. On Android it is a database: `SELECT key, value FROM catalystLocalStorage` in the file `RKStorage`, which `Database` can open. On iOS it is `manifest.json` in `RCTAsyncLocalStorage_V1`, in a folder with the id of the app under Application Support; long values are files beside it. Look into an installed copy of your app before you rely on it, since versions differ.

**expo-secure-store** encrypts in its own way, and Uxide cannot read it. Let the user sign in once more, or write a small [native module](modules.md) that reads the old value.

**Test the update, not only the app:** install the version from the store, use it, and install the new one over it.

### 4. The screens

| Expo | Uxide |
|---|---|
| `app/_layout.tsx` with `<Stack>`, `<Tabs>` | `Stack`, `Tabs` in the root component |
| a file `app/orders/[id].tsx` | `#[route("/orders/{id}")]` on a case of an enum; see [Screens](navigation.md) |
| `router.push("/orders/7")`, `<Link>` | `go(Page::Order { id: 7 })` |
| `router.back()` | `pop()` |
| `useFocusEffect` | `on_return`, when the user comes back to a screen |
| `usePathname` for analytics | [`on_screen`](analytics.md) |
| `presentation: "modal"` | `sheet(…)`, with a `Stack` in it for a title bar |
| `headerRight`, `headerLeft` | `header_action(…)`, and `.leading()` |
| `View`, `Text`, `Pressable` | `View`, `Text`, `View` with `on_click` |
| `flexDirection: "row"` | `Row` |
| `flex: 1` | `grow: 1` |
| `justifyContent`, `alignItems` | `justify`, `align` |
| `position: "absolute"` | `Layers` |
| `margin` | `gap` of the container, or `padding` |
| `FlatList`, `numColumns` | `List`, `columns` |
| `useColorScheme`, two palettes | `set_theme`, with a light and a dark value for each role |
| Reanimated, Gesture Handler | `animate`, `appear`, `animate_layout`, `on_drag`, `on_pinch`, and `on_move` for sorting a `List`; see [Layers and motion](motion.md) |
| TanStack Query | `query`, `mutation`, `invalidate`; see [Data from a server](data.md) |
| Zustand, a context | a `struct` of signals with `provide_context` |
| i18next | [`t!`](languages.md) |

[Coming from React](react.md) explains the one difference that matters most: a component runs once.

### 5. The packages

| Expo package | Uxide |
|---|---|
| `expo-sqlite` | `Database` |
| `expo-secure-store` | `Secrets`, `GuardedSecrets` |
| `expo-image-picker`, `expo-camera` for a photo | `pick_photo`, `take_photo` |
| `expo-document-picker`, `expo-sharing` | `pick_file`, `share_file`, `save_file` |
| `expo-file-system` | `std::fs` under `data_dir()`, `Request::download` |
| `expo-local-authentication` | `Biometrics` |
| `expo-auth-session`, `expo-apple-authentication` | [`sign_in`, `AppleSignIn`](sign-in.md) |
| `expo-location` | [`uxide::location`](location.md) |
| `expo-contacts` | [`uxide::contacts`](location.md#somebody-from-the-contacts), to choose one |
| `expo-keep-awake`, `expo-screen-orientation`, `expo-store-review` | `keep_screen_on`, `lock_orientation`, `ask_for_review` (iOS) |
| `expo-haptics`, `expo-clipboard`, `expo-linking` | `haptic`, `copy_to_clipboard`, `open_url` |
| `expo-notifications` | `Notifications`, also for [messages from a server](push.md), with the tokens of Apple and Google instead of those of Expo |
| `@expo/ui`, `@react-native-community/slider`, `@react-native-picker/picker` | `Slider`, `Select`, `Segments`, `Checkbox`; see [Forms](controls.md) |
| `zeego`, `react-native-ios-context-menu` | `menu`, `context_menu` |
| `react-native-webview` | `WebView` |
| `react-native-key-command` | `shortcut`, `on_key` |
| `react-native-svg`, a chart | `Canvas`, `Icon` |
| `expo-video`, `expo-audio` | [`Video`, `player`, `play_sound`, `record_audio`](media.md) |
| `lottie-react-native` | [`Lottie`](media.md#lottie-animations) |
| scanning in `expo-camera` | [`Scanner`](media.md#scanning-codes) |
| `expo-localization` | `language()`, `format` |
| `expo-splash-screen` | [`[splash]`](splash.md) in `uxide.toml`, `keep_splash_while` |
| purchases, maps, background tasks | nothing yet |

Since 0.3: `Lottie`, and messages from a server.

Go through your `package.json` before you begin. Write down what has no counterpart, and what it takes: usually a [native module](modules.md) of a hundred lines. Better to know that on the first day.

### 6. Look at every platform

`cargo test` finds most mistakes and no wrong layout. Run each screen on iOS, on Android and in the browser, in light and dark mode, with large text, and once in the other direction: a phone that is offline.
