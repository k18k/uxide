//! What an `Image` shows: a picture from the network, from a file or from the app. And the fonts
//! that ship with the app.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use windows_core::{AgileReference, Interface};

use super::bindings::{
    BitmapImage, BitmapSource, DataWriter, DecodePixelType, IRandomAccessStream, Image, ImageSource,
    InMemoryRandomAccessStream, Stretch, UIElement,
};
use super::boxes::{Arrangement, BoxView, Built, Item, view};
use super::motion::{APPEAR_TIME, tween};
use super::{base, did, look, net, shown};
use crate::platform::{Request, guard, platform};
use crate::reactive::{effect, on_cleanup};
use crate::tasks::background;
use crate::view::Color;

struct Shown {
    outer: BoxView,
    native: Image,
    item: Rc<Item>,
    headers: Vec<(String, String)>,
    fade: Option<f64>,
    on_load: Option<Rc<dyn Fn()>>,
    on_error: Option<Rc<dyn Fn()>>,
    /// How wide it is on the screen, for decoding.
    width: Option<f64>,
    /// The number of the last source; answers for others come too late.
    turn: Cell<u64>,
    stop: RefCell<Option<Box<dyn Fn()>>>,
}

/// Builds an `Image`.
pub(crate) fn build_image(image: &crate::Image) -> Built {
    let outer = BoxView::new(Arrangement::Picture);
    did(outer.element().SetIsHitTestVisible(false));
    outer.set_corners((image.corner_radius, image.corner_radius));
    let (target, color) = (outer.clone(), image.placeholder.unwrap_or(Color::Surface));
    effect(move || target.set_ground(&look::brush(color)));
    let native = did(Image::new());
    // Large enough to cover the whole place, and cut off where it is larger.
    did(native.SetStretch(Stretch::UniformToFill));
    if !image.alt.is_empty() {
        did(super::bindings::AutomationProperties::SetName(&base::<UIElement>(&native), &image.alt));
    }
    let item = Item::plain(view(&native), true);
    outer.insert(item.clone());
    let shown = Rc::new(Shown {
        outer: outer.clone(),
        native: native.clone(),
        item,
        headers: image.headers.clone(),
        fade: image.frame.appear.map(|_| image.frame.animate.unwrap_or(APPEAR_TIME)),
        on_load: image.on_load.clone(),
        on_error: image.on_error.clone(),
        width: image.frame.width.as_ref().filter(|_| image.frame.height.is_none()).map(crate::Prop::current),
        turn: Cell::new(0),
        stop: RefCell::default(),
    });
    let own = shown.clone();
    on_cleanup(move || own.cancel());
    image.source.bind(move |source| shown.load(&source));
    outer.into()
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
        did(self.native.SetSource(None::<&ImageSource>));
        self.outer.set_picture((0.0, 0.0));
        if source.is_empty() {
            return;
        }
        let url = match source {
            _ if Path::new(source).is_absolute() => net::address_of(Path::new(source)),
            _ if source.contains("://") || source.starts_with("file:") => source.to_string(),
            name => platform().asset(name),
        };
        let mut request = Request::get(url);
        request.headers = self.headers.clone();
        let (own, turn) = (self.clone(), self.turn.get());
        let stop = net::send_kept(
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

    /// WinUI decodes it on another thread, so that scrolling goes on. One that moves plays by itself.
    fn decode(self: &Rc<Self>, contents: Vec<u8>, turn: u64) {
        let own = self.clone();
        crate::tasks::start(async move {
            let answer = own.read(contents).await;
            if own.turn.get() == turn {
                guard(|| match answer {
                    Ok(picture) => own.opened(&picture),
                    Err(_) => own.failed(),
                });
            }
        });
    }

    async fn read(&self, contents: Vec<u8>) -> windows_core::Result<BitmapSource> {
        let stream = background(move || as_stream(&contents).and_then(|stream| AgileReference::new(&stream))).await?;
        let picture = BitmapImage::new()?;
        if let Some(width) = self.width.filter(|width| *width > 0.0) {
            picture.SetDecodePixelType(DecodePixelType::Logical)?;
            picture.SetDecodePixelWidth(width.ceil() as i32)?;
        }
        let picture: BitmapSource = picture.cast()?;
        picture.SetSourceAsync(&stream.resolve()?)?.await?;
        Ok(picture)
    }

    fn opened(&self, picture: &BitmapSource) {
        did(self.native.SetSource(&base::<ImageSource>(picture)));
        let size = (f64::from(did(picture.PixelWidth())), f64::from(did(picture.PixelHeight())));
        self.outer.set_picture(size);
        if let Some(time) = self.fade {
            let item = self.item.clone();
            tween(&self.outer.element(), Some(time), move |part| item.set_opacity(part));
        }
        if let Some(run) = &self.on_load {
            run();
        }
    }

    fn failed(&self) {
        if let Some(run) = &self.on_error {
            run();
        }
    }
}

fn as_stream(contents: &[u8]) -> windows_core::Result<IRandomAccessStream> {
    let memory = InMemoryRandomAccessStream::new()?;
    let stream: IRandomAccessStream = base(&memory);
    let writer = DataWriter::CreateDataWriter(&stream.GetOutputStreamAt(0)?)?;
    writer.WriteBytes(contents)?;
    base::<windows_future::IAsyncOperation<u32>>(&writer.StoreAsync()?).join()?;
    stream.Seek(0)?;
    Ok(stream)
}

/// How many dots of the screen are a point.
#[allow(dead_code, reason = "for `measure` in modules")]
pub(super) fn scale() -> f64 {
    shown().and_then(|shown| base::<UIElement>(&shown.root).XamlRoot().ok()?.RasterizationScale().ok()).unwrap_or(1.0)
}

/// The folder with what ships with the app: `assets` and `fonts`.
fn data() -> PathBuf {
    // `uxide run` says it. An app that is installed has it beside the program.
    if let Some(folder) = std::env::var_os("UXIDE_DATA") {
        return PathBuf::from(folder);
    }
    let program = std::env::current_exe().unwrap_or_default();
    program.parent().map(Path::to_path_buf).unwrap_or_default()
}

pub(super) fn assets() -> PathBuf {
    data().join("assets")
}

thread_local! {
    /// The fonts that ship with the app, by the names of their families.
    static FONTS: OnceCell<HashMap<String, Vec<FontFile>>> = const { OnceCell::new() };
}

/// A file with one weight of a font.
struct FontFile {
    name: String,
    weight: u16,
    italic: bool,
}

/// The name of a font as WinUI takes it: with its file, for one that ships with the app. WinUI does
/// not look for the other weights beside a file, so this chooses the one that is the nearest.
pub(super) fn font(family: &str, weight: u16, italic: bool) -> String {
    if family == "monospace" {
        return "Consolas".to_string();
    }
    FONTS.with(|fonts| {
        let files = fonts.get_or_init(own_fonts).get(family);
        let nearest = files.and_then(|files| {
            files.iter().min_by_key(|file| (file.italic != italic, file.weight.abs_diff(weight), file.weight))
        });
        // An address beside the program: with the whole path WinUI finds nothing if a folder has a
        // letter like the one in `Zoë`.
        nearest.map_or_else(|| family.to_string(), |file| format!("ms-appx:///fonts/{}#{family}", file.name))
    })
}

fn own_fonts() -> HashMap<String, Vec<FontFile>> {
    let mut fonts: HashMap<_, Vec<_>> = HashMap::new();
    for file in std::fs::read_dir(data().join("fonts")).into_iter().flatten().flatten() {
        let Ok(content) = std::fs::read(file.path()) else { continue };
        let Some(family) = family_of(&content) else { continue };
        let (weight, italic) = look_of(&content).unwrap_or((400, false));
        let name = file.file_name().to_string_lossy().into_owned();
        fonts.entry(family).or_default().push(FontFile { name, weight, italic });
    }
    fonts
}

/// The two bytes at a place in a font file.
fn short(file: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(file.get(at..at + 2)?.try_into().ok()?))
}

/// Where a table of a font file begins.
fn table(file: &[u8], name: &[u8; 4]) -> Option<usize> {
    let mut entries = (0..usize::from(short(file, 4)?)).map(|table| 12 + table * 16);
    let entry = entries.find(|at| file.get(*at..*at + 4) == Some(name))?;
    Some(u32::from_be_bytes(file.get(entry + 8..entry + 12)?.try_into().ok()?) as usize)
}

/// The weight in a font file, and whether it is italic, from its table `OS/2`.
fn look_of(file: &[u8]) -> Option<(u16, bool)> {
    let start = table(file, b"OS/2")?;
    Some((short(file, start + 4)?, short(file, start + 62)? & 1 == 1))
}

/// The name of the family in a font file, from its table `name`.
fn family_of(file: &[u8]) -> Option<String> {
    let short = |at: usize| short(file, at).map(usize::from);
    let start = table(file, b"name")?;
    let (count, texts) = (short(start + 2)?, start + short(start + 4)?);
    let named = |wanted: usize| {
        (0..count).map(|entry| start + 6 + entry * 12).find_map(|at| {
            /// The names for Windows, which are in UTF-16.
            const WINDOWS: usize = 3;
            if short(at)? != WINDOWS || short(at + 6)? != wanted {
                return None;
            }
            let from = texts + short(at + 10)?;
            let letters = file.get(from..from + short(at + 8)?)?.as_chunks().0;
            let letters: Vec<_> = letters.iter().map(|two| u16::from_be_bytes(*two)).collect();
            String::from_utf16(&letters).ok()
        })
    };
    /// The name for all weights together, and the older one for four of them.
    const WHOLE: usize = 16;
    const USUAL: usize = 1;
    named(WHOLE).or_else(|| named(USUAL))
}
