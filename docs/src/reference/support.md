# What works where

This page says for every element, module and command of Uxide on which platforms it works, how well that was tried, and whether a gap will ever close.

**Is it there?**

<div class="uxide-support">

| | |
|---|---|
| ✓ Yes | It works |
| ◐ Partly | It works with a limit, which stands below the table |
| … Planned | Not there yet, and there is an issue for it |
| – Not planned | It would be possible, but nobody intends to do it. Help is welcome |
| ✕ Impossible | The platform has nothing for it, and that will not change |

</div>

**How was it tried?** The word after it says so, and the strongest color is a real device:

<div class="uxide-support">

| | |
|---|---|
| device | On a real phone or computer, by a person |
| simulator, emulator, browser | In the simulator of Apple, the emulator of Google, or a browser without a window, mostly Chromium |
| tests | By automatic tests and in pictures of apps that nobody has used: for Linux on a virtual screen, for macOS in an invisible window on a real Mac, for Windows in a window of Windows 11 |
| not tried | It compiles, and nobody has written down that it worked |

</div>

Two apps built with Uxide have been used on an iPhone 11, and one of them on a phone with Android too. The rows that they cannot do without say `device`, with the version and the day in the notes. **Nobody has gone through the whole list on a phone.** If you have a few minutes: the app [Kitchen sink](https://github.com/k18k/uxide/tree/main/examples/kitchen-sink) has a card for each row, also [in a browser](https://kitchen-sink.uxide.dev/), and makes a report to [paste here](https://github.com/k18k/uxide/issues/156).

macOS and Linux are there since 0.5, and [Windows](../guide/windows.md) since 0.8, whatever the last column says. A row with ↳ is one ability of the feature above it, and the feature shows the worst of its abilities. The compiler knows most of this too: it refuses a module on a platform without it, until you say [what takes its place](../guide/targets.md).

## Elements

<div class="uxide-support">

| | iOS | Android | Web | Linux | Windows | macOS | Since |
|---|---|---|---|---|---|---|---|
| [`View`, `Row`, `ScrollView`, `Layers`](../guide/elements.md) | ✓ Yes, device | ✓ Yes, device | ✓ Yes, device | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, tests | 0.1 |
| [`Text`](../guide/elements.md) | ✓ Yes, device | ◐ Partly, device | ✓ Yes, device | ✓ Yes, tests | ◐ Partly, tests | ✓ Yes, tests | 0.1 |
| ↳ `spans`: parts with looks of their own | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, device | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, tests | 0.5 |
| ↳ `on_click` of a `Span`: links in a text | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, browser | ✓ Yes, tests | – Not planned | ✓ Yes, tests | 0.12 |
| ↳ `selectable` with a "…" after several lines | ✓ Yes, simulator | – Not planned | ✓ Yes, browser | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, tests | 0.1.2 |
| [`Button`](../guide/elements.md#buttons) | ✓ Yes, device | ✓ Yes, device | ✓ Yes, browser | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, tests | 0.1 |
| `IconButton` | ✓ Yes, device | ✓ Yes, emulator | ✓ Yes, browser | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, tests | 0.5 |
| [`TextInput`](../guide/elements.md#text-fields-and-switches) | ✓ Yes, device | ✓ Yes, device | ✓ Yes, browser | ◐ Partly, tests | ◐ Partly, tests | ✓ Yes, tests | 0.1 |
| ↳ `font` | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, browser | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, tests | 0.5 |
| ↳ `max_lines` | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, browser | – Not planned | – Not planned | ✓ Yes, tests | 0.10 |
| [`Switch`](../guide/elements.md#text-fields-and-switches) | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, browser | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, tests | 0.1 |
| [`Checkbox`, `Slider`, `Select`, `Segments`, `RadioGroup`, `ProgressBar`](../guide/controls.md) | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, browser | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, tests | 0.2 |
| [`Form`, `Field`](../guide/forms.md) | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, browser | ✓ Yes, not tried | ✓ Yes, not tried | ✓ Yes, not tried | 0.11 |
| `Spinner` | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, device | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, tests | 0.1 |
| [`Split`](../guide/wide.md#areas-that-the-user-makes-larger) | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, device | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, tests | 0.5 |
| [`Image`](../guide/elements.md) | ✓ Yes, simulator | ◐ Partly, emulator | ✓ Yes, browser | ◐ Partly, tests | ◐ Partly, tests | ✓ Yes, tests | 0.1 |
| ↳ Moving pictures: APNG | ✓ Yes, simulator | ✕ Impossible | ✓ Yes, device | – Not planned | – Not planned | ✓ Yes, tests | 0.1.2 |
| `Icon` | ✓ Yes, device | ✓ Yes, device | ✓ Yes, device | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, tests | 0.1 |
| [`Canvas`](../guide/canvas.md) | ✓ Yes, device | ✓ Yes, device | ✓ Yes, device | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, tests | 0.1.2 |
| [`List`](../guide/conditions.md#long-lists) | ✓ Yes, device | ✓ Yes, emulator | ✓ Yes, browser | ◐ Partly, tests | ✓ Yes, tests | ✓ Yes, tests | 0.1 |
| ↳ `Separators::Inset` | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, browser | – Not planned | ✓ Yes, tests | ✓ Yes, tests | 0.1.2 |
| [`Tabs`, `Tab`, `Stack`](../guide/navigation.md) | ✓ Yes, device | ✓ Yes, device | ✓ Yes, browser | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, tests | 0.1 |
| [`Video`](../guide/media.md) | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, device | ✓ Yes, tests | ◐ Partly, tests | ✓ Yes, tests | 0.2 |
| ↳ Picture in picture | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, device | ✓ Yes, tests | – Not planned | ✓ Yes, not tried | 0.3 |
| `Lottie` | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, device | – Not planned | – Not planned | ✓ Yes, tests | 0.3 |
| [`VideoFrames`](../guide/media.md#frames-of-your-own) | ✓ Yes, device | ✓ Yes, emulator | – Not planned | – Not planned | – Not planned | – Not planned | 0.11 |
| [Frames of the screen, `ScreenVideo`](../guide/media.md#show-the-screen-to-others) | ✓ Yes, simulator | ✓ Yes, emulator | – Not planned | – Not planned | – Not planned | – Not planned | 0.11 |
| [`WebView`](../guide/web-view.md) | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, browser | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, tests | 0.1.2 |
| [`Native`](../guide/native.md) | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, device | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, tests | 0.1 |

</div>

### Notes on elements

- **`View`, `Row`, `ScrollView`, `Layers`**, iOS: Used on an iPhone 11 in an app from TestFlight, with 0.7 on December 29, 2026.
- **`View`, `Row`, `ScrollView`, `Layers`**, Android: Used on a phone with Android in the same app, with 0.7, as reported on January 2, 2027.
- **`View`, `Row`, `ScrollView`, `Layers`**, Web: Used in Brave on a phone with Android, with the version after 0.11.0 on January 2, 2027.
- **`Text`**, iOS: Used on an iPhone 11 in an app from TestFlight, with 0.7 on December 29, 2026.
- **`Text`**, Android: Used on a phone with Android in the same app, with 0.7, as reported on January 2, 2027.
- **`Text`**, Web: Used in Brave on a phone with Android, with the version after 0.11.0 on January 2, 2027.
- **`spans`: parts with looks of their own**, Android: Since 0.6. In 0.5 it is one text with one look.
- **`spans`: parts with looks of their own**, Web: Since 0.6. In 0.5 it is one text with one look. Used in Brave on a phone with Android, with the version after 0.11.0 on January 2, 2027.
- **`on_click` of a `Span`: links in a text**, Windows: The part is shown and does nothing: WinUI has links in a text, and Uxide does not use them yet. Put a `Button` beside the text.
- **`selectable` with a "…" after several lines**, Android: Android draws the "…" in a text that can be selected only with `max_lines: 1`. With more lines the text is cut without a sign.
- **`Button`**, iOS: Used on an iPhone 11 in an app from TestFlight, with 0.7 on December 29, 2026.
- **`Button`**, Android: Used on a phone with Android in the same app, with 0.7, as reported on January 2, 2027.
- **`IconButton`**, iOS: Used on an iPhone 11 in an app with calls, with what became 0.11, on January 1, 2027.
- **`TextInput`**, iOS: Used on an iPhone 11 in an app from TestFlight, with 0.7 on December 29, 2026.
- **`TextInput`**, Android: Used on a phone with Android in the same app, with 0.7, as reported on January 2, 2027.
- **`font`**, Android: Since 0.6.
- **`font`**, Web: Since 0.6.
- **`max_lines`**, Linux: The field grows without end; give it a `height`.
- **`max_lines`**, Windows: The field grows without end; give it a `height`.
- **`Spinner`**, Web: Used in Brave on a phone with Android, with the version after 0.11.0 on January 2, 2027.
- **`Split`**, Web: Used in Brave on a phone with Android, with the version after 0.11.0 on January 2, 2027.
- **Moving pictures: APNG**, Android: Android has no decoder for APNG and shows the first picture. Use GIF or WebP.
- **Moving pictures: APNG**, Web: Used in Brave on a phone with Android, with the version after 0.11.0 on January 2, 2027.
- **Moving pictures: APNG**, Linux: The library of GTK for pictures shows the first one. Use GIF.
- **Moving pictures: APNG**, Windows: WinUI shows the first picture. Use GIF.
- **`Icon`**, iOS: Used on an iPhone 11 in an app from TestFlight, with 0.7 on December 29, 2026.
- **`Icon`**, Android: Used on a phone with Android in the same app, with 0.7, as reported on January 2, 2027.
- **`Icon`**, Web: Used in Brave on a phone with Android, with the version after 0.11.0 on January 2, 2027.
- **`Canvas`**, iOS: Used on an iPhone 11 in an app from TestFlight, with 0.7 on December 29, 2026.
- **`Canvas`**, Android: Used on a phone with Android in the same app, with 0.7, as reported on January 2, 2027.
- **`Canvas`**, Web: Used in Brave on a phone with Android, with the version after 0.11.0 on January 2, 2027.
- **`List`**, iOS: Used on an iPhone 11 in an app with calls, with what became 0.11, on January 1, 2027.
- **`Separators::Inset`**, Linux: The lines look like the usual ones, and the terminal says so.
- **`Tabs`, `Tab`, `Stack`**, iOS: Used on an iPhone 11 in an app from TestFlight, with 0.7 on December 29, 2026.
- **`Tabs`, `Tab`, `Stack`**, Android: Used on a phone with Android in the same app, with 0.7, as reported on January 2, 2027.
- **`Video`**, Web: Used in Brave on a phone with Android, with the version after 0.11.0 on January 2, 2027.
- **Picture in picture**, Android: Only on devices that have such windows.
- **Picture in picture**, Web: Used in Brave on a phone with Android, with the version after 0.11.0 on January 2, 2027.
- **Picture in picture**, Windows: The controls of WinUI have only the whole screen.
- **`Lottie`**, Web: Used in Brave on a phone with Android, with the version after 0.11.0 on January 2, 2027.
- **`Lottie`**, Linux: Airbnb has no library for GTK. A film, a GIF or a `Canvas` takes its place.
- **`Lottie`**, Windows: Airbnb has no library for WinUI. A film, a GIF or a `Canvas` takes its place.
- **`VideoFrames`**, iOS: The camera of an iPhone 11, held upright, was seen in a call with what became 0.11, on January 1, 2027. Nobody has turned the phone yet. The simulator gives a made-up picture.
- **`VideoFrames`**, Web: Browsers have WebRTC and `Canvas` for it.
- **`VideoFrames`**, Linux: Nobody has asked for it yet.
- **`VideoFrames`**, Windows: Nobody has asked for it yet.
- **`VideoFrames`**, macOS: Nobody has asked for it yet.
- **Frames of the screen, `ScreenVideo`**, iOS: Only the app itself. In the simulator the app draws its own screen, since the recorder of iOS gives no frames there, so that recorder has not been seen at work yet.
- **Frames of the screen, `ScreenVideo`**, Web: Browsers have `getDisplayMedia` and WebRTC for it.
- **Frames of the screen, `ScreenVideo`**, Linux: Nobody has asked for it yet.
- **Frames of the screen, `ScreenVideo`**, Windows: Nobody has asked for it yet.
- **Frames of the screen, `ScreenVideo`**, macOS: Nobody has asked for it yet.
- **`Native`**, Web: Used in Brave on a phone with Android, with the version after 0.11.0 on January 2, 2027.

## Modules

<div class="uxide-support">

| | iOS | Android | Web | Linux | Windows | macOS | Since |
|---|---|---|---|---|---|---|---|
| [Menus, `menu` and `context_menu`](../guide/controls.md#menus) | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, browser | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, tests | 0.2 |
| [Forms and controls](../guide/controls.md) | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, browser | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, tests | 0.2 |
| [`on_key`, `shortcut`](../guide/keys.md) | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, browser | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, tests | 0.2 |
| [`background_job`](../guide/async.md#long-computations) | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, browser | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, tests | 0.2 |
| [`pick_date`, `pick_time`](../guide/dates.md) | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, browser | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, tests | 0.1.1 |
| [`format`: numbers, amounts, dates](../guide/languages.md) | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, browser | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, tests | 0.2 |
| [`Secrets`](../guide/files.md) | ✓ Yes, device | ✓ Yes, emulator | ◐ Partly, browser | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, tests | 0.1 |
| [`GuardedSecrets`](../guide/permissions.md) | ✓ Yes, simulator | ✓ Yes, emulator | ✕ Impossible | ✕ Impossible | – Not planned | ✓ Yes, not tried | 0.1.2 |
| [`Biometrics`](../guide/permissions.md) | ✓ Yes, simulator | ✓ Yes, emulator | ✕ Impossible | ✕ Impossible | ✓ Yes, not tried | ✓ Yes, not tried | 0.1.2 |
| ↳ `unlock_with_code`, `has_code` | ✓ Yes, not tried | ✓ Yes, not tried | ✕ Impossible | ✕ Impossible | ✓ Yes, not tried | ✓ Yes, not tried | 0.9 |
| [`Permission`](../guide/permissions.md) | ✓ Yes, device | ✓ Yes, emulator | ✓ Yes, device | ✓ Yes, tests | ✓ Yes, not tried | ✓ Yes, not tried | 0.1.2 |
| [`Database`](../guide/database.md) | ✓ Yes, device | ✓ Yes, device | – Not planned | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, tests | 0.1.1 |
| [`Database::encrypted`](../guide/database.md#an-encrypted-database) | ✓ Yes, simulator | ✓ Yes, emulator | – Not planned | – Not planned | – Not planned | – Not planned | 0.3 |
| [`Folders`: a folder of the user](../guide/window.md#files-of-the-user) | ✓ Yes, simulator | ✓ Yes, emulator | – Not planned | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, tests | 0.5 |
| [`pick_file`](../guide/files.md) | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, browser | ✓ Yes, not tried | ✓ Yes, tests | ✓ Yes, not tried | 0.1 |
| [`pick_photo`](../guide/files.md) | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, device | ✓ Yes, not tried | ✓ Yes, tests | ✓ Yes, not tried | 0.1 |
| [`take_photo`](../guide/files.md) | ✓ Yes, not tried | ✓ Yes, emulator | ✓ Yes, device | ✓ Yes, tests | ✓ Yes, not tried | ✓ Yes, not tried | 0.1 |
| [`share`, `share_file`, `save_file`](../guide/files.md) | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, browser | ◐ Partly, not tried | ✓ Yes, tests | ✓ Yes, not tried | 0.1 |
| [`player`, `play_sound`](../guide/media.md) | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, device | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, tests | 0.2 |
| ↳ `keep_playing` and the buttons on the lock screen | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, device | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, not tried | 0.2 |
| [`record_audio`](../guide/media.md) | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, browser | ✓ Yes, tests | ✓ Yes, not tried | ✓ Yes, not tried | 0.2 |
| [`Scanner`: QR codes and barcodes](../guide/media.md#scanning-codes) | ✓ Yes, tests | ✓ Yes, tests | ◐ Partly, tests | ✓ Yes, tests | ✓ Yes, not tried | ✓ Yes, not tried | 0.2 |
| [`location`](../guide/location.md) | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, device | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, not tried | 0.1.1 |
| [`contacts`](../guide/location.md) | ✓ Yes, simulator | ✓ Yes, emulator | – Not planned | – Not planned | – Not planned | ✓ Yes, not tried | 0.1.1 |
| [`calls`](../guide/location.md#voice-and-video-calls) | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, browser | – Not planned | – Not planned | – Not planned | 0.1.1 |
| [`Notification`, shown by the app itself](../guide/files.md) | ✓ Yes, simulator | ✓ Yes, emulator | ✕ Impossible | ◐ Partly, not tried | ◐ Partly, tests | ✓ Yes, not tried | 0.1 |
| [Buttons in a notification, `Notification` and `Notifications::on_button`](../guide/files.md#buttons) | ✓ Yes, simulator | ✓ Yes, emulator | – Not planned | – Not planned | – Not planned | – Not planned | 0.11 |
| [The number on the icon of the app, `Notifications::badge`](../guide/files.md#notifications) | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, not tried | – Not planned | – Not planned | ✓ Yes, not tried | 0.11 |
| [Looking at a message before it is shown, `Notifications::on_wake`](../guide/push.md#while-the-app-is-closed) | ✓ Yes, device | ✓ Yes, emulator | – Not planned | ✕ Impossible | – Not planned | – Not planned | 0.11 |
| [The sound of a call that the app makes itself, `CallSound`](../guide/push.md#the-call-itself) | ✓ Yes, device | ✓ Yes, emulator | – Not planned | – Not planned | – Not planned | – Not planned | 0.11 |
| [Calls of the system, `Ringing`](../guide/push.md#calls-that-ring) | ✓ Yes, device | ✓ Yes, emulator | – Not planned | – Not planned | – Not planned | – Not planned | 0.11 |
| [Messages from a server, `Notifications::register`](../guide/push.md) | ✓ Yes, device | ✓ Yes, emulator | ✓ Yes, tests | ✕ Impossible | – Not planned | ✓ Yes, not tried | 0.3 |
| [`sign_in`](../guide/sign-in.md) | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, browser | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, not tried | 0.2 |
| ↳ `sign_in_at` | ✓ Yes, not tried | ✓ Yes, not tried | ✓ Yes, not tried | ✓ Yes, not tried | ✓ Yes, not tried | ✓ Yes, tests | 0.10 |
| [Sign in with Apple](../guide/sign-in.md) | ✓ Yes, not tried | ✕ Impossible | ✕ Impossible | ✕ Impossible | ✕ Impossible | ✓ Yes, not tried | 0.2 |
| `ask_for_review` | ✓ Yes, simulator | – Not planned | ✕ Impossible | ✕ Impossible | – Not planned | ✓ Yes, not tried | 0.2 |
| [`keep_screen_on`](../guide/device.md) | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, browser | ✓ Yes, not tried | ✓ Yes, not tried | ✓ Yes, tests | 0.2 |
| [`open_app_settings`](../guide/permissions.md#on-each-platform) | ✓ Yes, simulator | ✓ Yes, emulator | ✕ Impossible | ✕ Impossible | – Not planned | ✓ Yes, not tried | 0.1.2 |
| [`lock_orientation`](../guide/device.md) | ✓ Yes, simulator | ✓ Yes, emulator | ◐ Partly, browser | ✕ Impossible | ✕ Impossible | ✕ Impossible | 0.2 |
| [`socket`](../guide/network.md) | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, browser | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, tests | 0.1.1 |
| [`rpc::query`, `rpc::mutation`](../guide/server.md) | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, browser | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, tests | 0.7 |
| [`rpc::subscription`](../guide/server.md#subscriptions) | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, browser | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, tests | 0.7 |
| [Downloads and uploads of large files](../guide/network.md) | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, browser | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, tests | 0.1.2 |
| [`keep_splash_while`](../guide/splash.md) | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, browser | ✕ Impossible | ✕ Impossible | ✓ Yes, not tried | 0.2 |
| [`on_crash_report`](../guide/after-release.md) | ✓ Yes, simulator | ✓ Yes, emulator | ◐ Partly, browser | ◐ Partly, not tried | ◐ Partly, not tried | ✓ Yes, not tried | 0.1.2 |
| [Patches](../guide/patches.md) | ✓ Yes, simulator | ✓ Yes, emulator | ✕ Impossible | – Not planned | – Not planned | – Not planned | 0.4.1 |
| [`uxide test`](../guide/testing.md) | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, browser | – Not planned | – Not planned | ✓ Yes, tests | 0.1.2 |
| [The inspector](../guide/inspector.md) | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, browser | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, not tried | 0.1.2 |

</div>

### Notes on modules

- **`Secrets`**, iOS: Used on an iPhone 11 in an app with calls, with what became 0.11, on January 1, 2027.
- **`Secrets`**, Web: Encrypted, but every script on the page can read them. For a session use a cookie with `HttpOnly`.
- **`Secrets`**, macOS: In the Keychain only with a `team` under `[ios]`; without one a debug build keeps them in a plain file.
- **`GuardedSecrets`**, Web: A page cannot tie a value to a finger. Passkeys sign in to a server instead.
- **`GuardedSecrets`**, Linux: Linux has no way for an app to ask for a face or a finger.
- **`GuardedSecrets`**, Windows: Windows Hello says yes or no to `Biometrics`, and gives an app no secret with the answer.
- **`Biometrics`**, Web: `available()` is `false`. Browsers keep fingerprints for passkeys.
- **`Biometrics`**, Linux: `available()` is `false`. Linux has no way for an app to ask.
- **`Biometrics`**, Windows: Windows Hello may take the PIN in place of a face or a finger.
- **`unlock_with_code`, `has_code`**, Web: A page cannot ask for the code of a phone. Both are `false`.
- **`unlock_with_code`, `has_code`**, Linux: Linux has no way for an app to ask. Both are `false`.
- **`Permission`**, iOS: Notifications, the camera and the microphone on an iPhone 11, with what became 0.11, on January 1, 2027.
- **`Permission`**, Web: Used in Brave on a phone with Android, with the version after 0.11.0 on January 2, 2027.
- **`Permission`**, Linux: Nobody is asked: a program may do what its user may.
- **`Permission`**, Windows: Nobody is asked: Windows has one setting for all programs, and this reads it.
- **`Database`**, iOS: Used on an iPhone 11 in an app from TestFlight, with 0.7 on December 29, 2026.
- **`Database`**, Android: Used on a phone with Android in the same app, with 0.7, as reported on January 2, 2027.
- **`Database`**, Web: A browser has no SQLite, and one of our own would make every page larger by about 1 MB. Ask a server, or keep small things in `storage`.
- **`Database::encrypted`**, Web: As `Database`.
- **`Database::encrypted`**, Linux: SQLCipher is not built for this target.
- **`Database::encrypted`**, Windows: SQLCipher is not built for this target.
- **`Database::encrypted`**, macOS: SQLCipher is not built for this target.
- **`Folders`: a folder of the user**, iOS: The dialog of the system and iCloud were not tried.
- **`Folders`: a folder of the user**, Web: Only browsers based on Chromium have it. `pick_file` and `save_file` work in all.
- **`pick_photo`**, Web: Used in Brave on a phone with Android, with the version after 0.11.0 on January 2, 2027.
- **`take_photo`**, iOS: The simulator has no camera.
- **`take_photo`**, Web: Used in Brave on a phone with Android, with the version after 0.11.0 on January 2, 2027.
- **`share`, `share_file`, `save_file`**, iOS: Files since 0.1.1.
- **`share`, `share_file`, `save_file`**, Linux: Linux has no sheet for sharing: `share` offers to copy the text, and `share_file` asks where to save.
- **`player`, `play_sound`**, Web: Used in Brave on a phone with Android, with the version after 0.11.0 on January 2, 2027.
- **`keep_playing` and the buttons on the lock screen**, Web: Used in Brave on a phone with Android, with the version after 0.11.0 on January 2, 2027.
- **`keep_playing` and the buttons on the lock screen**, Linux: In the menu of the desktop, over MPRIS.
- **`Scanner`: QR codes and barcodes**, iOS: Tried with pictures of codes, not with a camera.
- **`Scanner`: QR codes and barcodes**, Android: Tried with pictures of codes, not with a camera.
- **`Scanner`: QR codes and barcodes**, Web: Browsers based on Chromium, on Android and on a Mac. Others answer with a reason.
- **`location`**, Web: Used in Brave on a phone with Android, with the version after 0.11.0 on January 2, 2027.
- **`location`**, Linux: Through GeoClue, tried with a made-up place.
- **`contacts`**, Web: Only Chrome on Android lets a page ask for a contact, and nobody has built it.
- **`contacts`**, Linux: Each desktop keeps contacts in a program of its own.
- **`contacts`**, Windows: Windows gives contacts only to apps in a package.
- **`calls`**, Linux: WebRTC for GTK is a large library that few systems have.
- **`calls`**, Windows: The library for WebRTC was not tried on Windows.
- **`calls`**, macOS: The library for WebRTC was not tried on a Mac.
- **`Notification`, shown by the app itself**, Web: A page that is closed cannot show one by itself. Send a message from a server.
- **`Notification`, shown by the app itself**, Linux: One for later comes only if the app still runs then.
- **`Notification`, shown by the app itself**, Windows: One for later comes only if the app still runs then.
- **Buttons in a notification, `Notification` and `Notifications::on_button`**, Web: A page cannot show one by itself, and only some browsers have buttons for those of a server.
- **Buttons in a notification, `Notification` and `Notifications::on_button`**, Linux: The notification comes without buttons.
- **Buttons in a notification, `Notification` and `Notifications::on_button`**, Windows: The notification comes without buttons.
- **Buttons in a notification, `Notification` and `Notifications::on_button`**, macOS: The notification comes without buttons.
- **The number on the icon of the app, `Notifications::badge`**, Android: Only while a notification is shown. Many phones have a dot in place of the number.
- **The number on the icon of the app, `Notifications::badge`**, Web: Only for an installed app, and not in every browser.
- **The number on the icon of the app, `Notifications::badge`**, Linux: Each desktop has a way of its own.
- **The number on the icon of the app, `Notifications::badge`**, Windows: Nobody has asked for it yet.
- **Looking at a message before it is shown, `Notifications::on_wake`**, iOS: Behind a locked iPhone 11 it let the phone ring, with what became 0.11, on January 1, 2027. `Wake::Quiet` takes only the sound away: Apple allows few apps to hide a message.
- **Looking at a message before it is shown, `Notifications::on_wake`**, Web: The service worker shows what the server has sent.
- **Looking at a message before it is shown, `Notifications::on_wake`**, Linux: There are no messages from a server.
- **Looking at a message before it is shown, `Notifications::on_wake`**, Windows: There are no messages from a server.
- **Looking at a message before it is shown, `Notifications::on_wake`**, macOS: Nobody has asked for it yet.
- **The sound of a call that the app makes itself, `CallSound`**, iOS: In calls on an iPhone 11, with what became 0.11, on January 1, 2027. Choosing another place than the loudspeaker was not tried yet.
- **The sound of a call that the app makes itself, `CallSound`**, Android: An emulator has only a loudspeaker: the ear and headphones were not tried yet.
- **The sound of a call that the app makes itself, `CallSound`**, Web: Browsers make calls with WebRTC and need none of this.
- **The sound of a call that the app makes itself, `CallSound`**, Linux: Nobody has asked for it yet.
- **The sound of a call that the app makes itself, `CallSound`**, Windows: Nobody has asked for it yet.
- **The sound of a call that the app makes itself, `CallSound`**, macOS: Nobody has asked for it yet.
- **Calls of the system, `Ringing`**, iOS: An iPhone 11 rang, also while it was locked, and its calls were answered and declined, with what became 0.11, on January 1, 2027. The simulator has no screen for a call: there only a test answers one, and a call that the user starts is left out of the system.
- **Calls of the system, `Ringing`**, Web: A page that is closed cannot ring.
- **Calls of the system, `Ringing`**, Linux: Linux has no calls of the system.
- **Calls of the system, `Ringing`**, Windows: Nobody has asked for it yet.
- **Calls of the system, `Ringing`**, macOS: Nobody has asked for it yet.
- **Messages from a server, `Notifications::register`**, iOS: A message came through Apple to an iPhone 11, with what became 0.11, on December 31, 2026.
- **Messages from a server, `Notifications::register`**, Android: Messages came through Firebase to an emulator.
- **Messages from a server, `Notifications::register`**, Web: Not tried with the services of the browsers.
- **Messages from a server, `Notifications::register`**, Linux: Linux has no service that would wake an app. `socket` works while it runs.
- **Messages from a server, `Notifications::register`**, Windows: The service of Microsoft wants every app registered there. `socket` works while the app runs.
- **`sign_in`**, iOS: Tried with a server of our own, not with Google or Apple.
- **`sign_in`**, Android: Tried with a server of our own, not with Google.
- **Sign in with Apple**, iOS: It needs a team at Apple.
- **Sign in with Apple**, Android: Apple has it only for its own systems. Its web page works through `sign_in` and a server of yours.
- **Sign in with Apple**, Web: As on Android.
- **Sign in with Apple**, Linux: As on Android.
- **Sign in with Apple**, Windows: As on Android.
- **`ask_for_review`**, Android: It needs a library of Google, which we do not want in every app. `open_store()` opens the page of the app.
- **`ask_for_review`**, Web: There is no store.
- **`ask_for_review`**, Linux: There is no store that an app could ask.
- **`ask_for_review`**, Windows: Only an app from the Microsoft Store can ask, and Uxide makes no package for it.
- **`keep_screen_on`**, Web: Only on pages with HTTPS.
- **`open_app_settings`**, Web: A page cannot open the settings of the browser. The call needs `.or(…)`.
- **`open_app_settings`**, Linux: There is no such page for one program. The call needs `.or(…)`.
- **`open_app_settings`**, Windows: Windows has one page for all programs, and nobody has built it. The call needs `.or(…)`.
- **`open_app_settings`**, macOS: It opens the page that lists what each app may use.
- **`lock_orientation`**, Web: Only a page that fills the whole screen may turn it, and not in Safari. Else nothing happens.
- **`lock_orientation`**, Linux: The screen of a computer does not turn. The call does nothing.
- **`lock_orientation`**, Windows: The screen of a computer does not turn. The call does nothing.
- **`lock_orientation`**, macOS: The screen of a computer does not turn. The call does nothing.
- **`keep_splash_while`**, Linux: An app here has no picture before its window. The call does nothing.
- **`keep_splash_while`**, Windows: An app here has no picture before its window. The call does nothing.
- **`on_crash_report`**, Web: Panics of Rust. A browser tells a page nothing else.
- **`on_crash_report`**, Linux: Panics of Rust, not crashes in other code.
- **`on_crash_report`**, Windows: Panics of Rust, not crashes in other code.
- **Patches**, Web: Not needed: a new version is there with the next visit.
- **Patches**, Linux: People get new versions without a store in between.
- **Patches**, Windows: People get new versions without a store in between.
- **Patches**, macOS: People get new versions without a store in between.
- **`uxide test`**, Linux: `Headless` tests work everywhere. The command says so before it builds.
- **`uxide test`**, Windows: `Headless` tests work everywhere. The command says so before it builds.
- **`uxide test`**, macOS: Since 0.6. The app clicks by itself in a window that nobody sees.

## The platform

<div class="uxide-support">

| | iOS | Android | Web | Linux | Windows | macOS | Since |
|---|---|---|---|---|---|---|---|
| [`Request`, `query`](../guide/data.md) | ✓ Yes, simulator | ◐ Partly, emulator | ◐ Partly, browser | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, tests | 0.1 |
| ↳ `Sending::cancel` closes the connection | ✓ Yes, simulator | – Not planned | – Not planned | ✓ Yes, tests | ✓ Yes, not tried | ✓ Yes, not tried | 0.5 |
| [`storage`](../guide/device.md#storage) | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, browser | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, tests | 0.1 |
| [`data_dir`, `cache_dir`](../guide/files.md#a-folder-for-your-own-files) | ✓ Yes, device | ✓ Yes, device | ✕ Impossible | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, tests | 0.1.2 |
| [`copy_to_clipboard`, `open_url`](../guide/device.md) | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, browser | ✓ Yes, not tried | ✓ Yes, tests | ✓ Yes, not tried | 0.1 |
| [`haptic`](../guide/device.md) | ✓ Yes, simulator | ✓ Yes, emulator | ◐ Partly, browser | ✕ Impossible | ✕ Impossible | ✕ Impossible | 0.1 |
| [Screens, sheets, dialogs, `routes`](../guide/navigation.md) | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, browser | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, tests | 0.1 |
| [Links that open the app](../guide/navigation.md#links-on-phones) | ◐ Partly, simulator | ◐ Partly, emulator | ✓ Yes, browser | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, not tried | 0.1.1 |
| [`window_title`, `before_close`](../guide/window.md#the-window) | ✕ Impossible | ✕ Impossible | – Not planned | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, tests | 0.5 |
| [`reduced_motion`](../guide/motion.md#less-motion) | ✓ Yes, not tried | ✓ Yes, emulator | ✓ Yes, not tried | ✓ Yes, not tried | ✓ Yes, not tried | ✓ Yes, not tried | 0.9 |
| [`set_theme`, dark mode](../guide/theme.md) | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, browser | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, tests | 0.1 |
| [Languages, from right to left too](../guide/languages.md) | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, browser | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, tests | 0.1.2 |
| [`#[native_module]` of your own](../guide/modules.md) | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, device | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, tests | 0.1 |

</div>

### Notes on the platform

- **`Sending::cancel` closes the connection**, Android: The request ends by itself, and its answer is thrown away.
- **`Sending::cancel` closes the connection**, Web: The request ends by itself, and its answer is thrown away.
- **`data_dir`, `cache_dir`**, iOS: Used on an iPhone 11 in an app from TestFlight, with 0.7 on December 29, 2026.
- **`data_dir`, `cache_dir`**, Android: Used on a phone with Android in the same app, with 0.7, as reported on January 2, 2027.
- **`data_dir`, `cache_dir`**, Web: Both are `None`: `std::fs` does not work in a browser. Use `storage`.
- **`haptic`**, Web: Where the browser can. Those from Apple cannot.
- **`haptic`**, Linux: A computer does not vibrate. The call does nothing.
- **`haptic`**, Windows: A computer does not vibrate. The call does nothing.
- **`haptic`**, macOS: A computer does not vibrate. The call does nothing.
- **Links that open the app**, iOS: A scheme of its own works. Domains were not tried with a real site.
- **Links that open the app**, Android: A scheme of its own works. Domains were not tried with a real site.
- **`window_title`, `before_close`**, iOS: An app on a phone has no window. The calls do nothing.
- **`window_title`, `before_close`**, Android: An app on a phone has no window. The calls do nothing.
- **`window_title`, `before_close`**, Web: The calls do nothing. The title of the tab is that of the screen.
- **`#[native_module]` of your own**, Web: Used in Brave on a phone with Android, with the version after 0.11.0 on January 2, 2027.

## The command

<div class="uxide-support">

| | iOS | Android | Web | Linux | Windows | macOS | Since |
|---|---|---|---|---|---|---|---|
| [`uxide run --watch`](commands.md) | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, browser | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, tests | 0.1 |
| [`uxide run --hot`](../guide/hot-reload.md) | ✓ Yes, simulator | ✓ Yes, emulator | ✓ Yes, browser | ✓ Yes, tests | ✓ Yes, tests | ✓ Yes, tests | 0.1 |
| [`uxide run --preview`](../guide/preview.md) | ◐ Partly, simulator | ◐ Partly, emulator | ✕ Impossible | – Not planned | – Not planned | – Not planned | 0.6 |
| [`uxide build`](../guide/ship.md) | ✓ Yes, device | ✓ Yes, emulator | ✓ Yes, browser | ✓ Yes, tests | ◐ Partly, tests | ◐ Partly, not tried | 0.1 |
| [`uxide submit`](../guide/ship.md) | ✓ Yes, device | ✓ Yes, not tried | ✕ Impossible | ✕ Impossible | – Not planned | ✓ Yes, not tried | 0.2 |

</div>

### Notes on the command

- **`uxide run --hot`**, iOS: Only in the simulator: a phone loads no new code.
- **`uxide run --hot`**, Web: The page loads again, and the app goes on with its state and its open screens. Since 0.6.
- **`uxide run --hot`**, Linux: Since 0.6.
- **`uxide run --hot`**, Windows: The new version starts in the place of the old one, and goes on with its state and its open screens. Since 0.8.
- **`uxide run --preview`**, iOS: Without native code of your own. Installing on an iPhone was not tried.
- **`uxide run --preview`**, Android: Without native code of your own.
- **`uxide run --preview`**, Web: Not needed: `uxide run web --phone` opens the page.
- **`uxide run --preview`**, Linux: The app runs on this computer anyway.
- **`uxide run --preview`**, Windows: The app runs on this computer anyway.
- **`uxide run --preview`**, macOS: The app runs on this computer anyway.
- **`uxide build`**, iOS: Signed for the App Store with a `team`, and installed from TestFlight on an iPhone 11, with 0.7 on December 29, 2026.
- **`uxide build`**, Windows: A folder and a `.zip`, and an installer with `--msi`, for the processor of the computer that builds it. Nothing has a signature.
- **`uxide build`**, macOS: An image was built and opened on one Mac. Signing with a team, notarization and the App Store were not tried: see [#156](https://github.com/k18k/uxide/issues/156).
- **`uxide submit`**, iOS: An app went to TestFlight, with 0.7 on December 29, 2026.
- **`uxide submit`**, Web: There is no store: [upload the folder](../guide/hosting.md).
- **`uxide submit`**, Linux: There is no single store. `uxide build gtk` makes the packages.
- **`uxide submit`**, Windows: Uxide makes no package for the Microsoft Store.

<!-- Made by scripts/support.py from docs/support.toml. Change that file, not this one. -->
