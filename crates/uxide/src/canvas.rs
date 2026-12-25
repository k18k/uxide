//! Shapes for [`Canvas`](crate::Canvas): charts and drawings of your own.
//!
//! Every shape becomes lines and curves here. The platform draws them itself:
//! Core Graphics on iOS, `android.graphics.Canvas` on Android and SVG in a
//! browser.

use crate::gradient::Fill;
use crate::icon::{Segment, parse_path};
use crate::view::{Align, Color, Weight};

/// How large a canvas is, in points.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

/// A place on a canvas, in points from its top left corner.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl<X: Into<f64>, Y: Into<f64>> From<(X, Y)> for Point {
    fn from((x, y): (X, Y)) -> Point {
        Point { x: x.into(), y: y.into() }
    }
}

/// What a shape draws. The backends and tests read it; build shapes with the
/// functions of [`Shape`].
#[derive(Debug, Clone, PartialEq)]
pub enum Mark {
    Outline {
        segments: Vec<Segment>,
        /// A gradient runs over the area of the shape.
        fill: Option<Fill>,
        /// The width and the color of the line.
        stroke: Option<(f64, Color)>,
        /// The length of the dashes and of the gaps between them; 0 is a full line.
        dash: f64,
    },
    Label {
        text: String,
        at: Point,
        size: f64,
        weight: Weight,
        color: Color,
        align: Align,
    },
}

/// One thing on a [`Canvas`](crate::Canvas). Later shapes cover earlier ones.
///
/// ```
/// use uxide::prelude::*;
///
/// let shapes = vec![
///     Shape::bar(0, 40, 24, 140).corner_radius(4).fill(Color::Surface),
///     Shape::line([(0, 100), (40, 60), (80, 75)], 2, Color::Accent),
///     Shape::text("Jan", 12, 196).font_size(11).align(Align::Center),
/// ];
/// # assert_eq!(shapes.len(), 3);
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub mark: Mark,
    /// 0 is invisible, 1 is solid.
    pub opacity: f64,
}

/// How far the control points of a curve are for a quarter of a circle.
const QUARTER: f64 = 0.552_284_75;

/// A rectangle with round corners, clockwise from the end of the first one.
fn rounded(x: f64, y: f64, width: f64, height: f64, radius: f64) -> Vec<Segment> {
    let (right, bottom) = (x + width, y + height);
    let radius = radius.min(width / 2.0).min(height / 2.0).max(0.0);
    if radius == 0.0 {
        return vec![
            Segment::MoveTo(x, y),
            Segment::LineTo(right, y),
            Segment::LineTo(right, bottom),
            Segment::LineTo(x, bottom),
            Segment::Close,
        ];
    }
    let near = radius * (1.0 - QUARTER);
    vec![
        Segment::MoveTo(x + radius, y),
        Segment::LineTo(right - radius, y),
        Segment::CurveTo(right - near, y, right, y + near, right, y + radius),
        Segment::LineTo(right, bottom - radius),
        Segment::CurveTo(right, bottom - near, right - near, bottom, right - radius, bottom),
        Segment::LineTo(x + radius, bottom),
        Segment::CurveTo(x + near, bottom, x, bottom - near, x, bottom - radius),
        Segment::LineTo(x, y + radius),
        Segment::CurveTo(x, y + near, x + near, y, x + radius, y),
        Segment::Close,
    ]
}

fn through<P: Into<Point>>(points: impl IntoIterator<Item = P>) -> Vec<Segment> {
    let place = |(index, point): (usize, P)| {
        let Point { x, y } = point.into();
        if index == 0 { Segment::MoveTo(x, y) } else { Segment::LineTo(x, y) }
    };
    points.into_iter().enumerate().map(place).collect()
}

impl Shape {
    fn outline(segments: Vec<Segment>, fill: Option<Fill>, stroke: Option<(f64, Color)>) -> Shape {
        Shape { mark: Mark::Outline { segments, fill, stroke, dash: 0.0 }, opacity: 1.0 }
    }

    /// A line through the points.
    pub fn line<P: Into<Point>>(points: impl IntoIterator<Item = P>, width: impl Into<f64>, color: Color) -> Shape {
        Shape::outline(through(points), None, Some((width.into(), color)))
    }

    /// The filled area between the points. The last one is joined to the first.
    pub fn area<P: Into<Point>>(points: impl IntoIterator<Item = P>, fill: impl Into<Fill>) -> Shape {
        let mut segments = through(points);
        segments.push(Segment::Close);
        Shape::outline(segments, Some(fill.into()), None)
    }

    /// A filled circle around a point.
    pub fn dot(x: impl Into<f64>, y: impl Into<f64>, radius: impl Into<f64>, fill: impl Into<Fill>) -> Shape {
        let (x, y, radius) = (x.into(), y.into(), radius.into());
        let circle = rounded(x - radius, y - radius, radius * 2.0, radius * 2.0, radius);
        Shape::outline(circle, Some(fill.into()), None)
    }

    /// A rectangle from its top left corner, in the accent color.
    pub fn bar(x: impl Into<f64>, y: impl Into<f64>, width: impl Into<f64>, height: impl Into<f64>) -> Shape {
        let bar = rounded(x.into(), y.into(), width.into(), height.into(), 0.0);
        Shape::outline(bar, Some(Color::Accent.into()), None)
    }

    /// Any outline as SVG path data (the `d` attribute), filled.
    pub fn path(data: &str, fill: impl Into<Fill>) -> Shape {
        Shape::outline(parse_path(data), Some(fill.into()), None)
    }

    /// A text whose baseline starts at this place; with [`align`](Shape::align)
    /// it is centered there or ends there.
    pub fn text(text: impl Into<String>, x: impl Into<f64>, y: impl Into<f64>) -> Shape {
        let label = Mark::Label {
            text: text.into(),
            at: Point { x: x.into(), y: y.into() },
            size: 13.0,
            weight: Weight::Regular,
            color: Color::SecondaryText,
            align: Align::Start,
        };
        Shape { mark: label, opacity: 1.0 }
    }

    /// The color or the gradient of the inside, or the color of a text. A
    /// text takes the first color of a gradient.
    pub fn fill(mut self, new: impl Into<Fill>) -> Shape {
        let new = new.into();
        match &mut self.mark {
            Mark::Outline { fill, .. } => *fill = Some(new),
            Mark::Label { color, .. } => {
                *color = match new {
                    Fill::Color(color) => color,
                    Fill::Gradient(gradient) => gradient.stops()[0].1,
                }
            }
        }
        self
    }

    /// Draws only the line around the shape, not its inside.
    pub fn hollow(mut self) -> Shape {
        if let Mark::Outline { fill, .. } = &mut self.mark {
            *fill = None;
        }
        self
    }

    /// Adds a line around the shape.
    pub fn stroke(mut self, width: impl Into<f64>, color: Color) -> Shape {
        if let Mark::Outline { stroke, .. } = &mut self.mark {
            *stroke = Some((width.into(), color));
        }
        self
    }

    /// Breaks the line into dashes of this length.
    pub fn dashed(mut self, length: impl Into<f64>) -> Shape {
        if let Mark::Outline { dash, .. } = &mut self.mark {
            *dash = length.into();
        }
        self
    }

    /// Rounds the corners of a [`bar`](Shape::bar).
    pub fn corner_radius(mut self, radius: impl Into<f64>) -> Shape {
        if let Mark::Outline { segments, .. } = &mut self.mark
            && let [
                Segment::MoveTo(x, y),
                Segment::LineTo(..),
                Segment::LineTo(right, bottom),
                Segment::LineTo(..),
                Segment::Close,
            ] = segments[..]
        {
            *segments = rounded(x, y, right - x, bottom - y, radius.into());
        }
        self
    }

    /// 0 is invisible, 1 is solid.
    pub fn opacity(mut self, opacity: impl Into<f64>) -> Shape {
        self.opacity = opacity.into();
        self
    }

    /// The size of a text; 13 by default.
    pub fn font_size(mut self, points: impl Into<f64>) -> Shape {
        if let Mark::Label { size, .. } = &mut self.mark {
            *size = points.into();
        }
        self
    }

    pub fn weight(mut self, new: Weight) -> Shape {
        if let Mark::Label { weight, .. } = &mut self.mark {
            *weight = new;
        }
        self
    }

    /// Whether a text starts, is centered or ends at its place.
    pub fn align(mut self, new: Align) -> Shape {
        if let Mark::Label { align, .. } = &mut self.mark {
            *align = new;
        }
        self
    }
}
