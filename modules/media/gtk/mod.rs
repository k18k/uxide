//! Films and sounds with GStreamer's `playbin`.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use uxide::gtk::gtk4;

use gtk4::prelude::*;
use gtk4::{gdk, gio, glib};
use uxv::{Json, json};

use super::Player;
use crate::gtk::gstreamer::{FRAMES, Pipeline, named, part};
use crate::module::{Cancel, Reply};
use crate::platform::guard;
use crate::reactive::{effect, untrack};

pub(super) mod remote;

struct Film {
    /// Another one for every film, also of the same player.
    number: u64,
    pipeline: Pipeline,
    frames: Option<glib::Object>,
    /// Whether it is to play as soon as it can.
    plays: Cell<bool>,
    waits: Cell<bool>,
    has_ended: Cell<bool>,
    repeats: Cell<bool>,
    speed: Cell<f64>,
    /// A place and a speed that are asked for, until the film is far enough to go there.
    wanted: Cell<Option<f64>>,
    told: RefCell<(&'static str, f64)>,
    /// Where the film is shown: in its place and perhaps on the whole screen.
    screens: RefCell<Vec<glib::WeakRef<gtk4::Picture>>>,
    reply: Reply<Json<'static>>,
}

thread_local! {
    static FILMS: RefCell<HashMap<u64, Rc<Film>>> = RefCell::default();
}

fn film(id: u64) -> Option<Rc<Film>> {
    FILMS.with_borrow(|films| films.get(&id).cloned())
}

fn address(url: &str) -> String {
    if url.starts_with('/') { gio::File::for_path(url).uri().to_string() } else { url.to_string() }
}

fn prepare(url: &str) -> Result<(Pipeline, Option<glib::Object>), String> {
    let pipeline = Pipeline::new("playbin")?;
    let player = pipeline.element();
    let picture = part(FRAMES)?;
    player.set_property("video-sink", &picture);
    // Keeps the height of voices when it is faster or slower.
    if let Ok(filter) = part("scaletempo") {
        player.set_property("audio-filter", &filter);
    }
    player.set_property("uri", address(url));
    // The player has it among its parts only when it plays.
    let frames = named(&picture, "frames");
    Ok((pipeline, frames))
}

pub(super) fn open(id: u64, url: String, reply: Reply<Json<'static>>) -> Cancel {
    let (pipeline, frames) = match prepare(&url) {
        Ok(made) => made,
        Err(reason) => {
            // Once the player is there to hear it.
            glib::idle_add_local_once(move || reply(json!({ "error": reason })));
            return Box::new(|| {});
        }
    };
    pipeline.pause();
    thread_local! {
        static LAST: Cell<u64> = const { Cell::new(0) };
    }
    LAST.set(LAST.get() + 1);
    let film = Rc::new(Film {
        number: LAST.get(),
        pipeline,
        frames,
        plays: Cell::new(false),
        waits: Cell::new(false),
        has_ended: Cell::new(false),
        repeats: Cell::new(false),
        speed: Cell::new(1.0),
        wanted: Cell::new(None),
        told: RefCell::new(("", 0.0)),
        screens: RefCell::default(),
        reply,
    });
    let weak = Rc::downgrade(&film);
    glib::timeout_add_local(Duration::from_millis(100), move || {
        let Some(film) = weak.upgrade() else { return glib::ControlFlow::Break };
        let mut goes_on = true;
        guard(|| goes_on = film.look());
        if goes_on { glib::ControlFlow::Continue } else { glib::ControlFlow::Break }
    });
    FILMS.with_borrow_mut(|films| films.insert(id, film));
    Box::new(move || {
        // The app may be closing.
        let _ = FILMS.try_with(|films| films.borrow_mut().remove(&id));
        remote::forget(id);
    })
}

impl Film {
    /// Looks at what has happened and tells the player. `false` after an error, which is the end.
    fn look(&self) -> bool {
        if let Some(reason) = self.pipeline.error() {
            (self.reply)(json!({ "error": reason }));
            return false;
        }
        if let Some(percent) = self.pipeline.buffered() {
            let waits = percent < 100;
            if self.waits.replace(waits) != waits && self.plays.get() {
                if waits { self.pipeline.pause() } else { self.pipeline.play() }
            }
        }
        let is_ready = self.pipeline.is_ready();
        if is_ready && let Some(place) = self.wanted.take() {
            self.pipeline.seek(place, self.speed.get());
        }
        if self.pipeline.has_ended() {
            if self.repeats.get() {
                self.pipeline.seek(0.0, self.speed.get());
            } else {
                self.plays.set(false);
                self.has_ended.set(true);
                self.pipeline.pause();
            }
        }
        let state = match () {
            () if self.has_ended.get() => "ended",
            () if !is_ready || self.waits.get() => "loading",
            () if self.plays.get() => "playing",
            () => "paused",
        };
        let duration = self.pipeline.duration();
        let position = self.pipeline.position().unwrap_or_default();
        let position = if self.has_ended.get() { duration.unwrap_or(position) } else { position };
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
        self.has_ended.set(false);
        self.wanted.set(Some(place));
    }

    /// Shows the newest picture wherever the film is.
    fn paint(&self) {
        let Some(picture) = self.frames.as_ref().and_then(|frames| self.pipeline.frame(frames)) else { return };
        let texture = picture.texture();
        self.screens.borrow_mut().retain(|screen| {
            let screen = screen.upgrade();
            screen.iter().for_each(|screen| screen.set_paintable(Some(&texture)));
            screen.is_some()
        });
    }
}

pub(super) fn act(id: u64, what: String, value: f64, reply: Reply<()>) {
    if let Some(film) = film(id) {
        match what.as_str() {
            "play" => {
                if film.has_ended.get() {
                    film.go(0.0);
                }
                film.plays.set(true);
                if !film.waits.get() {
                    film.pipeline.play();
                }
            }
            "pause" => {
                film.plays.set(false);
                film.pipeline.pause();
            }
            "seek" => film.go(value),
            "volume" => film.pipeline.element().set_property("volume", value),
            "rate" => {
                film.speed.set(value);
                if film.wanted.get().is_none() {
                    film.wanted.set(Some(film.pipeline.position().unwrap_or_default()));
                }
            }
            "repeat" => film.repeats.set(value > 0.0),
            "full" => fill_screen(id),
            _ => {}
        }
        film.look();
    }
    reply(());
}

pub(super) fn sound(url: String, reply: Reply<()>) {
    match prepare(&url) {
        Ok((pipeline, _)) => {
            pipeline.play();
            glib::timeout_add_local(Duration::from_millis(100), move || {
                // It goes with the timer. A sound that cannot be played is no reason for a message.
                if pipeline.has_ended() || pipeline.error().is_some() {
                    return glib::ControlFlow::Break;
                }
                glib::ControlFlow::Continue
            });
        }
        Err(reason) => crate::platform::platform().show_error(&format!("The sound cannot be played: {reason}")),
    }
    reply(());
}

/// The place where a film is shown.
fn screen(id: u64, cover: bool) -> gtk4::Overlay {
    let picture = gtk4::Picture::new();
    picture.set_can_shrink(true);
    // Since GTK 4.8. An older one shows the whole picture.
    if cover && let Some(fit) = picture.find_property("content-fit") {
        let fits = glib::EnumClass::with_type(fit.value_type()).and_then(|fits| fits.to_value_by_nick("cover"));
        fits.iter().for_each(|cover| picture.set_property_from_value("content-fit", cover));
    }
    let place = gtk4::Overlay::new();
    place.set_overflow(gtk4::Overflow::Hidden);
    // What lies above takes no part in the size: that is up to the app and not to the film.
    place.set_child(Some(&gtk4::Box::builder().hexpand(true).vexpand(true).build()));
    place.add_overlay(&picture);
    let shown = Cell::new(0);
    picture.add_tick_callback(move |picture, _| {
        if let Some(film) = film(id) {
            // Another source is another film.
            if shown.replace(film.number) != film.number {
                film.screens.borrow_mut().push(picture.downgrade());
            }
            film.paint();
        }
        glib::ControlFlow::Continue
    });
    place
}

fn clock(seconds: f64) -> String {
    let seconds = seconds.max(0.0) as u64;
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 { format!("{hours}:{minutes:02}:{seconds:02}") } else { format!("{minutes}:{seconds:02}") }
}

/// The buttons and the line below a film.
fn controls(player: Player, is_full: bool) -> gtk4::Box {
    let bar = gtk4::Box::builder().spacing(6).valign(gtk4::Align::End).css_classes(["osd", "toolbar"]).build();
    let play = gtk4::Button::new();
    let place = gtk4::Scale::with_range(gtk4::Orientation::Horizontal, 0.0, 1.0, 0.01);
    place.set_hexpand(true);
    let time = gtk4::Label::builder().css_classes(["numeric"]).build();
    let full = gtk4::Button::from_icon_name(if is_full { "view-restore-symbolic" } else { "view-fullscreen-symbolic" });
    bar.append(&play);
    bar.append(&place);
    bar.append(&time);
    bar.append(&full);
    play.connect_clicked(move |_| guard(|| player.toggle()));
    place.connect_change_value(move |_, _, value| {
        guard(|| player.seek(value));
        glib::Propagation::Proceed
    });
    full.connect_clicked(move |button| {
        guard(|| match button.root().and_downcast::<gtk4::Window>() {
            Some(window) if is_full => window.close(),
            _ => player.full_screen(),
        });
    });
    effect(move || {
        play.set_icon_name(match player.is_playing() {
            true => "media-playback-pause-symbolic",
            false => "media-playback-start-symbolic",
        });
    });
    effect(move || {
        let (now, length) = (player.position(), player.duration());
        place.set_sensitive(length.is_some());
        place.set_range(0.0, length.unwrap_or(1.0));
        place.set_value(now);
        time.set_text(&match length {
            Some(length) => format!("{} / {}", clock(now), clock(length)),
            None => clock(now),
        });
    });
    bar
}

thread_local! {
    /// The players that are on a screen, for the one that fills it.
    static PLAYERS: RefCell<HashMap<u64, Player>> = RefCell::default();
}

/// The widget of a `Video`.
pub(super) fn video(player: Player, with_controls: bool, cover: bool) -> gtk4::Overlay {
    let place = screen(player.id, cover);
    if with_controls {
        place.add_overlay(&controls(player, false));
    }
    place
}

/// Remembers how to draw a player's controls.
pub(super) fn know(player: Player) {
    PLAYERS.with_borrow_mut(|players| {
        players.retain(|_, player| player.state.is_alive());
        players.insert(player.id, player);
    });
}

fn fill_screen(id: u64) {
    let Some(player) = PLAYERS.with_borrow(|players| players.get(&id).copied()) else { return };
    let window = gtk4::Window::builder().modal(true).build();
    window.set_transient_for(crate::gtk::app_window().as_ref());
    window.add_css_class("uxide-film");
    let (place, scope) = crate::reactive::Scope::run(|| {
        untrack(|| {
            let place = screen(id, false);
            place.add_overlay(&controls(player, true));
            place
        })
    });
    window.set_child(Some(&place));
    let keys = gtk4::EventControllerKey::new();
    let weak = window.downgrade();
    keys.connect_key_pressed(move |_, key, _, _| {
        match key {
            gdk::Key::Escape => weak.upgrade().iter().for_each(gtk4::Window::close),
            gdk::Key::space => guard(|| player.toggle()),
            _ => return glib::Propagation::Proceed,
        }
        glib::Propagation::Stop
    });
    // Before the button with the focus, which would take the space bar.
    keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
    window.add_controller(keys);
    let scope = Cell::new(Some(scope));
    window.connect_destroy(move |_| drop(scope.take()));
    window.fullscreen();
    window.present();
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_time_is_written_like_on_a_clock() {
        assert_eq!([0.0, 61.9, 3725.0].map(super::clock), ["0:00", "1:01", "1:02:05"]);
    }
}
