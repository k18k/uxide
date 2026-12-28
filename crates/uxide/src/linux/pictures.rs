//! What an `Image` shows: a picture from the network, from a file or from the app.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gtk4::prelude::*;
use gtk4::{gdk, gdk_pixbuf, gio, glib};

use super::boxes::BoxView;
use super::motion::{APPEAR_TIME, tween};
use crate::platform::{Request, guard, platform};
use crate::reactive::on_cleanup;

/// A picture that is decoded, and the ones after it with how long each stays.
type Film = Vec<(gdk::Texture, Option<Duration>)>;

struct Shown {
    view: BoxView,
    headers: Vec<(String, String)>,
    fade: Option<f64>,
    on_load: Option<Rc<dyn Fn()>>,
    on_error: Option<Rc<dyn Fn()>>,
    /// How large it is on the screen at most, for decoding.
    most: Option<(f64, f64)>,
    /// The number of the last source; answers for others come too late.
    turn: Cell<u64>,
    stop: RefCell<Option<Box<dyn Fn()>>>,
}

/// Keeps the picture of an element up to date.
pub(super) fn follow(view: &BoxView, image: &crate::Image) {
    let now = |size: &Option<crate::Prop<f64>>| size.as_ref().map(crate::Prop::current);
    let (width, height) = (now(&image.frame.width), now(&image.frame.height));
    let shown = Rc::new(Shown {
        view: view.clone(),
        headers: image.headers.clone(),
        fade: image.frame.appear.map(|_| image.frame.animate.unwrap_or(APPEAR_TIME)),
        on_load: image.on_load.clone(),
        on_error: image.on_error.clone(),
        most: (width.is_some() || height.is_some()).then(|| (width.unwrap_or(0.0), height.unwrap_or(0.0))),
        turn: Cell::new(0),
        stop: RefCell::default(),
    });
    let own = shown.clone();
    on_cleanup(move || own.cancel());
    image.source.bind(move |source| shown.load(&source));
}

impl Shown {
    fn cancel(&self) {
        self.turn.set(self.turn.get() + 1);
        if let Some(stop) = self.stop.take() {
            stop();
        }
    }

    fn load(self: &Rc<Self>, source: &str) {
        self.cancel();
        // A row that is used again must not show the picture of the one before.
        self.view.show_picture(None);
        if source.is_empty() {
            return;
        }
        let url = match source {
            _ if source.contains("://") || source.starts_with("file:") => source.to_string(),
            _ if source.starts_with('/') => gio::File::for_path(source).uri().to_string(),
            name => platform().asset(name),
        };
        let mut request = Request::get(url);
        request.headers = self.headers.clone();
        let (own, turn) = (self.clone(), self.turn.get());
        let stop = super::net::send_kept(
            request,
            Box::new(move |answer| {
                if own.turn.get() != turn {
                    return;
                }
                match answer {
                    Ok(answer) if (200..300).contains(&answer.status) => own.decode(answer.body, turn),
                    _ => own.failed(),
                }
            }),
        );
        self.stop.replace(Some(Box::new(stop)));
    }

    /// Decodes on another thread, so that scrolling goes on.
    fn decode(self: &Rc<Self>, contents: Vec<u8>, turn: u64) {
        let (most, scale) = (self.most, f64::from(self.view.scale_factor()));
        let own = self.clone();
        glib::spawn_future_local(async move {
            let film = gio::spawn_blocking(move || film(&contents, most, scale)).await.ok().flatten();
            if own.turn.get() == turn {
                guard(|| match film {
                    Some(film) => own.show(film, turn),
                    None => own.failed(),
                });
            }
        });
    }

    fn show(self: &Rc<Self>, film: Film, turn: u64) {
        self.view.show_picture(film.first().map(|(picture, _)| picture.clone()));
        if let Some(time) = self.fade {
            let (view, solid) = (self.view.clone(), self.view.opacity());
            tween(self.view.upcast_ref(), Some(time), move |part| view.set_opacity(solid * part));
        }
        if film.len() > 1 {
            self.play(Rc::new(film), 0, turn);
        }
        if let Some(run) = &self.on_load {
            run();
        }
    }

    /// Shows the next picture of one that moves.
    fn play(self: &Rc<Self>, film: Rc<Film>, now: usize, turn: u64) {
        let Some(time) = film[now].1 else { return };
        let own = Rc::downgrade(self);
        glib::timeout_add_local_once(time, move || {
            let Some(own) = own.upgrade().filter(|own| own.turn.get() == turn) else { return };
            let next = (now + 1) % film.len();
            if own.view.is_mapped() {
                own.view.show_picture(Some(film[next].0.clone()));
            }
            own.play(film, next, turn);
        });
    }

    fn failed(&self) {
        if let Some(run) = &self.on_error {
            run();
        }
    }
}

/// Decodes a picture, not larger than it is shown.
fn film(contents: &[u8], most: Option<(f64, f64)>, scale: f64) -> Option<Film> {
    let loader = gdk_pixbuf::PixbufLoader::new();
    if let Some((width, height)) = most {
        loader.connect_size_prepared(move |loader, own_width, own_height| {
            let (own_width, own_height) = (f64::from(own_width), f64::from(own_height));
            // It covers its place, so the larger of both.
            let part = (width * scale / own_width).max(height * scale / own_height);
            if part > 0.0 && part < 1.0 {
                loader.set_size((own_width * part).ceil() as i32, (own_height * part).ceil() as i32);
            }
        });
    }
    let written = loader.write(contents);
    // Always, or the loader complains.
    let closed = loader.close();
    written.and(closed).ok()?;
    let animation = loader.animation()?;
    let texture = |picture: &gdk_pixbuf::Pixbuf| gdk::Texture::for_pixbuf(picture);
    if animation.is_static_image() {
        let picture = animation.static_image()?;
        let picture = picture.apply_embedded_orientation().unwrap_or(picture);
        return Some(vec![(texture(&picture), None)]);
    }
    /// Pictures of one film in memory.
    const MOST_FRAMES: usize = 400;
    let mut now = std::time::SystemTime::now();
    let frames = animation.iter(Some(now));
    let mut film = Film::new();
    let mut seen = Duration::ZERO;
    while film.len() < MOST_FRAMES {
        let Some(time) = frames.delay_time() else {
            film.push((texture(&frames.pixbuf()), None));
            break;
        };
        // As browsers do with films that say nothing useful.
        let time = if time < Duration::from_millis(20) { Duration::from_millis(100) } else { time };
        film.push((texture(&frames.pixbuf()), Some(time)));
        now += time;
        seen += time;
        frames.advance(now);
        if starts_again(&film, &texture(&frames.pixbuf())) || seen > Duration::from_secs(60) {
            break;
        }
    }
    Some(film)
}

/// Whether the film is back at its first picture.
fn starts_again(film: &Film, next: &gdk::Texture) -> bool {
    let bytes = |picture: &gdk::Texture| {
        let row = picture.width() as usize * 4;
        let mut all = vec![0; row * picture.height() as usize];
        picture.download(&mut all, row);
        all
    };
    film.len() > 1 && bytes(&film[0].0) == bytes(next)
}

/// The folder with what ships with the app: `assets` and `fonts`.
pub(super) fn data() -> PathBuf {
    // `uxide run` says it. An app that is installed has it where Linux keeps such files:
    // `bin/<id>` and `share/<id>`.
    if let Some(folder) = std::env::var_os("UXIDE_DATA") {
        return PathBuf::from(folder);
    }
    let program = std::env::current_exe().unwrap_or_default();
    let name = program.file_name().unwrap_or_default();
    program.parent().and_then(std::path::Path::parent).unwrap_or(&program).join("share").join(name)
}

pub(super) fn assets() -> PathBuf {
    data().join("assets")
}
