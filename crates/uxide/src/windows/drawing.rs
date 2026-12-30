//! `Icon` and `Canvas`: shapes of WinUI, which draws them sharp at every scale of the screen.

use std::cell::Cell;
use std::rc::Rc;

use windows_core::Interface;

use super::bindings::{
    BezierSegment, Canvas, DoubleCollection, FontFamily, FontWeight, FrameworkElement, Geometry, LineSegment, Panel,
    Path, PathFigure, PathGeometry, PathSegment, PenLineCap, PenLineJoin, Point as Native, PointerRoutedEventArgs,
    Shape as NativeShape, Size as NativeSize, TextBlock, UIElement,
};
use super::boxes::{Built, view};
use super::{Here, base, did, keep, look, soon};
use crate::canvas::{Mark, Point, Shape, Size};
use crate::icon::{Segment, parse_path};
use crate::platform::guard;
use crate::reactive::{effect, signal};
use crate::theme::theme;
use crate::view::{Align, Color, Prop, Weight};

/// The outline of an icon or a shape, `scale` times as large.
fn geometry(segments: &[Segment], scale: f64) -> Geometry {
    let point = |x: f64, y: f64| Native { x: (x * scale) as f32, y: (y * scale) as f32 };
    let all = did(PathGeometry::new());
    let figures = did(all.Figures());
    let mut figure: Option<PathFigure> = None;
    let mut start = (0.0, 0.0);
    let begin = |x: f64, y: f64| {
        let figure = did(PathFigure::new());
        did(figure.SetStartPoint(point(x, y)));
        did(figures.Append(&figure));
        figure
    };
    for segment in segments {
        let part: PathSegment = match *segment {
            Segment::MoveTo(x, y) => {
                start = (x, y);
                figure = Some(begin(x, y));
                continue;
            }
            Segment::Close => {
                if let Some(figure) = figure.take() {
                    did(figure.SetIsClosed(true));
                }
                continue;
            }
            Segment::LineTo(x, y) => {
                let line = did(LineSegment::new());
                did(line.SetPoint(point(x, y)));
                base(&line)
            }
            Segment::CurveTo(x1, y1, x2, y2, x, y) => {
                let curve = did(BezierSegment::new());
                did(curve.SetPoint1(point(x1, y1)));
                did(curve.SetPoint2(point(x2, y2)));
                did(curve.SetPoint3(point(x, y)));
                base(&curve)
            }
        };
        // After a `Z` a path goes on from where the closed part began.
        let figure = figure.get_or_insert_with(|| begin(start.0, start.1));
        did(did(figure.Segments()).Append(&part));
    }
    base(&all)
}

fn round(shape: &NativeShape) {
    did(shape.SetStrokeStartLineCap(PenLineCap::Round));
    did(shape.SetStrokeEndLineCap(PenLineCap::Round));
}

/// An icon in a color that may follow signals and the theme.
pub(super) fn icon(path: &str, size: f64, stroke: f64, color: Prop<Color>) -> UIElement {
    /// Icons are made for a square of this size.
    const GRID: f64 = 24.0;
    let native = did(Path::new());
    did(native.SetData(&geometry(&parse_path(path), size / GRID)));
    let shape: NativeShape = base(&native);
    did(shape.SetStrokeThickness(stroke * size / GRID));
    did(shape.SetStrokeLineJoin(PenLineJoin::Round));
    round(&shape);
    let sized: FrameworkElement = base(&native);
    did(sized.SetWidth(size));
    did(sized.SetHeight(size));
    did(base::<UIElement>(&native).SetIsHitTestVisible(false));
    effect(move || did(shape.SetStroke(&look::brush(color.current()))));
    base(&native)
}

/// Builds an `Icon`.
pub(crate) fn build_icon(element: &crate::Icon) -> Built {
    let color = element.color.clone().unwrap_or(Prop::Static(Color::Text));
    Built::View(icon(&element.path, element.size, element.stroke, color))
}

/// A text as a canvas has it.
fn letters(text: &str, size: f64, weight: Weight, font: Option<&str>) -> TextBlock {
    let native = did(TextBlock::new());
    did(native.SetText(text));
    did(native.SetFontSize(size));
    did(native.SetFontWeight(FontWeight { weight: weight.number() }));
    if let Some(font) = font {
        did(native.SetFontFamily(&did(FontFamily::CreateInstanceWithName(&super::pictures::font(
            font,
            weight.number(),
            false,
        )))));
    }
    did(base::<UIElement>(&native).Measure(NativeSize { width: f32::INFINITY, height: f32::INFINITY }));
    native
}

/// The width of a text, how far it goes above its line, and the height of a line.
pub(crate) fn measure_text(text: &str, size: f64, weight: Weight, font: Option<&str>) -> (f64, f64, f64) {
    let native = letters(text, size, weight, font);
    let size = did(base::<UIElement>(&native).DesiredSize());
    (size.width.into(), did(native.BaselineOffset()), size.height.into())
}

/// The view for one shape. Reads the theme and the appearance.
fn draw(shape: &Shape) -> UIElement {
    match &shape.mark {
        Mark::Outline { segments, fill, stroke, dash } => {
            let native = did(Path::new());
            did(native.SetData(&geometry(segments, 1.0)));
            let outline: NativeShape = base(&native);
            if let Some(fill) = fill {
                did(outline.SetFill(&look::fill(fill, shape.opacity)));
            }
            if let Some((width, color)) = stroke {
                did(outline.SetStroke(&look::brush(color.alpha(shape.opacity))));
                did(outline.SetStrokeThickness(*width));
                did(outline.SetStrokeLineJoin(PenLineJoin::Round));
                if *dash > 0.0 {
                    let dashes = did(DoubleCollection::new());
                    // WinUI counts them in widths of the line.
                    let length = dash / width.max(0.001);
                    did(dashes.Append(length));
                    did(dashes.Append(length));
                    did(outline.SetStrokeDashArray(&dashes));
                } else {
                    round(&outline);
                }
            }
            base(&native)
        }
        Mark::Label { text, at, size, weight, font, color, align } => {
            let theme = theme();
            let native = letters(text, *size, *weight, font.as_deref().or(theme.font_family()));
            did(native.SetForeground(&look::brush(color.alpha(shape.opacity))));
            let part = match align {
                Align::Start | Align::Stretch => 0.0,
                Align::Center => 0.5,
                Align::End => 1.0,
            };
            let native_view: UIElement = base(&native);
            let width = f64::from(did(native_view.DesiredSize()).width);
            // The place is that of the line on which the letters stand.
            did(Canvas::SetLeft(&native_view, at.x - width * part));
            did(Canvas::SetTop(&native_view, at.y - did(native.BaselineOffset())));
            native_view
        }
    }
}

/// Builds a `Canvas`.
pub(crate) fn build_canvas(canvas: &crate::Canvas) -> Built {
    let native = did(Canvas::new());
    let element: UIElement = base(&native);
    let panel: Panel = base(&native);
    // A drawing is the same in every language.
    did(base::<FrameworkElement>(&native).SetFlowDirection(super::bindings::FlowDirection::LeftToRight));
    let size = signal(Size::default());
    keep(did(base::<FrameworkElement>(&native).SizeChanged(move |_, change| {
        guard(|| {
            let new = did(change.ok().and_then(|change| change.NewSize()));
            let now = Size { width: new.width.into(), height: new.height.into() };
            soon(move || {
                if size.is_alive() && size.get_untracked() != now {
                    size.set(now);
                }
            });
        });
    })));
    match canvas.on_hold.clone() {
        Some(on_hold) => {
            did(panel.SetBackground(&look::nothing()));
            holds(&element, on_hold);
        }
        None => did(element.SetIsHitTestVisible(false)),
    }
    canvas.bind(size, move |shapes| {
        // In an effect, so the canvas is drawn again with new colors.
        let children = did(panel.Children());
        did(children.Clear());
        shapes.iter().for_each(|shape| did(children.Append(&draw(shape))));
    });
    view(&native)
}

/// Tells where the pointer holds the canvas, and `None` at the end.
fn holds(native: &UIElement, on_hold: Rc<dyn Fn(Option<Point>)>) {
    did(native.SetManipulationMode(super::bindings::ManipulationModes::None));
    let is_held = Rc::new(Cell::new(false));
    let place = |own: &UIElement, event: &PointerRoutedEventArgs| {
        let point = did(did(event.GetCurrentPoint(own)).Position());
        Point { x: point.x.into(), y: point.y.into() }
    };
    let own = Here::new((did(native.downgrade()), is_held.clone(), on_hold.clone()));
    keep(did(native.PointerPressed(move |_, event| {
        guard(|| {
            let (Some(native), Some(event)) = (own.0.upgrade(), event.as_ref()) else { return };
            did(native.CapturePointer(&did(event.Pointer())));
            did(event.SetHandled(true));
            own.1.set(true);
            (own.2)(Some(place(&native, event)));
        });
    })));
    let own = Here::new((did(native.downgrade()), is_held.clone(), on_hold.clone()));
    keep(did(native.PointerMoved(move |_, event| {
        guard(|| {
            if let (Some(native), Some(event), true) = (own.0.upgrade(), event.as_ref(), own.1.get()) {
                (own.2)(Some(place(&native, event)));
            }
        });
    })));
    type End = Here<(Rc<Cell<bool>>, Rc<dyn Fn(Option<Point>)>)>;
    let end = |own: End| {
        move || {
            guard(|| {
                if own.0.replace(false) {
                    (own.1)(None);
                }
            });
        }
    };
    let up = end(Here::new((is_held.clone(), on_hold.clone())));
    keep(did(native.PointerReleased(move |_, _| up())));
    let lost = end(Here::new((is_held, on_hold)));
    keep(did(native.PointerCaptureLost(move |_, _| lost())));
}
