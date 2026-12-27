# The same app in Uxide and in Expo

Two small apps with the same look and the same data, and scripts that measure them: [`uxide/`](uxide/src/lib.rs) and [`expo/`](expo/src/app). A list of 1,000 rows with pictures, a form and two charts, in three native tabs.

```bash
bench/compare/measure.py android
bench/compare/measure.py ios --team ABCDE12345
```

Each command builds both apps, measures them on the connected phone and writes the raw numbers and a table into [`results/`](results). [The documentation](../../docs/src/contributing/measurements.md) says what you need, how each number is taken, and what came out.

| | |
|---|---|
| `measure.py` | The command, and the table |
| `android.py`, `ios.py`, `common.py` | The measurements |
| `touch/` | A UI test for Xcode, which taps, scrolls and reads the metrics of iOS |
| `pictures.py` | Makes the pictures and the icon, the same for both apps |
| `size.py` | Fails when the Uxide app has grown; runs every week |

## Rules

- A change to one app needs the same change to the other. `cargo test` and `npm run check` test them.
- Each side is written as its documentation says. Whoever knows how to make the Expo app faster without tricks: please do.
- The Expo app has the versions of Expo's default template, without the packages it does not need, and with FlashList and `react-native-svg`. `react-native-reanimated`, `react-native-gesture-handler` and `react-native-worklets` are there because `expo-router` asks for them.
- `overrides` in `expo/package.json` takes newer versions of four small packages that Expo and `react-native-svg` bring along, because the older ones have known security problems. The app itself does not call them. Remove an entry when its package is up to date without it.
- Nothing here is part of Uxide or of an app made with it. The packages in `expo/package.json` are under the MIT license, TypeScript under Apache-2.0. An app made with them has to ship the license texts of what is in it, also of the libraries they bring along.
- No account is needed. Expo's telemetry is off.
