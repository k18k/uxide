//! Films, sound and the camera.

use uxide::prelude::*;
use uxide::recording::Recording;
use uxide::scanning::Scanner;

use crate::checks::{Absent, Card, Said};

pub const ROWS: &[&str] = &[
    "`Video`",
    "Picture in picture",
    "`player`, `play_sound`",
    "`keep_playing` and the buttons on the lock screen",
    "`record_audio`",
    "`pick_photo`",
    "`take_photo`",
    "`Scanner`: QR codes and barcodes",
    "`Lottie`",
    "`VideoFrames`",
    "Frames of the screen, `ScreenVideo`",
];

#[component]
pub fn Films() -> impl IntoView {
    let film = player(asset("film.mp4"));
    let song = player(asset("film.mp4"));
    let tones = player(asset("film.mp4"));
    let (kept, photo) = (signal(false), signal(None::<PickedFile>));
    let keep = move || {
        song.set_repeat(true);
        song.keep_playing("Four tones", "Uxide");
        kept.set(true);
        song.play();
    };
    ux! {
        Card {
            row: ROWS[0],
            how: "It plays with sound, can be wound, and fills the screen. The time below follows.",
            Video { player: film, controls: true, height: 200 }
            Text { text: move || format!("{:.1} of {:.1} s", film.position(), film.duration().unwrap_or_default()) }
        }
        Card {
            row: ROWS[1],
            how:
                "Play the film above and press its button for a small window. Go to another app: the film stays there.",
            Text { color: Color::SecondaryText, "With the buttons of the film above" }
        }
        Card {
            row: ROWS[2],
            how: "The first button makes a short sound. The second one plays four tones, and stops them.",
            Row {
                gap: 12,
                Button { on_click: || play_sound(asset("ping.m4a")), "Ping" }
                Button {
                    on_click: move || tones.toggle(),
                    text: move || if tones.is_playing() { "Stop the tones" } else { "Play the tones" },
                }
            }
        }
        Card {
            row: ROWS[3],
            how: "Press Play and lock the phone. It goes on, with its title and buttons on the lock screen.",
            Row {
                gap: 12,
                Button {
                    on_click: move || if kept.get() { song.toggle() } else { keep() },
                    text: move || if song.is_playing() { "Pause" } else { "Play" },
                }
            }
        }
        Card { row: ROWS[4], how: "Record, say something, stop: you hear yourself.", Memo {} }
        Card {
            row: ROWS[5],
            how: "Only the photo that you choose comes into the app, upright.",
            Button { on_click: move || pick_photo(move |file| photo.set(Some(file))), "Choose a photo" }
            Photo { file: photo }
        }
        Card { row: ROWS[6], how: "It appears here, upright, however you held the phone.", Camera {} }
        Card {
            row: ROWS[7],
            how: "Any QR code, also turned and in poor light. Then the barcode of a book, where a QR code has to be passed over.",
            Scan {}
        }
        Card {
            row: ROWS[8],
            how: "A green disc grows, and a tick draws itself. \"Again\" plays it once more.",
            Animation {} else { Absent {} }
        }
        Card {
            row: ROWS[9],
            how: "Your camera, frame by frame through Rust, upright also when you turn the phone. In gray: the colors are taken away on the way.",
            Frames {} else { Absent {} }
        }
        Card {
            row: ROWS[10],
            how: "After a question of the system the app films the screen and shows it here. Share only one app, where the system offers it.",
            Mirror {} else { Absent {} }
        }
    }
}

#[component]
fn Photo(file: Signal<Option<PickedFile>>) -> impl IntoView {
    ux! {
        if let Some(file) = file.get() { Image { source: file.url, height: 180, corner_radius: 10, alt: "Your photo" } }
    }
}

#[component]
fn Camera() -> impl IntoView {
    let photo = signal(None::<PickedFile>);
    ux! {
        Button { on_click: move || take_photo(move |file| photo.set(Some(file))), "Take a photo" }
        Photo { file: photo }
    }
}

#[component]
fn Memo() -> impl IntoView {
    let (running, said) = (signal(None::<Recording>), signal(String::new()));
    let sound = player("");
    let press = async move || match running.get_untracked() {
        None => match record_audio().await {
            Ok(recording) => {
                said.set(String::new());
                running.set(Some(recording));
            }
            Err(reason) => said.set(reason),
        },
        Some(recording) => {
            running.set(None);
            match recording.stop().await {
                Ok(memo) => {
                    said.set(format!("{} bytes, {}", memo.size, memo.mime));
                    sound.load(memo.url);
                    sound.play();
                }
                Err(reason) => said.set(reason),
            }
        }
    };
    ux! {
        Button {
            on_click: async move || press().await,
            text: move || if running.get().is_some() { "Stop and play" } else { "Record" },
        }
        Said { text: said }
    }
}

#[component]
fn Scan() -> impl IntoView {
    let said = signal(String::new());
    let tell = move |found: Result<Option<uxide::scanning::ScannedCode>, String>| {
        said.set(match found {
            Ok(Some(code)) => format!("{}: {}", code.kind, code.text),
            Ok(None) => "closed".into(),
            Err(reason) => reason,
        })
    };
    ux! {
        Row {
            gap: 12,
            Button { on_click: async move || tell(Scanner::scan("Point at a QR code").await), "QR code" }
            Button {
                on_click:
                    async move || tell(Scanner::scan_only("Point at the back of a book", &["ean13", "ean8"]).await),
                "Barcode"
            }
        }
        Said { text: said }
    }
}

#[component(not(gtk, windows))]
fn Animation() -> impl IntoView {
    let round = signal(0);
    ux! {
        // Another key is another element, which begins at its start.
        for number in [round.get()] { key: number, Lottie { source: asset("done.json"), height: 120, label: "Done" } }
        Button { on_click: move || round.update(|round| *round += 1), "Again" }
    }
}

#[component(ios, android)]
fn Frames() -> impl IntoView {
    use uxide::video::{CameraVideo, VideoFeed, VideoFrame};
    let (camera, front, gray) = (signal(None::<CameraVideo>), signal(true), signal(false));
    let (said, feed) = (signal(String::new()), VideoFeed::new());
    let shown = feed.clone();
    let start = async move || {
        let (to, without) = (feed.clone(), gray.get_untracked());
        // One after the other: two cameras at once are more than many phones can do.
        camera.set(None);
        let run = move |frame: &std::sync::Arc<VideoFrame>| {
            let mut frame = VideoFrame::clone(frame);
            if without {
                frame.u.fill(128);
                frame.v.fill(128);
            }
            to.show(frame);
        };
        match CameraVideo::start(front.get_untracked(), run).await {
            Ok(running) => camera.set(Some(running)),
            Err(reason) => said.set(reason),
        }
    };
    ux! {
        VideoFrames { feed: shown, height: 260, mirrored: front, label: "Your camera" }
        Row {
            gap: 12,
            wrap: true,
            align: Align::Center,
            Button { on_click: async move || start().await, "Start" }
            Button { on_click: move || camera.set(None), "Stop" }
            Checkbox { value: front, "Front" }
            Checkbox { value: gray, "Gray" }
        }
        Said { text: said }
    }
}

#[component(ios, android)]
fn Mirror() -> impl IntoView {
    use uxide::video::ScreenVideo;
    let (screen, said) = (signal(None::<ScreenVideo>), signal(String::new()));
    let start = async move || match ScreenVideo::start(|_| {}).await {
        Ok(running) => {
            running.on_end(move || {
                said.set("The system has ended it".into());
                screen.set(None);
            });
            said.set(String::new());
            screen.set(Some(running));
        }
        Err(reason) => said.set(reason),
    };
    ux! {
        if let Some(screen) = screen.get() {
            VideoFrames { feed: screen.feed(), height: 260, whole: true, label: "This screen" }
        }
        Row {
            gap: 12,
            Button { on_click: async move || start().await, "Share the screen" }
            Button { on_click: move || screen.set(None), "Stop" }
        }
        Said { text: said }
    }
}
