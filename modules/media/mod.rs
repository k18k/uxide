//! Films and sounds: a [`Player`], the element [`Video`] that shows one, and
//! [`play_sound`] for short ones.
//!
//! ```
//! use uxide::prelude::*;
//!
//! #[component]
//! fn Episode() -> impl IntoView {
//!     let talk = player("https://example.com/episode-7.mp3");
//!     talk.keep_playing("Episode 7", "The Rust talk"); // also with the screen off
//!     ux! {
//!         View {
//!             Button { on_click: move || talk.toggle(), text: move || if talk.is_playing() { "Pause" } else { "Play" } }
//!             Button { on_click: move || talk.seek(talk.position() + 30.0), "30 seconds on" }
//!             Text { text: move || format!("{:.0} s", talk.position()) }
//!         }
//!     }
//! }
//! # let app = uxide::headless::Headless::mount(Episode);
//! # app.reply_native("Players.open", uxv::json!({ "state": "playing", "position": 12.4, "duration": 60 }));
//! # assert_eq!(app.texts(), ["12 s"]);
//! ```

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use uxide_macros::native_module;
use uxv::{Json, json};

use crate::context::Context;
use crate::module::{Cancel, ElementRef};
use crate::prop::IntoProp;
use crate::reactive::{Signal, on_cleanup, signal, untrack};
use crate::view::{Appear, Frame, IntoView, Native, Node, Prop, frame_methods, frame_number};

#[cfg(uxide_gtk)]
mod gtk;
#[cfg(uxide_windows)]
mod windows;

#[native_module(ios = "UxidePlayers", android = "dev.uxide.Players", web = "UxidePlayers", gtk = gtk, windows = windows, mac)]
trait Players {
    /// Loads a film or a sound, and reports `{"state", "position", "duration"}`
    /// or `{"error"}` until it is cancelled, which also stops it.
    fn open(id: u64, url: String) -> Events<Json<'static>>;
    /// `what` is play, pause, seek, volume, rate, repeat or full.
    fn act(id: u64, what: String, value: f64);
    fn sound(url: String);
}

#[native_module(ios = "UxideNowPlaying", android = "dev.uxide.NowPlaying", web = "UxideNowPlaying", gtk = gtk::remote, windows = windows::remote, mac)]
trait NowPlaying {
    fn show(id: u64, title: String, artist: String);
    /// Shows the button `next` or `previous`, and reports each press.
    fn button(id: u64, name: String) -> Events<()>;
}

/// Picture in picture. iOS and browsers have it in their own controls.
#[cfg(any(target_os = "android", target_os = "wasi"))]
#[native_module(android = "dev.uxide.SmallWindow")]
trait SmallWindow {
    /// Puts its button into the controls that are made from now on.
    fn offer();
}

/// Only what shows controls calls this, so that an app without them has neither
/// the code nor the entry in the manifest.
fn offer_small_window() {
    #[cfg(target_os = "android")]
    SmallWindow::offer().run();
    #[cfg(target_os = "wasi")]
    SmallWindow::offer().or(|| ()).run();
}

/// What a [`Player`] is doing.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum PlayerState {
    /// Waiting for the network, before the start or in the middle.
    #[default]
    Loading,
    Paused,
    Playing,
    /// It has come to its end. `play` starts it again.
    Ended,
    Failed(String),
}

type Handler = Rc<dyn Fn()>;

/// What the app has set, for the next source too.
#[derive(Clone, Default)]
struct Settings {
    volume: Option<f64>,
    speed: Option<f64>,
    repeat: Option<bool>,
    /// Tells the lock screen again. Only here is `NowPlaying` named, so that an app
    /// without [`Player::keep_playing`] does not contain it.
    keep_playing: Option<Handler>,
    /// Each asks for a button on the lock screen again.
    buttons: Vec<Handler>,
}

/// See [`crate::patches::inside::count_from`].
pub(crate) fn count_from(first: u32) {
    NEXT.set(u64::from(first));
}

thread_local! {
    static NEXT: Cell<u64> = const { Cell::new(1) };
    /// What stops each of them, and what listens to its buttons.
    static OPEN: RefCell<Vec<(u64, Cancel)>> = const { RefCell::new(Vec::new()) };
}

/// Plays one film or sound. Made by [`player`]. Copy it freely.
#[derive(Clone, Copy)]
pub struct Player {
    id: u64,
    state: Signal<PlayerState>,
    position: Signal<f64>,
    duration: Signal<Option<f64>>,
    ended: Signal<Vec<Handler>>,
    /// Changes with every source, so that a [`Video`] shows the new one.
    source: Signal<u32>,
    settings: Signal<Settings>,
}

/// A player for a film or a sound: an address on the web, one from
/// [`asset`](crate::asset), or the `url` of a [`PickedFile`](crate::PickedFile).
/// It starts to load, and plays when you say so. An empty text is a player without anything, until
/// [`load`](Player::load) brings it: for a recording that the user still has to make.
///
/// It lives as long as the component that calls this. For music that goes on
/// while the user walks through the app, make it in the root component and hand it
/// out with `provide_context`.
///
/// Every platform plays MP4 with H.264 and AAC, MP3, M4A and WAV. A stream in parts
/// (HLS, `.m3u8`) works on iOS and Android and in some browsers.
#[track_caller]
pub fn player(source: impl Into<String>) -> Player {
    let player = Player {
        id: NEXT.replace(NEXT.get() + 1),
        state: signal(PlayerState::Loading),
        position: signal(0.0),
        duration: signal(None),
        ended: signal(Vec::new()),
        source: signal(0),
        settings: signal(Settings::default()),
    };
    player.load(source);
    on_cleanup(move || player.close());
    player
}

impl Player {
    /// Plays something else from now on, as loud and as fast as before.
    pub fn load(&self, source: impl Into<String>) {
        self.close();
        self.state.set(PlayerState::Loading);
        self.position.set(0.0);
        self.duration.set(None);
        let source = source.into();
        if source.is_empty() {
            self.state.set(PlayerState::Paused);
            return self.source.update(|count| *count += 1);
        }
        let player = *self;
        let cancel = Players::open(self.id, source).listen(move |event| player.hear(&event));
        OPEN.with_borrow_mut(|open| open.push((self.id, cancel)));
        let Settings { volume, speed, repeat, keep_playing, buttons } = self.settings.get_untracked();
        let numbers =
            [("volume", volume), ("rate", speed), ("repeat", repeat.map(|repeat| f64::from(u8::from(repeat))))];
        for (what, value) in numbers {
            if let Some(value) = value {
                self.act(what, value);
            }
        }
        // The buttons first: then the lock screen has them from the start.
        buttons.iter().chain(&keep_playing).for_each(|run| run());
        self.source.update(|count| *count += 1);
    }

    fn close(&self) {
        // The app may be closing, and its lists be gone.
        let closed = OPEN.try_with(|open| {
            let (own, others) = open.take().into_iter().partition::<Vec<_>, _>(|(id, _)| *id == self.id);
            open.replace(others);
            own
        });
        closed.into_iter().flatten().for_each(|(_, cancel)| cancel());
    }

    fn hear(&self, event: &Json<'_>) {
        if !self.state.is_alive() {
            return;
        }
        let state = match (event["error"].as_text(), event["state"].as_text()) {
            (Some(reason), _) => PlayerState::Failed(reason.to_string()),
            (_, Some("playing")) => PlayerState::Playing,
            (_, Some("paused")) => PlayerState::Paused,
            (_, Some("ended")) => PlayerState::Ended,
            _ => PlayerState::Loading,
        };
        if let Some(position) = event["position"].as_number::<f64>()
            && self.position.get_untracked() != position
        {
            self.position.set(position);
        }
        let duration = event["duration"].as_number::<f64>().filter(|duration| *duration > 0.0);
        if duration.is_some() && self.duration.get_untracked() != duration {
            self.duration.set(duration);
        }
        if self.state.get_untracked() != state {
            let has_ended = state == PlayerState::Ended;
            self.state.set(state);
            if has_ended {
                self.ended.get_untracked().iter().for_each(|run| run());
            }
        }
    }

    fn act(&self, what: &str, value: f64) {
        Players::act(self.id, what, value).run();
    }

    /// Plays, from the start if it has ended. In a browser it needs a tap first,
    /// unless the volume is 0.
    pub fn play(&self) {
        self.act("play", 0.0);
    }

    pub fn pause(&self) {
        self.act("pause", 0.0);
    }

    /// Plays or pauses.
    pub fn toggle(&self) {
        if untrack(|| self.is_playing()) { self.pause() } else { self.play() }
    }

    /// Goes to a place, in seconds from the start.
    pub fn seek(&self, seconds: f64) {
        self.act("seek", seconds.max(0.0));
    }

    /// From 0 to 1, beside the volume that the user has set on the device. An iPhone
    /// ignores it in browsers.
    pub fn set_volume(&self, volume: f64) {
        let volume = volume.clamp(0.0, 1.0);
        self.settings.update(|own| own.volume = Some(volume));
        self.act("volume", volume);
    }

    /// How fast it plays: 1 is the usual speed. Voices keep their height.
    pub fn set_speed(&self, speed: f64) {
        let speed = speed.clamp(0.25, 4.0);
        self.settings.update(|own| own.speed = Some(speed));
        self.act("rate", speed);
    }

    /// Whether it starts again at the end.
    pub fn set_repeat(&self, repeat: bool) {
        self.settings.update(|own| own.repeat = Some(repeat));
        self.act("repeat", f64::from(u8::from(repeat)));
    }

    /// Shows the film on the whole screen, with controls, until the user closes it.
    pub fn full_screen(&self) {
        offer_small_window();
        #[cfg(uxide_gtk)]
        gtk::know(*self);
        self.act("full", 0.0);
    }

    /// What it is doing. Reactive.
    pub fn state(&self) -> PlayerState {
        self.state.get()
    }

    /// Whether it plays, or will as soon as enough is loaded. Reactive.
    pub fn is_playing(&self) -> bool {
        self.state.with(|state| *state == PlayerState::Playing)
    }

    /// The place in seconds from the start. Reactive: it changes about four times
    /// a second.
    pub fn position(&self) -> f64 {
        self.position.get()
    }

    /// The length in seconds, once it is known. Reactive. A live stream has none.
    pub fn duration(&self) -> Option<f64> {
        self.duration.get()
    }

    /// Runs each time it comes to its end.
    pub fn on_end(&self, run: impl Fn() + 'static) {
        let run: Handler = Rc::new(Context::bind(run));
        self.ended.update(|all| all.push(run));
    }

    /// Goes on while the screen is off or another app is in front, and shows what
    /// is playing on the lock screen, with buttons to pause and to skip. Without this
    /// it pauses when the user leaves the app.
    ///
    /// iOS needs `UIBackgroundModes = ["audio"]` under `[ios.info]` in
    /// `uxide.toml`. Android gets what it needs by itself, and Google Play asks you
    /// to declare the service that plays. Call it again when another title begins.
    pub fn keep_playing(&self, title: impl Into<String>, artist: impl Into<String>) {
        let (id, title, artist) = (self.id, title.into(), artist.into());
        let show: Handler = Rc::new(move || NowPlaying::show(id, title.clone(), artist.clone()).run());
        self.settings.update(|own| own.keep_playing = Some(show.clone()));
        show();
    }

    /// Shows a button for the next title beside what [`Player::keep_playing`] shows,
    /// and runs when the user presses it, there or on their headphones. On an iPhone
    /// it takes the place of the button that skips 15 seconds.
    ///
    /// ```
    /// use uxide::prelude::*;
    ///
    /// const SONGS: [&str; 2] = ["Morning", "Evening"];
    ///
    /// #[component]
    /// fn Album() -> impl IntoView {
    ///     let (now, song) = (signal(0), player("https://example.com/Morning.mp3"));
    ///     let play = move |number: usize| {
    ///         now.set(number);
    ///         song.load(format!("https://example.com/{}.mp3", SONGS[number]));
    ///         song.keep_playing(SONGS[number], "Ada");
    ///         song.play();
    ///     };
    ///     song.on_next(move || play((now.get() + 1) % SONGS.len()));
    ///     song.on_previous(move || play((now.get() + SONGS.len() - 1) % SONGS.len()));
    ///     song.on_end(move || play((now.get() + 1) % SONGS.len()));
    ///     ux! {
    ///         View {
    ///             Text { text: move || SONGS[now.get()] }
    ///             Button { on_click: move || play(now.get()), "Play" }
    ///         }
    ///     }
    /// }
    /// # let app = uxide::headless::Headless::mount(Album);
    /// # app.click("Play");
    /// # app.reply_native("NowPlaying.button", uxv::json!(null));
    /// # assert_eq!(app.errors(), Vec::<String>::new());
    /// ```
    pub fn on_next(&self, run: impl Fn() + 'static) {
        self.on_button("next", run);
    }

    /// Shows a button for the title before this one: see [`Player::on_next`].
    pub fn on_previous(&self, run: impl Fn() + 'static) {
        self.on_button("previous", run);
    }

    fn on_button(&self, name: &'static str, run: impl Fn() + 'static) {
        let (id, run) = (self.id, Rc::new(Context::bind(run)));
        let listen: Handler = Rc::new(move || {
            let run = run.clone();
            let cancel = NowPlaying::button(id, name).listen(move |()| run());
            OPEN.with_borrow_mut(|open| open.push((id, cancel)));
        });
        self.settings.update(|own| own.buttons.push(listen.clone()));
        listen();
    }
}

/// Plays a short sound once, such as a click or a chime, over whatever else is
/// playing. On an iPhone it is silent when the switch at its side says so. For
/// everything longer use a [`player`].
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn Send() -> impl IntoView {
///     ux! { Button { on_click: || play_sound(asset("sent.mp3")), "Send" } }
/// }
/// # let app = uxide::headless::Headless::mount(Send);
/// # app.click("Send");
/// # assert_eq!(app.native_calls(), [r#"Players.sound({"url":"asset:sent.mp3"})"#]);
/// ```
pub fn play_sound(source: impl Into<String>) {
    Players::sound(source.into()).run();
}

/// Shows a film. It fills the space it gets, so give it a `height` or `grow`.
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn Trailer() -> impl IntoView {
///     ux! { Video { source: "https://example.com/film.mp4", controls: true, height: 220 } }
/// }
/// # uxide::headless::Headless::mount(Trailer);
/// ```
///
/// With a [`player`] of your own you control it, and know where it is:
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn Lesson(done: Signal<bool>) -> impl IntoView {
///     let film = player(asset("lesson.mp4"));
///     film.on_end(move || done.set(true));
///     ux! {
///         View {
///             Video { player: film, height: 220 }
///             Button { on_click: move || film.toggle(), text: move || if film.is_playing() { "Pause" } else { "Play" } }
///         }
///     }
/// }
/// # let done = signal(false);
/// # let app = uxide::headless::Headless::mount(move || ux! { Lesson { done: done } });
/// # app.reply_native("Players.open", uxv::json!({ "state": "ended" }));
/// # assert!(done.get());
/// ```
#[derive(Default)]
pub struct Video {
    source: String,
    player: Option<Player>,
    controls: bool,
    autoplay: bool,
    muted: bool,
    repeat: bool,
    cover: bool,
    frame: Frame,
}

impl Video {
    pub fn new() -> Self {
        Self::default()
    }

    /// The film: see [`player`] for the addresses. For one that changes use
    /// [`Player::load`].
    pub fn source(mut self, source: impl Into<String>) -> Self {
        self.source = source.into();
        self
    }

    /// A player of your own, instead of a `source`.
    pub fn player(mut self, player: Player) -> Self {
        self.player = Some(player);
        self
    }

    /// Whether to show buttons to play, to move through the film, to fill the screen,
    /// and for picture in picture: a small window over other apps. On iOS and in
    /// browsers they are those of the system.
    pub fn controls(mut self, controls: bool) -> Self {
        if controls {
            offer_small_window();
        }
        self.controls = controls;
        self
    }

    /// Whether it starts by itself. Browsers allow that only with `muted`.
    pub fn autoplay(mut self, autoplay: bool) -> Self {
        self.autoplay = autoplay;
        self
    }

    pub fn muted(mut self, muted: bool) -> Self {
        self.muted = muted;
        self
    }

    /// Whether it starts again at the end.
    pub fn repeat(mut self, repeat: bool) -> Self {
        self.repeat = repeat;
        self
    }

    /// Whether the film fills the whole space and loses its edges. Without it the
    /// whole picture is there, with bars beside it.
    pub fn cover(mut self, cover: bool) -> Self {
        self.cover = cover;
        self
    }

    frame_methods!();
}

impl IntoView for Video {
    fn into_view(self) -> Node {
        let Video { source, player: own, controls, autoplay, muted, repeat, cover, frame } = self;
        let film = own.unwrap_or_else(|| player(source));
        if muted {
            film.set_volume(0.0);
        }
        if repeat {
            film.set_repeat(true);
        }
        let mut native =
            Native::new("Video").swift("UxideVideoView").kotlin("dev.uxide.VideoView").js("uxide-video").data_with(
                move || json!({ "player": film.id, "source": film.source.get(), "controls": controls, "cover": cover }),
            );
        #[cfg(uxide_gtk)]
        {
            native = native.widget(move || gtk::video(film, controls, cover));
        }
        #[cfg(uxide_windows)]
        {
            native = native.widget(move || windows::video(film, controls, cover));
        }
        native.frame = frame;
        let view = native.into_view();
        if autoplay {
            film.play();
        }
        view
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::headless::Headless;
    use crate::prelude::*;

    #[test]
    fn another_source_plays_as_loud_and_as_fast_as_the_one_before() {
        let app = Headless::mount(|| {
            let song = player("https://example.com/a.mp3");
            song.set_volume(0.0);
            song.set_speed(1.5);
            song.set_repeat(true);
            song.keep_playing("One", "Ada");
            ux! { Button { on_click: move || song.load("https://example.com/b.mp3"), "Next" } }
        });
        let before = app.native_calls();
        app.click("Next");
        let after = app.native_calls().split_off(before.len());
        // The same calls again, for the other address.
        let expected: Vec<_> = before.iter().map(|call| call.replace("a.mp3", "b.mp3")).collect();
        assert_eq!(after, expected);
    }

    #[test]
    fn a_player_without_a_source_waits_for_one() {
        let app = Headless::mount(|| {
            let memo = player("");
            memo.set_speed(1.5);
            ux! { Button { on_click: move || memo.load("https://example.com/memo.m4a"), "Recorded" } }
        });
        let opened = |app: &Headless| app.native_calls().iter().filter(|call| call.contains("Players.open")).count();
        assert_eq!(opened(&app), 0, "there is nothing to open, and no reason for an error");
        app.click("Recorded");
        assert_eq!(opened(&app), 1);
        assert!(app.native_calls().last().is_some_and(|call| call.contains("1.5")), "{:?}", app.native_calls());
    }

    #[test]
    fn a_button_on_the_lock_screen_plays_the_next_title_and_stays_for_the_one_after() {
        let count = |app: &Headless, name: &str| app.native_calls().iter().filter(|call| call.contains(name)).count();
        let app = Headless::mount(|| {
            let (song, number) = (player("https://example.com/0.mp3"), signal(0));
            let next = move || {
                number.update(|number| *number += 1);
                song.load(format!("https://example.com/{}.mp3", number.get()));
                song.keep_playing(format!("Song {}", number.get()), "Ada");
            };
            ux! {
                View {
                    Button { on_click: move || song.on_next(next), "More songs" }
                    Text { "{number}" }
                }
            }
        });
        assert_eq!(count(&app, "NowPlaying.button"), 0, "no button without a function for it");
        app.click("More songs");
        assert_eq!(app.native_calls().last().unwrap(), r#"NowPlaying.button({"id":1,"name":"next"})"#);
        assert!(app.reply_native("NowPlaying.button", json!(null)));
        assert!(app.reply_native("NowPlaying.button", json!(null)));
        assert_eq!(app.texts(), ["2"]);
        assert_eq!(count(&app, "Players.open"), 3);
        assert_eq!(count(&app, "NowPlaying.button"), 3, "each source has its own");
        assert_eq!(app.errors(), Vec::<String>::new());
    }

    #[test]
    fn a_player_reports_where_it_is_and_stops_with_its_screen() {
        let app = Headless::mount(|| {
            let open = || {
                push("Song", || {
                    let song = player("https://example.com/a.mp3");
                    ux! {
                        View {
                            Button { on_click: move || song.toggle(), "Play" }
                            Text { text: move || format!("{:?} {:?} {:?}", song.state(), song.position(), song.duration()) }
                        }
                    }
                })
            };
            ux! { Stack { title: "Songs", Button { on_click: open, "Open" } } }
        });
        app.click("Open");
        assert_eq!(app.texts(), ["Loading 0.0 None"]);
        app.click("Play");
        app.reply_native("Players.open", json!({ "state": "playing", "position": 1.5, "duration": 60 }));
        assert_eq!(app.texts(), ["Playing 1.5 Some(60.0)"]);
        app.click("Play");
        assert!(app.native_calls().last().unwrap().contains("pause"));
        app.reply_native("Players.open", json!({ "error": "not found" }));
        assert_eq!(app.texts(), ["Failed(\"not found\") 1.5 Some(60.0)"]);
        app.back();
        assert!(!app.reply_native("Players.open", json!({ "state": "playing" })), "nobody listens any more");
    }

    #[test]
    fn a_film_that_starts_by_itself_is_silent_before_it_plays() {
        let app = Headless::mount(
            || ux! { Video { source: "a.mp4", autoplay: true, muted: true, repeat: true, height: 200 } },
        );
        let what: Vec<_> = app
            .native_calls()
            .iter()
            .map(|call| {
                call.contains("Players.act")
                    .then(|| ["volume", "repeat", "play"].into_iter().find(|what| call.contains(what)).unwrap_or("?"))
            })
            .collect();
        assert_eq!(what, [None, Some("volume"), Some("repeat"), Some("play")]);
    }
}
