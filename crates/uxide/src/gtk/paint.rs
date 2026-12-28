//! Colors, and what is drawn by Uxide and not by GTK.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;

use gtk4::prelude::*;
use gtk4::subclass::prelude::*;
use gtk4::{cairo, gdk, glib, graphene, gsk, pango};

use crate::canvas::{Mark, Shape};
use crate::gradient::{Fill, Gradient};
use crate::icon::{Segment, parse_path};
use crate::reactive::{Signal, effect, permanent_signal};
use crate::theme::{Mode, Rgb, theme, theme_mode};
use crate::view::{Align, Color, Edges, Prop, Weight};

/// The colors of roles the theme does not set: (role, light, dark).
const DEFAULT_COLORS: [(Color, Rgb, Rgb); 10] = [
    (Color::Text, (0x2E, 0x34, 0x36), (0xFF, 0xFF, 0xFF)),
    (Color::SecondaryText, (0x6B, 0x6B, 0x70), (0x9A, 0x99, 0x96)),
    (Color::Background, (0xFF, 0xFF, 0xFF), (0x24, 0x24, 0x24)),
    (Color::Surface, (0xF1, 0xF1, 0xF1), (0x36, 0x36, 0x36)),
    (Color::Accent, (0x1C, 0x71, 0xD8), (0x78, 0xAE, 0xED)),
    (Color::OnAccent, (0xFF, 0xFF, 0xFF), (0x1E, 0x1E, 0x1E)),
    (Color::Danger, (0xC0, 0x1C, 0x28), (0xFF, 0x7B, 0x63)),
    (Color::Success, (0x26, 0xA2, 0x69), (0x8F, 0xF0, 0xA4)),
    (Color::Warning, (0xAE, 0x7B, 0x03), (0xF8, 0xE4, 0x5C)),
    (Color::Separator, (0xD5, 0xD5, 0xD5), (0x4A, 0x4A, 0x4A)),
];

thread_local! {
    /// Whether the desktop is in dark appearance.
    static SYSTEM_DARK: OnceCell<Signal<bool>> = const { OnceCell::new() };
    /// The rules of `styled`: the name of the class for each.
    static STYLES: RefCell<(HashMap<String, String>, Option<gtk4::CssProvider>)> = RefCell::default();
}

pub(super) fn system_dark() -> Signal<bool> {
    SYSTEM_DARK.with(|cell| *cell.get_or_init(|| permanent_signal(false)))
}

/// Whether the app shows its dark colors right now. Reading it inside an effect subscribes to the
/// setting of the desktop and the theme's mode.
pub(super) fn dark() -> bool {
    match theme_mode() {
        Mode::System => system_dark().get(),
        Mode::Light => false,
        Mode::Dark => true,
    }
}

/// A color as GTK takes it. Reads the theme and the appearance, so an effect that calls it follows
/// both.
pub(super) fn rgba(color: Color) -> gdk::RGBA {
    let (color, alpha) = color.parts();
    faded(color, alpha)
}

/// Some of a color that is not see-through itself.
fn faded(color: Color, alpha: f64) -> gdk::RGBA {
    let (is_dark, theme) = (dark(), theme());
    let (in_light, in_dark) = theme.alphas_of(color);
    let pick = |(light, in_dark): (Rgb, Rgb)| if is_dark { in_dark } else { light };
    let (red, green, blue) = match (theme.colors_of(color), color) {
        (Some(both), _) => pick(both),
        (None, Color::Rgb(red, green, blue)) => (red, green, blue),
        (None, role) => {
            // A custom color missing from the theme falls back to the text color.
            let role = if matches!(role, Color::Custom(_)) { Color::Text } else { role };
            let known = DEFAULT_COLORS.iter().find(|(known, ..)| *known == role);
            known.map_or((0, 0, 0), |(_, light, dark)| pick((*light, *dark)))
        }
    };
    let part = |value: u8| f32::from(value) / 255.0;
    let alpha = alpha * if is_dark { in_dark } else { in_light };
    gdk::RGBA::new(part(red), part(green), part(blue), alpha as f32)
}

/// Gives a widget a look that only CSS can: `rules` are what stands between the braces.
pub(super) fn styled(widget: &impl IsA<gtk4::Widget>, rules: &str) {
    let class = STYLES.with_borrow_mut(|(classes, provider)| {
        if let Some(class) = classes.get(rules) {
            return class.clone();
        }
        let class = format!("uxide-{}", classes.len());
        classes.insert(rules.to_string(), class.clone());
        let provider = provider.get_or_insert_with(|| {
            let provider = gtk4::CssProvider::new();
            if let Some(display) = gdk::Display::default() {
                let priority = gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION;
                gtk4::style_context_add_provider_for_display(&display, &provider, priority);
            }
            provider
        });
        let all: String = classes.iter().map(|(rules, class)| format!(".{class} {{ {rules} }}\n")).collect();
        #[allow(deprecated, reason = "the function in its place is from GTK 4.12")]
        provider.load_from_data(&all);
        class
    });
    let old: Vec<_> = widget.css_classes().into_iter().filter(|class| class.starts_with("uxide-")).collect();
    old.iter().for_each(|class| widget.remove_css_class(class));
    widget.add_css_class(&class);
}

/// A background that is ready to be drawn.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum Ground {
    Color(gdk::RGBA),
    /// From where to where in parts of the size, and the stops.
    Shades(Option<((f64, f64), (f64, f64))>, Vec<(f64, gdk::RGBA)>),
}

/// Reads the theme and the appearance.
pub(super) fn ground(fill: &Fill, opacity: f64) -> Ground {
    match fill {
        Fill::Color(color) => Ground::Color(rgba(color.alpha(opacity))),
        Fill::Gradient(gradient) => Ground::Shades(gradient.ends(), stops(gradient, opacity)),
    }
}

fn stops(gradient: &Gradient, opacity: f64) -> Vec<(f64, gdk::RGBA)> {
    gradient.stops().into_iter().map(|(at, color, alpha)| (at, faded(color, alpha * opacity))).collect()
}

/// What a container paints under and over its children.
#[derive(Default)]
pub struct Paint {
    pub(super) ground: Option<Ground>,
    /// The radius of the upper and of the lower corners.
    pub(super) corners: (f64, f64),
    pub(super) borders: Edges,
    pub(super) border_color: Option<gdk::RGBA>,
    pub(super) shadow: f64,
    pub(super) picture: Option<gdk::Texture>,
    /// Whether what sticks out is cut off, as that of a picture.
    pub(super) cuts: bool,
}

fn rect(width: f32, height: f32) -> graphene::Rect {
    graphene::Rect::new(0.0, 0.0, width, height)
}

impl Paint {
    /// The size of the picture in points; a square of nothing has none.
    pub(super) fn picture_size(&self) -> (f64, f64) {
        self.picture.as_ref().map_or((0.0, 0.0), |picture| (picture.width().into(), picture.height().into()))
    }

    fn outline(&self, width: f32, height: f32) -> gsk::RoundedRect {
        let most = width.min(height) / 2.0;
        let corner = |radius: f64| graphene::Size::new((radius as f32).min(most), (radius as f32).min(most));
        let (above, below) = (corner(self.corners.0), corner(self.corners.1));
        gsk::RoundedRect::new(rect(width, height), above, above, below, below)
    }

    /// Everything under the children. Returns whether they are cut off at the corners; `above` has
    /// to know.
    pub(super) fn below(&self, snapshot: &gtk4::Snapshot, width: f32, height: f32) -> bool {
        let outline = self.outline(width, height);
        if self.shadow > 0.0 {
            let (down, blur) = (self.shadow as f32 / 2.0, self.shadow as f32 * 1.5);
            snapshot.append_outset_shadow(&outline, &gdk::RGBA::new(0.0, 0.0, 0.0, 0.22), 0.0, down, 0.0, blur);
        }
        let clips = self.cuts || self.corners != (0.0, 0.0);
        if clips {
            snapshot.push_rounded_clip(&outline);
        }
        let bounds = rect(width, height);
        match &self.ground {
            Some(Ground::Color(color)) => snapshot.append_color(color, &bounds),
            Some(Ground::Shades(ends, stops)) => {
                let stops: Vec<_> = stops.iter().map(|(at, color)| gsk::ColorStop::new(*at as f32, *color)).collect();
                let place = |(x, y): (f64, f64)| graphene::Point::new(x as f32 * width, y as f32 * height);
                match ends {
                    Some((from, to)) => {
                        snapshot.append_linear_gradient(&bounds, &place(*from), &place(*to), &stops);
                    }
                    None => {
                        let middle = place((0.5, 0.5));
                        snapshot.append_radial_gradient(&bounds, &middle, width / 2.0, height / 2.0, 0.0, 1.0, &stops);
                    }
                }
            }
            None => {}
        }
        if let Some(picture) = &self.picture {
            // Large enough to cover the whole place, and cut off where it is larger.
            let (own_width, own_height) = (picture.width() as f32, picture.height() as f32);
            let scale = (width / own_width).max(height / own_height);
            let (shown_width, shown_height) = (own_width * scale, own_height * scale);
            let (x, y) = ((width - shown_width) / 2.0, (height - shown_height) / 2.0);
            snapshot.append_texture(picture, &graphene::Rect::new(x, y, shown_width, shown_height));
        }
        clips
    }

    pub(super) fn above(&self, snapshot: &gtk4::Snapshot, width: f32, height: f32, clips: bool) {
        if clips {
            snapshot.pop();
        }
        if let Some(color) = self.border_color.filter(|_| self.borders != Edges::default()) {
            let Edges { top, bottom, start, end } = self.borders;
            let sides = [top, end, bottom, start].map(|side| side as f32);
            snapshot.append_border(&self.outline(width, height), &sides, &[color; 4]);
        }
    }
}

impl Paint {
    /// What tells that a click here does something.
    pub(super) fn under_pointer(&self, snapshot: &gtk4::Snapshot, width: f32, height: f32) {
        const SHADE: f64 = 0.06;
        snapshot.push_rounded_clip(&self.outline(width, height));
        snapshot.append_color(&rgba(Color::Text.alpha(SHADE)), &rect(width, height));
        snapshot.pop();
    }
}

/// Draws the outline of an icon or a shape.
pub(super) fn trace(to: &cairo::Context, segments: &[Segment]) {
    to.new_path();
    for segment in segments {
        match *segment {
            Segment::MoveTo(x, y) => to.move_to(x, y),
            Segment::LineTo(x, y) => to.line_to(x, y),
            Segment::CurveTo(x1, y1, x2, y2, x, y) => to.curve_to(x1, y1, x2, y2, x, y),
            Segment::Close => to.close_path(),
        }
    }
}

fn ink(to: &cairo::Context, color: gdk::RGBA) {
    let part = f64::from;
    to.set_source_rgba(part(color.red()), part(color.green()), part(color.blue()), part(color.alpha()));
}

/// Draws the lines of an icon.
pub(super) fn draw_icon(to: &cairo::Context, segments: &[Segment], size: f64, stroke: f64, color: gdk::RGBA) {
    /// Icons are made for a square of this size.
    const GRID: f64 = 24.0;
    to.scale(size / GRID, size / GRID);
    trace(to, segments);
    ink(to, color);
    to.set_line_width(stroke);
    to.set_line_cap(cairo::LineCap::Round);
    to.set_line_join(cairo::LineJoin::Round);
    let _ = to.stroke();
}

/// A shape of a canvas whose colors are known.
pub(super) struct Drawn {
    shape: Shape,
    fill: Option<Ground>,
    line: Option<gdk::RGBA>,
    font: Option<String>,
}

/// Reads the theme and the appearance, so that drawing needs neither.
pub(super) fn prepare(shapes: Vec<Shape>) -> Vec<Drawn> {
    let font = theme().font_family().map(str::to_string);
    let drawn = |shape: Shape| {
        let (fill, line) = match &shape.mark {
            Mark::Outline { fill, stroke, .. } => (
                fill.as_ref().map(|fill| ground(fill, shape.opacity)),
                stroke.map(|(_, color)| rgba(color.alpha(shape.opacity))),
            ),
            Mark::Label { color, .. } => (None, Some(rgba(color.alpha(shape.opacity)))),
        };
        Drawn { shape, fill, line, font: font.clone() }
    };
    shapes.into_iter().map(drawn).collect()
}

/// The weight as Pango has it.
pub(super) fn pango_weight(weight: Weight) -> pango::Weight {
    match weight {
        Weight::Regular => pango::Weight::Normal,
        Weight::Medium => pango::Weight::Medium,
        Weight::Semibold => pango::Weight::Semibold,
        Weight::Bold => pango::Weight::Bold,
    }
}

/// A text of a canvas, laid out as it is drawn.
fn letters(on: &gtk4::Widget, text: &str, size: f64, weight: Weight, font: Option<&str>) -> pango::Layout {
    let layout = on.create_pango_layout(Some(text));
    let mut look = on.pango_context().font_description().unwrap_or_default();
    if let Some(font) = font {
        look.set_family(font);
    }
    look.set_weight(pango_weight(weight));
    look.set_size(pango_size(size));
    layout.set_font_description(Some(&look));
    layout
}

/// The width of a text, how far it goes above its line, and the height of a line.
pub(crate) fn measure_text(text: &str, size: f64, weight: Weight, font: Option<&str>) -> (f64, f64, f64) {
    let Some(window) = super::app_window() else { return (0.0, 0.0, 0.0) };
    let layout = letters(window.upcast_ref(), text, size, weight, font);
    let (width, height) = layout.pixel_size();
    (f64::from(width), f64::from(layout.baseline()) / f64::from(pango::SCALE), f64::from(height))
}

/// Draws the shapes of a canvas. `on` makes the layouts for its texts.
pub(super) fn draw_shapes(snapshot: &gtk4::Snapshot, on: &gtk4::Widget, shapes: &[Drawn]) {
    let bounds = rect(on.width() as f32, on.height() as f32);
    for Drawn { shape, fill, line, font } in shapes {
        match &shape.mark {
            Mark::Outline { segments, stroke, dash, .. } => {
                let to = snapshot.append_cairo(&bounds);
                trace(&to, segments);
                let size = to.path_extents().unwrap_or_default();
                if let Some(fill) = fill {
                    match fill {
                        Ground::Color(color) => ink(&to, *color),
                        Ground::Shades(ends, stops) => shade(&to, *ends, stops, size),
                    }
                    let _ = to.fill_preserve();
                }
                if let (Some((width, _)), Some(color)) = (stroke, line) {
                    ink(&to, *color);
                    to.set_line_width(*width);
                    to.set_line_join(cairo::LineJoin::Round);
                    if *dash > 0.0 {
                        to.set_dash(&[*dash, *dash], 0.0);
                    } else {
                        to.set_line_cap(cairo::LineCap::Round);
                    }
                    let _ = to.stroke();
                }
            }
            Mark::Label { text, at, size, weight, font: own, align, .. } => {
                let layout = letters(on, text, *size, *weight, own.as_deref().or(font.as_deref()));
                let (width, _) = layout.pixel_size();
                let part = match align {
                    Align::Start | Align::Stretch => 0.0,
                    Align::Center => 0.5,
                    Align::End => 1.0,
                };
                // The place is that of the line on which the letters stand.
                let above = f64::from(layout.baseline()) / f64::from(pango::SCALE);
                let place = ((at.x - f64::from(width) * part) as f32, (at.y - above) as f32);
                snapshot.save();
                snapshot.translate(&graphene::Point::new(place.0, place.1));
                snapshot.append_layout(&layout, &line.unwrap_or(gdk::RGBA::BLACK));
                snapshot.restore();
            }
        }
    }
}

/// A size of texts for Pango. It counts in points of 1/72 inch on a screen with 96 to the inch.
/// Unlike a size in pixels these grow with the size of texts that people set in the system.
pub(super) fn pango_size(size: f64) -> i32 {
    (size * 72.0 / 96.0 * f64::from(pango::SCALE)).round() as i32
}

/// Fills with a gradient over the bounds of a shape.
fn shade(
    to: &cairo::Context,
    ends: Option<((f64, f64), (f64, f64))>,
    stops: &[(f64, gdk::RGBA)],
    (left, top, right, bottom): (f64, f64, f64, f64),
) {
    let (width, height) = ((right - left).max(0.001), (bottom - top).max(0.001));
    let add = |gradient: &cairo::Gradient| {
        for (at, color) in stops {
            let part = f64::from;
            gradient.add_color_stop_rgba(
                *at,
                part(color.red()),
                part(color.green()),
                part(color.blue()),
                part(color.alpha()),
            );
        }
    };
    // In parts of the size, which makes an ellipse out of a circle.
    let matrix = cairo::Matrix::new(1.0 / width, 0.0, 0.0, 1.0 / height, -left / width, -top / height);
    let _ = match ends {
        Some((from, end)) => {
            let gradient = cairo::LinearGradient::new(from.0, from.1, end.0, end.1);
            gradient.set_matrix(matrix);
            add(&gradient);
            to.set_source(&gradient)
        }
        None => {
            let gradient = cairo::RadialGradient::new(0.5, 0.5, 0.0, 0.5, 0.5, 0.5);
            gradient.set_matrix(matrix);
            add(&gradient);
            to.set_source(&gradient)
        }
    };
}

type Resized = Box<dyn Fn(i32, i32)>;
type Draw = Box<dyn Fn(&gtk4::Snapshot, &gtk4::Widget)>;

#[derive(Default)]
pub struct DrawState {
    draw: RefCell<Option<Draw>>,
    size: Cell<(i32, i32)>,
    resized: RefCell<Option<Resized>>,
}

#[glib::object_subclass]
impl ObjectSubclass for DrawState {
    const NAME: &'static str = "UxideDrawing";
    type Type = DrawView;
    type ParentType = gtk4::Widget;
}

impl ObjectImpl for DrawState {}

impl WidgetImpl for DrawState {
    fn measure(&self, orientation: gtk4::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
        let (width, height) = self.size.get();
        (0, if orientation == gtk4::Orientation::Horizontal { width } else { height }, -1, -1)
    }

    fn size_allocate(&self, width: i32, height: i32, _baseline: i32) {
        if let Some(resized) = &*self.resized.borrow() {
            resized(width, height);
        }
    }

    fn snapshot(&self, snapshot: &gtk4::Snapshot) {
        if let Some(draw) = &*self.draw.borrow() {
            draw(snapshot, self.obj().upcast_ref());
        }
    }
}

glib::wrapper! {
    /// A widget that is only a drawing: an icon or a canvas.
    pub struct DrawView(ObjectSubclass<DrawState>)
        @extends gtk4::Widget,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget;
}

impl DrawView {
    pub(super) fn new(size: f64) -> DrawView {
        let view: DrawView = glib::Object::builder().property("accessible-role", gtk4::AccessibleRole::Img).build();
        view.imp().size.set((size.ceil() as i32, size.ceil() as i32));
        view
    }

    pub(super) fn show(&self, draw: impl Fn(&gtk4::Snapshot, &gtk4::Widget) + 'static) {
        self.imp().draw.replace(Some(Box::new(draw)));
        self.queue_draw();
    }

    /// Runs while GTK gives the widgets their places, so `run` must not change any.
    pub(super) fn on_resize(&self, run: impl Fn(i32, i32) + 'static) {
        self.imp().resized.replace(Some(Box::new(run)));
    }
}

/// An icon in a color that may follow signals and the theme.
pub(super) fn icon(path: &str, size: f64, stroke: f64, color: Prop<Color>) -> DrawView {
    let view = DrawView::new(size);
    let segments: std::rc::Rc<[Segment]> = parse_path(path).into();
    let target = view.clone();
    effect(move || {
        let (segments, color) = (segments.clone(), rgba(color.current()));
        target.show(move |snapshot, view| {
            let to = snapshot.append_cairo(&rect(view.width() as f32, view.height() as f32));
            draw_icon(&to, &segments, size, stroke, color);
        });
    });
    view.set_can_target(false);
    view
}
