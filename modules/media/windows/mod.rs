//! Films and sounds with the player of Windows.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::Path;
use std::rc::{Rc, Weak};

use uxv::{Json, json};
use windows_core::Interface;
use windows_time::TimeSpan;

use super::Player;
use crate::module::{Cancel, Reply};
use crate::platform::{guard, platform};
use crate::reactive::{effect, on_cleanup};
use crate::windows::bindings::{
    AppWindowPresenter, AppWindowPresenterKind, Color, Control, DependencyObject, DependencyPropertyChangedCallback,
    FocusState, IClosable, IMediaPlaybackSession, IMediaPlaybackSource, IMediaPlayer, IMediaPlayer3,
    IMediaPlayerElement, IMediaPlayerSource2, MediaPlaybackState, MediaPlayer, MediaPlayerElement, MediaPlayerError,
    MediaPlayerFailedEventArgs, MediaSource, Panel, Stretch, UIElement, Uri, VirtualKey,
};
use crate::windows::boxes::{Arrangement, BoxView, Item, view};
use crate::windows::net::{address_of, words_of};
use crate::windows::{Here, base, did, from_afar, host_window};

pub(super) mod remote;

struct Film {
    player: MediaPlayer,
    session: IMediaPlaybackSession,
    /// What Windows tells on a thread of its own.
    news: Rc<News>,
    speed: Cell<f64>,
    /// A place that is asked for, until the film is far enough to go there.
    wanted: Cell<Option<f64>>,
    told: RefCell<(&'static str, f64)>,
    reply: Reply<Json<'static>>,
}

#[derive(Default)]
struct News {
    has_ended: Cell<bool>,
    error: RefCell<Option<String>>,
}

struct Full {
    id: u64,
    view: MediaPlayerElement,
    /// How the window was before.
    window: Option<AppWindowPresenter>,
}

thread_local! {
    static FILMS: RefCell<HashMap<u64, Rc<Film>>> = RefCell::default();
    /// Short sounds, until they are over.
    static SOUNDS: RefCell<HashMap<u64, MediaPlayer>> = RefCell::default();
    static LAST_SOUND: Cell<u64> = const { Cell::new(0) };
    /// Where the players are shown.
    static SCREENS: RefCell<Vec<(u64, MediaPlayerElement)>> = const { RefCell::new(Vec::new()) };
    /// The one that fills the screen.
    static FULL: RefCell<Option<Full>> = const { RefCell::new(None) };
}

fn seconds(time: TimeSpan) -> f64 {
    time.whole_millis() as f64 / 1000.0
}

fn film(id: u64) -> Option<Rc<Film>> {
    FILMS.with_borrow(|films| films.get(&id).cloned())
}

fn reason(failed: &MediaPlayerFailedEventArgs) -> String {
    let what = match failed.Error() {
        Ok(MediaPlayerError::NetworkError) => "The address could not be reached",
        Ok(MediaPlayerError::DecodingError) => "The file is damaged",
        Ok(MediaPlayerError::SourceNotSupported) => "Windows cannot find it, or cannot play this kind of file",
        _ => "Windows cannot play it",
    };
    match failed.ErrorMessage() {
        Ok(more) if !more.trim().is_empty() => format!("{what}: {}", more.trim()),
        _ => what.to_string(),
    }
}

/// A player that is silent until somebody plays it. `heard` gets the end, or why there is none.
fn prepare(url: &str, heard: impl Fn(Option<String>) + 'static) -> windows_core::Result<MediaPlayer> {
    let url = if Path::new(url).is_absolute() { address_of(Path::new(url)) } else { url.to_string() };
    let source = MediaSource::CreateFromUri(&Uri::CreateUri(&url)?)?;
    let player = MediaPlayer::new()?;
    // The keys of the keyboard are only for a player with `keep_playing`, see `remote`.
    player.cast::<IMediaPlayer3>()?.CommandManager()?.SetIsEnabled(false)?;
    let own: IMediaPlayer = player.cast()?;
    own.SetAutoPlay(false)?;
    let failed = std::sync::Arc::new(from_afar(heard));
    let ended = failed.clone();
    own.MediaFailed(move |_, error| failed(error.as_ref().map(reason)))?.into_token();
    own.MediaEnded(move |_, _| ended(None))?.into_token();
    player.cast::<IMediaPlayerSource2>()?.SetSource(&source.cast::<IMediaPlaybackSource>()?)?;
    Ok(player)
}

/// Takes a player away from where it is shown.
fn leave_screens(id: u64) {
    let shown = SCREENS.try_with(|screens| {
        screens.borrow().iter().filter(|(own, _)| *own == id).map(|(_, view)| view.clone()).collect::<Vec<_>>()
    });
    for view in shown.into_iter().flatten().chain(full(id)) {
        let _ = view.cast::<IMediaPlayerElement>().and_then(|view| view.SetMediaPlayer(None::<&MediaPlayer>));
    }
}

fn close(player: &MediaPlayer) {
    let _ = player.cast::<IClosable>().and_then(|player| player.Close());
}

pub(super) fn open(id: u64, url: String, reply: Reply<Json<'static>>) -> Cancel {
    let news = Rc::new(News::default());
    let heard = news.clone();
    let made = prepare(&url, move |error| match error {
        Some(error) => drop(heard.error.replace(Some(error))),
        None => heard.has_ended.set(true),
    });
    let made = made.and_then(|player| Ok((player.cast::<IMediaPlayer3>()?.PlaybackSession()?.cast()?, player)));
    let (session, player) = match made {
        Ok(made) => made,
        Err(error) => {
            // Once the player is there to hear it.
            let error = words_of(&error);
            platform().timeout(0, Box::new(move || reply(json!({ "error": error }))));
            return Box::new(|| {});
        }
    };
    let film = Rc::new(Film {
        player,
        session,
        news,
        speed: Cell::new(1.0),
        wanted: Cell::new(None),
        told: RefCell::new(("", 0.0)),
        reply,
    });
    if let Some(full) = full(id) {
        // The next title.
        did(base::<IMediaPlayerElement>(&full).SetMediaPlayer(&film.player));
    }
    watch(Rc::downgrade(&film), id);
    FILMS.with_borrow_mut(|films| films.insert(id, film));
    Box::new(move || {
        // The app may be closing.
        let film = FILMS.try_with(|films| films.borrow_mut().remove(&id)).ok().flatten();
        if let Some(film) = film {
            leave_screens(id);
            close(&film.player);
            // Unless another title comes at once.
            crate::windows::soon(move || {
                if self::film(id).is_none() && full(id).is_some() {
                    leave_full();
                }
            });
        }
    })
}

/// Looks at the film ten times a second, for as long as it is there.
fn watch(film: Weak<Film>, id: u64) {
    platform().timeout(
        100,
        Box::new(move || {
            let Some(own) = film.upgrade() else { return };
            if own.look() {
                remote::tell(id);
                watch(film, id);
            }
        }),
    );
}

impl Film {
    fn duration(&self) -> Option<f64> {
        self.session.NaturalDuration().ok().map(seconds).filter(|length| *length > 0.0)
    }

    fn position(&self) -> f64 {
        self.session.Position().map(seconds).unwrap_or_default()
    }

    /// Looks at what has happened and tells the player. `false` after an error, which is the end.
    fn look(&self) -> bool {
        if let Some(error) = self.news.error.take() {
            (self.reply)(json!({ "error": error }));
            return false;
        }
        let state = self.session.PlaybackState().unwrap_or(MediaPlaybackState::None);
        let is_ready = !matches!(state, MediaPlaybackState::None | MediaPlaybackState::Opening);
        if is_ready {
            // A file that is just opened has the usual speed again.
            if self.session.PlaybackRate().is_ok_and(|speed| speed != self.speed.get()) {
                let _ = self.session.SetPlaybackRate(self.speed.get());
            }
            if let Some(place) = self.wanted.take() {
                let _ = self.session.SetPosition(TimeSpan::from_millis((place * 1000.0) as i64));
            }
        }
        let (duration, mut position) = (self.duration(), self.position());
        if self.news.has_ended.get() && state == MediaPlaybackState::Playing && position < 0.5 {
            // With the buttons of Windows on the film.
            self.news.has_ended.set(false);
        }
        let state = match state {
            _ if self.news.has_ended.get() => "ended",
            MediaPlaybackState::Playing => "playing",
            MediaPlaybackState::Paused => "paused",
            _ => "loading",
        };
        if state == "ended" {
            position = duration.unwrap_or(position);
        }
        let is_new = {
            let mut told = self.told.borrow_mut();
            // About four times a second, and at once if something else has changed.
            let is_new = told.0 != state || (told.1 - position).abs() >= 0.2;
            if is_new {
                *told = (state, position);
            }
            is_new
        };
        if is_new {
            (self.reply)(json!({ "state": state, "position": position, "duration": duration }));
        }
        true
    }

    fn go(&self, place: f64) {
        self.news.has_ended.set(false);
        self.wanted.set(Some(place));
    }
}

pub(super) fn act(id: u64, what: String, value: f64, reply: Reply<()>) {
    if let Some(film) = film(id) {
        let player: IMediaPlayer = base(&film.player);
        match what.as_str() {
            "play" => {
                if film.news.has_ended.get() {
                    film.go(0.0);
                }
                did(player.Play());
            }
            "pause" => did(player.Pause()),
            "seek" => film.go(value),
            "volume" => did(player.SetVolume(value)),
            "rate" => film.speed.set(value),
            "repeat" => did(player.SetIsLoopingEnabled(value > 0.0)),
            "full" => fill_screen(id),
            _ => {}
        }
        film.look();
    }
    reply(());
}

pub(super) fn sound(url: String, reply: Reply<()>) {
    let id = LAST_SOUND.get() + 1;
    LAST_SOUND.set(id);
    // A sound that cannot be played is no reason for a message.
    let made = prepare(&url, move |_| {
        SOUNDS.with_borrow_mut(|sounds| sounds.remove(&id)).iter().for_each(close);
    });
    match made.and_then(|player| player.cast::<IMediaPlayer>()?.Play().map(|()| player)) {
        Ok(player) => drop(SOUNDS.with_borrow_mut(|sounds| sounds.insert(id, player))),
        Err(error) => platform().show_error(&format!("The sound cannot be played: {}", words_of(&error))),
    }
    reply(());
}

/// The view of a `Video`.
pub(super) fn video(player: Player, with_controls: bool, cover: bool) -> UIElement {
    let native = did(MediaPlayerElement::new());
    let own: IMediaPlayerElement = base(&native);
    did(own.SetStretch(if cover { Stretch::UniformToFill } else { Stretch::Uniform }));
    if with_controls {
        show_controls(&own);
    }
    follow_button(player.id, &native);
    // The size is up to the app and not to the film, as in the box of a picture.
    let place = BoxView::new(Arrangement::Picture);
    place.insert(Item::plain(view(&native), true));
    SCREENS.with_borrow_mut(|screens| screens.push((player.id, native.clone())));
    let shown = native.clone();
    effect(move || {
        // Another source is another film.
        player.source.get();
        if let Some(film) = film(player.id).filter(|_| full(player.id).is_none()) {
            did(base::<IMediaPlayerElement>(&shown).SetMediaPlayer(&film.player));
        }
    });
    let element = place.element();
    on_cleanup(move || {
        let _ = SCREENS.try_with(|screens| screens.borrow_mut().retain(|(_, screen)| *screen != native));
        let _ = own.SetIsFullWindow(false);
        let _ = own.SetMediaPlayer(None::<&MediaPlayer>);
        drop(place);
    });
    element
}

fn show_controls(native: &IMediaPlayerElement) {
    did(native.SetAreTransportControlsEnabled(true));
    let controls = did(native.TransportControls());
    did(controls.SetIsCompact(true));
    did(controls.SetIsZoomButtonVisible(false));
}

/// The button of Windows on a film wants to fill the window with it, which WinUI does not draw in an
/// app like this. So it is the button for the whole screen, and for the way back.
fn follow_button(id: u64, native: &MediaPlayerElement) {
    let own = Here::new(native.clone());
    let changed = DependencyPropertyChangedCallback::new(move |_, _| {
        guard(|| {
            let is_full = full(id).is_some_and(|full| full == *own);
            if did(base::<IMediaPlayerElement>(&*own).IsFullWindow()) == is_full {
                return;
            }
            let own = own.clone();
            // WinUI still uses it here.
            crate::windows::soon(move || {
                if is_full {
                    return leave_full();
                }
                did(base::<IMediaPlayerElement>(&own).SetIsFullWindow(false));
                fill_screen(id);
            });
        });
    });
    let what = did(MediaPlayerElement::IsFullWindowProperty());
    did(base::<DependencyObject>(native).RegisterPropertyChangedCallback(&what, &changed));
}

fn full(id: u64) -> Option<MediaPlayerElement> {
    FULL.try_with(|full| full.borrow().as_ref().filter(|full| full.id == id).map(|full| full.view.clone())).ok()?
}

fn fill_screen(id: u64) {
    let (Some(film), Some(root)) = (film(id), host_window()) else { return };
    if full(id).is_some() {
        return;
    }
    leave_full();
    leave_screens(id);
    let native = did(MediaPlayerElement::new());
    let (own, view): (IMediaPlayerElement, UIElement) = (base(&native), base(&native));
    show_controls(&own);
    did(base::<Control>(&native).SetBackground(&crate::windows::look::solid(BLACK)));
    did(own.SetMediaPlayer(&film.player));
    // For the picture on its button.
    did(own.SetIsFullWindow(true));
    did(view.KeyDown(|_, key| {
        guard(|| {
            let Some(key) = key.as_ref() else { return };
            if did(key.Key()) == VirtualKey::Escape {
                did(key.SetHandled(true));
                crate::windows::soon(leave_full);
            }
        });
    }))
    .into_token();
    let window = crate::windows::app_window();
    let before = window.as_ref().and_then(|window| window.Presenter().ok());
    FULL.set(Some(Full { id, view: native.clone(), window: before }));
    follow_button(id, &native);
    did(did(base::<Panel>(&root).Children()).Append(&view));
    if let Some(window) = window {
        did(window.SetPresenterByKind(AppWindowPresenterKind::FullScreen));
    }
    // For the escape key.
    crate::windows::soon(move || drop(view.Focus(FocusState::Programmatic)));
}

/// Shows the film in its place again.
fn leave_full() {
    let Some(Full { id, view, window }) = FULL.take() else { return };
    let _ = base::<IMediaPlayerElement>(&view).SetMediaPlayer(None::<&MediaPlayer>);
    if let Some(root) = host_window() {
        let all = did(base::<Panel>(&root).Children());
        let mut position = 0;
        if did(all.IndexOf(&base::<UIElement>(&view), &mut position)) {
            did(all.RemoveAt(position));
        }
    }
    if let (Some(own), Some(before)) = (crate::windows::app_window(), window) {
        did(own.SetPresenter(&before));
    }
    let shown = SCREENS.with_borrow(|screens| screens.iter().find(|(own, _)| *own == id).map(|(_, view)| view.clone()));
    if let (Some(film), Some(shown)) = (film(id), shown) {
        did(base::<IMediaPlayerElement>(&shown).SetMediaPlayer(&film.player));
    }
}

const BLACK: Color = Color { a: 255, r: 0, g: 0, b: 0 };
