# Measurements

This page compares the same small app in Uxide and in Expo: start, size, memory, scrolling and build time. A script measures it that you can run too. The app lives in [`bench/compare/`](https://github.com/k18k/uxide/tree/main/bench/compare): a list of 1,000 rows with pictures, a form and two charts, in three native tabs. Both use the same pictures and data, and what each documentation recommends: `List` and `Canvas` here, [FlashList](https://docs.expo.dev/versions/latest/sdk/flash-list/), `expo-image`, `react-native-svg` and native tabs there. All are release builds, Expo's with Hermes.

**Nobody has measured it on real phones yet** ([#156](https://github.com/k18k/uxide/issues/156)). The numbers on this page come from a simulator and an emulator. If you have an iPhone or a cheap Android phone, your results are welcome as a pull request.

## Run it

You need what `uxide doctor` asks for, Python 3 and a version of Node that Expo supports. No Expo account: nothing signs in anywhere, and telemetry is off. Leave the phone unlocked and the computer alone, close other programs, and plug both in. Turn low power mode off on both: on this Mac it made the starts in the emulator almost three times as long. The table says how the computer got its power.

An Android phone with USB debugging:

```bash
bench/compare/measure.py android
```

An iPhone in developer mode, with the id of your Apple team for signing:

```bash
bench/compare/measure.py ios --team ABCDE12345
```

Each took about 20 minutes here. A phone may need longer, and an iPhone about half an hour more for scrolling: the test tool of Xcode waits after every fling until the list stands still. `--device` names a phone when there are several, or a running emulator or simulator. `--only start,memory` measures only a part, and `--help` lists the rest. The raw numbers and the table are written to `bench/compare/results/`.

The first run downloads the packages of the Expo app into its folder, and what Gradle and CocoaPods need. Both apps are removed from the phone at the end.

## How each number is taken

| | Android | iOS |
|---|---|---|
| **First usable screen** | From the moment the system logs that it opens the app | From just before a UI test taps the icon |
| **Download** | The APK for one architecture, each file compressed. Google Play sends about that | The app without symbols and without pictures for other screens, each file compressed. The App Store encrypts the code, which makes it larger |
| **Installed** | The APK as it is on the phone, without the code that Android compiles from it | The files of the app |
| **Memory** | `dumpsys meminfo` after 60 seconds on the list: PSS, which counts shared memory in part | `XCTMemoryMetric` after 60 seconds on the list |
| **Late frames** | `dumpsys gfxinfo`, while `input swipe` flings the list from the first to the last row | `XCTHitchMetric` and the scrolling metric of XCTest, with the same flings. Only on a phone |
| **From saving to seeing** | The script saves the file with another color and watches one pixel | The same, in a simulator only |
| **Clean build** | Everything that a build has made is deleted, downloads stay. `uxide build android`; `expo prebuild` and Gradle for the same three architectures. No Gradle runs already | `uxide build ios`; `expo prebuild` with CocoaPods, and Xcode. Not signed |

**The start ends the same way in both apps.** When the first picture of the list has loaded, the app waits for the next frame and writes the time on its screen, "Ready at …". The script reads that text as a screen reader would. Screen recordings on the emulator showed the pictures and that text in the same frame, in both apps.

- Every start is a cold one: the app was stopped before. The apps take turns, so that a busy moment does not hit only one. On iOS the first start of each is not counted.
- On Android both apps are used for some minutes first. Then the system compiles what they have used, as it does overnight, and all the starts after that count. Without that, the first starts after an installation tell more about Android than about the app. Expo brings a list of such code with the app and Uxide does not, so Expo has an advantage right after an installation that these numbers do not show.
- On iOS the number includes the tap itself, about 0.2 seconds, the same for both. In a simulator there is a second one from the start of the process.
- The table has the median, and the smallest and the largest value.

What the numbers do not say:

- **Empty rows.** React Native fills rows on another thread. When it is late, rows are blank for a moment, and no frame counts as late.
- **Hitches in a simulator.** It does not report any.
- **Changes on an iPhone.** Expo loads them there too. Uxide cannot, so there is nothing to compare.
- **The web.** The apps are for phones.
- **Large apps.** This one is small. How the two grow with an app is another question.

## An emulator and a simulator on a Mac, not phones

These numbers show that the scripts work, and roughly where the differences are. **They are not results of phones and must not be quoted as such:** a Mac is many times faster than a cheap phone, its simulator runs iOS code on the processor of the Mac, and the emulator draws without a graphics chip. Compare the two columns, not a value with one from elsewhere.

Taken on 27 December 2026 on an Apple M6 with 32 GB, macOS 27.2, on mains power, with Uxide at commit `ad2352d` (after 0.2.0), Expo SDK 58.1.5, React Native 0.88.2, FlashList 2.3.3 and Rust 1.100. Each clean build was timed once. The load of the computer, with the script's own builds in it, was between 1.4 and 16.6 on 12 cores. Raw numbers: [Android](https://github.com/k18k/uxide/blob/main/bench/compare/results/2026-12-27-android-emulator.json), [iOS](https://github.com/k18k/uxide/blob/main/bench/compare/results/2026-12-27-ios-simulator-of-iphone-17.json).

### Android 17, emulator with 4 GB

| | Uxide | Expo |
|---|---|---|
| First usable screen | 226 ms (196–353) | 271 ms (241–334) |
| First frame, may be empty | 226 ms (195–339) | 190 ms (140–335) |
| Download, estimated | 2.3 MB | 14.5 MB |
| Installed | 3.1 MB | 33.8 MB |
| Memory after a minute (PSS) | 48.1 MB | 76.9 MB |
| Late frames, 1,000 rows | 2.39 % | 2.1 % |
| Time for a frame, 50th percentile | 17 ms | 17 ms |
| Time for a frame, 95th percentile | 25 ms | 25 ms |
| Flings to the last row | 20 | 50 |
| From saving to seeing, state kept | 0.7 s (0.7–0.7) | 0.3 s (0.2–0.3) |
| From saving to seeing, app restarted | 2.9 s (2.9–3.0) | – |
| Clean release build | 32 s (32–32) | 160 s (160–160) |

### iOS 27.3, simulator of an iPhone 17

| | Uxide | Expo |
|---|---|---|
| First usable screen | 960 ms (934–1109) | 1084 ms (1066–1214) |
| The same from the start of the process | 780 ms (763–796) | 897 ms (895–913) |
| Download, estimated | 1.5 MB | 11.8 MB |
| Installed | 2.4 MB | 39.2 MB |
| Memory after a minute | 29.8 MB | 50.4 MB |
| From saving to seeing, state kept | 0.6 s (0.6–0.9) | 0.2 s (0.2–0.2) |
| From saving to seeing, app restarted | 6.2 s (6.0–6.5) | – |
| Clean release build | 24 s (24–24) | 108 s (108–108) |

### Where Expo is ahead

- **A saved change is on the screen in 0.2 to 0.3 seconds, with Uxide in 0.6 to 0.7.** Metro sends a piece of JavaScript; Uxide compiles Rust and loads a library.
- **On an iPhone Expo loads changes too.** Uxide does so only in the simulator.
- **Android draws something sooner**, 190 against 226 ms. That frame does not have the list yet: it is there after 271 ms, in Uxide after 226.
- **Frames that are late while scrolling** are about the same: 2.1 % with Expo, 2.4 % with Uxide.

### Where Uxide is ahead

The app is smaller to download (2.3 against 14.5 MB on Android, 1.5 against 11.8 MB on iOS), takes less memory, shows the list sooner (by about 45 ms in the emulator and 125 ms in the simulator) and is built from nothing in about a quarter of the time or less.

One fling moves the list much further in Uxide on Android: 20 of them reach the last row, in Expo 50. The two handle a fling differently, so the frames are counted over the same rows but not at the same speed.

## What watches over it

- `scripts/size.sh` checks the smallest app on every push.
- `bench/compare/size.py` builds the whole app of this page once a week, for Android and for iOS, and fails when its download has grown over a limit.
- **Nothing checks the start time by itself.** The machines of GitHub are shared, and an emulator there has no graphics chip. Even here, on a calm machine and with nothing changed, single starts in the emulator took between 196 and 353 ms. A check would either cry wolf or notice nothing. Run `measure.py` with `--only start` before a release instead.
