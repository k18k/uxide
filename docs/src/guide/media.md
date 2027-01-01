# Films, sounds, recordings and codes

This page shows how to play films and sounds, record from the microphone, scan codes and play Lottie animations. Since 0.2.

Its parts: [films](#show-a-film), [sounds](#a-player), [recording](#record), [QR codes](#scanning-codes) and [Lottie animations](#lottie-animations). Native code and permissions of each part are in an app only if it uses that part.

## Show a film

```rust
use uxide::prelude::*;

#[component]
fn Trailer() -> impl IntoView {
    ux! { Video { source: "https://example.com/film.mp4", controls: true, height: 220 } }
}
# uxide::headless::Headless::mount(Trailer);
```

| Property | |
|---|---|
| `source` | An address, one from [`asset`](web-view.md), or the `url` of a [`PickedFile`](files.md) |
| `player` | A [player](#a-player) of your own, instead of a `source` |
| `controls` | Buttons to play, to move through the film, to fill the screen and for [picture in picture](#picture-in-picture). Those of the system on iOS and in browsers; plain ones of Uxide on Android, with names in English for screen readers |
| `autoplay`, `muted`, `repeat` | A browser starts a film by itself only if it is `muted` |
| `cover` | Fills the space and loses the edges, instead of bars beside the picture |

It fills the space it gets, so give it a `height` or `grow`. For round corners put it into a `View` with `corner_radius`. While a film plays, the screen stays on.

Every platform plays MP4 with H.264 and AAC, MP3, M4A and WAV. A stream in parts (HLS, `.m3u8`) works on iOS and Android, and in some browsers. Your server has to give out parts of a file (`Accept-Ranges`), as nearly all do: without that Safari plays nothing.

### Picture in picture

With `controls`, a button puts the film into a small window that stays over other apps. In your app a sign stands in its place meanwhile, and the user can go on there. Android has this too. Since 0.3.

- Making the window large again brings the user back to your app, where the film goes on. So does a tap on the sign on Android.
- Closing the window stops the film.
- iOS offers it only to apps with `UIBackgroundModes = ["audio"]` under `[ios.info]` in `uxide.toml`.
- On Android the small window has buttons to pause and to skip 15 seconds. The button is not there on devices without such windows, or if the user has forbidden them to your app. Only apps with `controls` or `full_screen()` contain the code and the entry in the manifest.
- In browsers it is up to the browser: Chromium and Safari have it, and Firefox has a button of its own.

## A player

`player` plays a film or a sound, tells where it is, and does what you say:

```rust
use uxide::prelude::*;

#[component]
fn Lesson() -> impl IntoView {
    let film = player("https://example.com/lesson.mp4");
    let left = move || film.duration().map_or(0.0, |all| all - film.position());
    film.on_end(|| push("Quiz", || ux! { Text { "The first question" } }));
    ux! {
        View {
            Video { player: film, height: 220 }
            Button { on_click: move || film.toggle(), text: move || if film.is_playing() { "Pause" } else { "Play" } }
            Text { text: move || format!("{:.0} seconds left", left()) }
            if let PlayerState::Failed(reason) = film.state() {
                Text { color: Color::Danger, "{reason}" }
            }
        }
    }
}

let app = uxide::headless::Headless::mount(Lesson);
app.reply_native("Players.open", serde_json::json!({ "state": "playing", "position": 10, "duration": 60 }));
assert_eq!(app.texts(), ["50 seconds left"]);
```

- `play`, `pause`, `toggle`, `seek(seconds)`, `set_speed(1.5)`, `set_volume(0.5)`, `set_repeat(true)`, and `full_screen()` for a film.
- `load(address)` plays something else, such as the next song in `on_end`.
- Without a `Video` it is for sounds alone.
- It lives as long as the component that called `player`. For music that goes on while the user walks through the app, make it in the root component and hand it out with [`provide_context`](state.md#sharing-state).
- An iPhone ignores `set_volume` in browsers.

A player is heard also when the switch at the side of an iPhone is on silent, and stops the music of other apps. In a browser it needs a tap before the first sound.

### With the screen off

A player pauses when the user leaves the app. `keep_playing` lets it go on, and shows what plays on the lock screen, with buttons to pause and to skip 15 seconds:

```rust
use uxide::prelude::*;

#[component]
fn Episode() -> impl IntoView {
    let talk = player("https://example.com/episode-7.mp3");
    talk.keep_playing("Episode 7", "The Rust talk");
    ux! { Button { on_click: move || talk.toggle(), "Play" } }
}
# uxide::headless::Headless::mount(Episode);
```

iOS needs an entry in `uxide.toml`:

```toml
[ios.info]
UIBackgroundModes = ["audio"]
```

On Android a service keeps the app alive; its permissions are added by themselves, and Google Play asks in the Play Console what it is for. There is no picture yet.

`on_next` and `on_previous` add buttons for another title, which also work from headphones. A button is there only if you gave its function. Since 0.3.

```rust
use uxide::prelude::*;

const SONGS: [&str; 3] = ["Morning", "Noon", "Evening"];

#[component]
fn Album() -> impl IntoView {
    let (now, song) = (signal(0), player("https://example.com/Morning.mp3"));
    let play = move |number: usize| {
        now.set(number);
        song.load(format!("https://example.com/{}.mp3", SONGS[number]));
        song.keep_playing(SONGS[number], "Ada");
        song.play();
    };
    song.on_next(move || play((now.get() + 1) % SONGS.len()));
    song.on_previous(move || play((now.get() + SONGS.len() - 1) % SONGS.len()));
    ux! { Button { on_click: move || play(now.get()), text: move || format!("Play {}", SONGS[now.get()]) } }
}
let app = uxide::headless::Headless::mount(Album);
app.click("Play Morning");
app.reply_native("NowPlaying.button", ()); // the first one: next
assert_eq!(app.buttons(), ["Play Noon"]);
```

They stay when you `load` something else. An iPhone has room for one button on each side, so there `on_next` and `on_previous` take the places of those that skip 15 seconds.

## A short sound

`play_sound(asset("sent.mp3"))` plays once, over whatever else is playing. On an iPhone it is silent when the switch at its side says so; a player is not.

## Record

`record_audio()` asks for the microphone and starts. `stop()` gives a [`PickedFile`](files.md): play it, or send it in a `FormData`.

```rust
use uxide::prelude::*;
use uxide::recording::Recording;

#[component]
fn Memo() -> impl IntoView {
    let running = signal(None::<Recording>);
    let failed = |reason: String| alert("No recording", &reason);
    ux! {
        if running.with(|running| running.is_none()) {
            Button {
                on_click: async move || match record_audio().await {
                    Ok(recording) => running.set(Some(recording)),
                    Err(reason) => failed(reason),
                },
                "Record"
            }
        } else {
            Button {
                on_click: async move || {
                    let Some(recording) = running.get() else { return };
                    running.set(None);
                    match recording.stop().await {
                        Ok(memo) => Request::post("https://example.com/memos").send_form(FormData::new().file("memo", memo), |_| {}),
                        Err(reason) => failed(reason),
                    }
                },
                "Send"
            }
        }
    }
}
# uxide::headless::Headless::mount(Memo);
```

```toml
[ios.info]
NSMicrophoneUsageDescription = "Records your memos."
```

Phones write M4A, browsers WebM or MP4: look at `memo.mime`. A recording that nothing holds any more, such as after its screen has closed, stops and is thrown away. It runs only while the app is in front.

## Scanning codes

`Scanner::scan` fills the screen with the camera and answers with the first QR code or barcode. Since 0.3 also on Android. It has not been tried with the camera of a phone yet.

```rust
use uxide::prelude::*;
use uxide::scanning::Scanner;

async fn scan(ticket: Signal<String>) {
    match Scanner::scan("Point at the code on the ticket").await {
        Ok(Some(code)) => ticket.set(code.text),
        Ok(None) => {} // the user closed it
        Err(reason) => alert("No scanner", &reason),
    }
}
# uxide::headless::Headless::mount(|| { spawn(scan(signal(String::new()))); "" });
```

```toml
[ios.info]
NSCameraUsageDescription = "Reads the code on your ticket."
```

- **iOS** and **Android** read all the usual kinds, at any angle: `qr`, `ean13`, `ean8`, `code128`, `code39`, `code93`, `itf`, `upce`, `codabar`, `datamatrix`, `pdf417` and `aztec`.
- **Browsers:** those based on Chromium do on Android and on a Mac. Others answer with a reason.

`Scanner::scan_only("The back of the book", &["ean13", "ean8"])` passes over every other kind. Since 0.3.

The scanner asks for the camera itself. On Android the permission is added by itself too; to ask earlier, or to see what the user has answered, there is [`Permission::Camera`](permissions.md).

Android has no reader of codes of its own. An app that calls `Scanner` gets the library [ZXing](https://github.com/zxing/zxing) for it, which makes it about 0.5 MB larger. Its license is Apache 2.0: name it where your app lists the software of others, such as "ZXing, © ZXing authors, Apache License 2.0", with the [text of the license](https://www.apache.org/licenses/LICENSE-2.0.txt).

Always leave a way to type the code.

## Frames of your own

For video calls, and for whatever makes its pictures itself: `CameraVideo` gives the frames of a camera to Rust, and `VideoFrames` shows frames from Rust. Both on iOS and Android.

```rust
use uxide::prelude::*;
use uxide::video::{CameraVideo, VideoFeed, VideoFrames};

#[component]
fn Call(friend: VideoFeed) -> impl IntoView {
    let camera = signal(None::<CameraVideo>);
    spawn(async move {
        // On the thread of the camera: hand the frame to your encoder.
        let started = CameraVideo::start(true, |_frame| {}).await;
        match started {
            Ok(running) => camera.set(Some(running)),
            Err(reason) => alert("No camera", &reason),
        }
    });
    ux! {
        View {
            grow: 1,
            VideoFrames { feed: friend, grow: 1, label: "Ola" }
            if let Some(camera) = camera.get() {
                VideoFrames { feed: camera.feed(), mirrored: true, height: 150, label: "You" }
            }
        }
    }
}
# let app = uxide::headless::Headless::mount(|| ux! { Call { friend: VideoFeed::new() } });
# app.reply_native("Camera.start", serde_json::Value::Null);
# assert_eq!(app.natives().len(), 2);
```

What arrives from a decoder goes to `feed.show(frame)`, from any thread, as I420: brightness and two colors, and how far the picture has to be turned. The screen always takes the newest one. `feed.clear()` takes it away. The camera stops when nothing holds the `CameraVideo` any more. To go from the front to the back, start the other one: it takes the place of the first.

The iOS simulator has no camera, so `CameraVideo` gives a picture to try with there: blue for the front and green for the back, with a bar that moves and a light corner at the top left. For the sound see [the call itself](push.md#the-call-itself).

### Show the screen to others

`ScreenVideo` gives the same frames of the screen, for a call or for help from afar:

```rust
use uxide::prelude::*;
use uxide::video::ScreenVideo;

#[component]
fn Share() -> impl IntoView {
    let screen = signal(None::<ScreenVideo>);
    let share = move || spawn(async move {
        // On a thread of its own: hand the frame to your encoder.
        match ScreenVideo::start(|_frame| {}).await {
            Ok(started) => {
                started.on_end(move || screen.set(None));
                screen.set(Some(started));
            }
            Err(reason) => alert("Your screen is not shown", &reason),
        }
    });
    ux! {
        if screen.get().is_some() {
            Button { on_click: move || screen.set(None), "Stop" }
        } else {
            Button { on_click: share, "Show my screen" }
        }
    }
}
# let app = uxide::headless::Headless::mount(Share);
# app.click("Show my screen");
# app.reply_native("Screen.start", serde_json::Value::Null);
# app.click("Stop");
# app.click("Show my screen");
```

- **Android** shows the whole screen, also other apps, or one app that the user chooses. It asks each time. Google Play wants you to declare the service for it, of the type `mediaProjection`.
- **iOS** shows only your app, and nothing while another one is in front. In the simulator the app draws its screen itself, ten times each second.
- It stops when nothing holds the `ScreenVideo` any more. `on_end` runs when it ends without you: the user stops it in the status bar of Android, or the system does.
- The longer side has at most 1280 points, and a frame is never turned: after the phone was turned, the next ones have another size. While nothing changes on the screen, no new frames may come, so let your encoder repeat the last one.

## Lottie animations

Designers hand over small animations as Lottie files: a tick after a payment, an empty list that waves. `Lottie` plays them. Since 0.3. It has not been tried on a phone yet.

```rust
use uxide::prelude::*;

#[component]
fn Paid(orders: Signal<bool>) -> impl IntoView {
    ux! {
        Lottie {
            source: asset("success.json"),
            height: 160,
            label: "Paid",
            on_end: move || orders.set(true),
        }
    }
}

let orders = signal(false);
let app = uxide::headless::Headless::mount(move || ux! { Paid { orders: orders } });
// A test has no player, so it says itself what happens.
app.native_event("Lottie", serde_json::json!({ "ended": true }));
assert!(orders.get());
```

| Property | | Reactive |
|---|---|---|
| `source` | An address, or one from [`asset`](web-view.md): a Lottie file in JSON, or a `.lottie` file. An empty one shows nothing | yes |
| `playing` | `true` without it. `false` pauses, and `true` goes on, or starts again after the end | yes |
| `speed` | 1 is the speed of the file | yes |
| `progress` | From 0 to 1: goes to this place whenever it changes | yes |
| `repeat` | Starts again at the end | |
| `cover` | Fills the space and loses the edges, instead of showing all of it in the middle | |
| `label` | What a screen reader says. Without it the animation is decoration, and is left out | yes |
| `still`, `ignore_reduced_motion` | For [people who want less motion](#less-motion) | |
| `on_end` | Runs at the end, not with `repeat` | |
| `on_error` | `\|reason\| …`: the file cannot be loaded or shown. Without it a message over the app says so | |

It fills the space it gets, so give it a `height` or `grow`.

With `playing: false` your app moves the picture, such as for a download:

```rust
use uxide::prelude::*;

#[component]
fn Download(done: Signal<f64>) -> impl IntoView {
    ux! { Lottie { source: asset("download.json"), playing: false, progress: done, height: 120 } }
}
# uxide::headless::Headless::mount(|| ux! { Download { done: signal(0.5) } });
```

### Less motion

People can ask their system for less motion. For them the animation does not move: they see its end, and `on_end` runs at once, so what comes next does not wait. One that repeats shows its middle. `still: 0.3` picks another place, and `ignore_reduced_motion: true` plays anyway, for an animation that explains something by moving.

### What the file may contain

- **Pictures** must be in the file: let the designer export them inside the JSON, or as `.lottie`. A picture that is missing is an error with its name.
- **`.lottie` files** work on every platform. Of several animations in one file the active one plays, or the first. Their themes and state machines mean nothing here. In browsers this needs Safari 16.4, Firefox 113 or Chrome 103.
- **Texts** use the [fonts of your app](theme.md) by the name in the file, and otherwise a font of the system, which differs. Shapes instead of texts look the same everywhere.
- **Expressions** of After Effects do not run. Let the designer bake them into keyframes.

The three players are not the same code, so look at a new file on each platform. [This table](https://github.com/airbnb/lottie/blob/master/supported-features.md) lists what each can draw.

### What it adds to your app

The element brings a library of others, and only into an app that uses it:

| | Library | Size | License |
|---|---|---|---|
| iOS | [lottie-ios](https://github.com/airbnb/lottie-ios) 4.6.1 | 2.3 MB, 0.9 MB compressed | Apache 2.0, with parts under MIT (ZIPFoundation, LRUCache) |
| Android | [lottie-android](https://github.com/airbnb/lottie-android) 6.7.1, Okio 1.17.6, AndroidX Core 1.9.0 and what that needs | 0.8 MB in the APK | Apache 2.0 |
| Web | [lottie-web](https://github.com/airbnb/lottie-web) 5.13.0 | 41 KB with Brotli, loaded with the first animation | MIT |

Name the libraries for iOS and Android with their licenses where your app lists such things. The file for the web contains its license.

The first build for iOS downloads 55 MB. AndroidX Core adds a permission to the manifest that only the app itself can use, `DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION`. If your app needs another version of a library, name it under [`[[ios.package]]` or `dependencies`](../reference/config.md) in `uxide.toml`, and that one is taken. After you add the first `Lottie`, start `uxide run --hot` again: hot reload cannot bring a library along.
