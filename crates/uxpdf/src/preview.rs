//! A page as an SVG, to show it without a PDF reader.

use std::collections::BTreeSet;
use std::fmt::Write;

use crate::drawing::{Paint, Seg};
use crate::file::short;
use crate::image::{Kind, png_file};
use crate::layout::{Drawn, Layout, Line, Mark, Rgb};

fn color(color: Rgb) -> String {
    let [red, green, blue] = color.map(|part| (part * 255.0).round() as u8);
    format!("#{red:02x}{green:02x}{blue:02x}")
}

fn path(path: &[Seg], scale: f64) -> String {
    let mut out = String::new();
    for seg in path {
        let _ = match *seg {
            Seg::Move(x, y) => write!(out, "M{} {}", short(x), short(y * scale)),
            Seg::Line(x, y) => write!(out, "L{} {}", short(x), short(y * scale)),
            Seg::Curve([a, b, c, d, e, f]) => {
                write!(out, "C{}", [a, b * scale, c, d * scale, e, f * scale].map(short).join(" "))
            }
            Seg::Close => write!(out, "Z"),
        };
    }
    out
}

fn safe(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;")
}

fn base64(data: &[u8]) -> String {
    const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for three in data.chunks(3) {
        let bits =
            three.iter().enumerate().fold(0_u32, |bits, (index, byte)| bits | u32::from(*byte) << (16 - index * 8));
        for index in 0..4 {
            let sign = SIGNS[(bits >> (18 - index * 6) & 63) as usize];
            out.push(if index > three.len() { '=' } else { char::from(sign) });
        }
    }
    out
}

struct Preview<'a> {
    layout: &'a Layout<'a>,
    page: usize,
    out: String,
    glyphs: String,
    known: BTreeSet<(usize, u16)>,
    clips: usize,
}

pub(crate) fn svg(layout: &Layout, page: usize) -> Option<String> {
    let marks = layout.pages.get(page)?;
    let mut preview =
        Preview { layout, page, out: String::new(), glyphs: String::new(), known: BTreeSet::new(), clips: 0 };
    preview.marks(marks.iter().map(|drawn: &Drawn| &drawn.mark));
    let (width, height) = (short(layout.setup.size.0), short(layout.setup.size.1));
    Some(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width} {height}\" width=\"{width}\" height=\"{height}\">\
         <defs>{}</defs><rect width=\"100%\" height=\"100%\" fill=\"#fff\"/>{}</svg>",
        preview.glyphs, preview.out
    ))
}

impl<'a> Preview<'a> {
    fn marks(&mut self, marks: impl Iterator<Item = &'a Mark>) {
        for mark in marks {
            self.mark(mark);
        }
    }

    fn mark(&mut self, mark: &'a Mark) {
        let page = self.page;
        match mark {
            Mark::Box { x, y, width, height, radius, fill, line } => {
                let inset = line.map_or(0.0, |(thick, _)| thick / 2.0);
                let fill = fill.map_or("none".into(), color);
                let stroke = line.map_or(String::new(), |(thick, paint)| {
                    format!(" stroke=\"{}\" stroke-width=\"{}\"", color(paint), short(thick))
                });
                let [x, y, width, height, radius] = [
                    x + inset,
                    y + inset,
                    (width - 2.0 * inset).max(0.0),
                    (height - 2.0 * inset).max(0.0),
                    (radius - inset).max(0.0),
                ]
                .map(short);
                let _ = write!(
                    self.out,
                    "<rect x=\"{x}\" y=\"{y}\" width=\"{width}\" height=\"{height}\" rx=\"{radius}\" fill=\"{fill}\"{stroke}/>"
                );
            }
            Mark::Line(line) => self.line(line),
            Mark::Shape(shape) => {
                let paint = |paint: Paint| if let Paint::Fixed(paint) = paint { color(paint) } else { "#000".into() };
                let fill = shape.fill.map_or("none".into(), paint);
                let rule = if shape.even_odd { " fill-rule=\"evenodd\"" } else { "" };
                let stroke = shape.stroke.as_ref().map_or(String::new(), |stroke| {
                    let cap = ["butt", "round", "square"][usize::from(stroke.cap.min(2))];
                    let join = ["miter", "round", "bevel"][usize::from(stroke.join.min(2))];
                    let dash = stroke.dash.iter().map(|dash| short(*dash)).collect::<Vec<_>>().join(" ");
                    let dash = if dash.is_empty() { dash } else { format!(" stroke-dasharray=\"{dash}\"") };
                    format!(
                        " stroke=\"{}\" stroke-width=\"{}\" stroke-linecap=\"{cap}\" stroke-linejoin=\"{join}\"{dash}",
                        paint(stroke.paint),
                        short(stroke.width)
                    )
                });
                let _ = write!(
                    self.out,
                    "<path d=\"{}\" fill=\"{fill}\"{rule}{stroke} opacity=\"{}\"/>",
                    path(&shape.path, 1.0),
                    short(shape.opacity)
                );
            }
            Mark::Picture { x, y, width, height, index } => {
                let picture = &self.layout.pictures[*index].2;
                let (kind, data) = match (&picture.kind, png_file(picture)) {
                    (Kind::Png { .. }, Some(file)) => ("png", base64(&file)),
                    _ => ("jpeg", base64(&picture.data)),
                };
                // Browsers turn a photo upright themselves.
                let [x, y, width, height] = [*x, *y, *width, *height].map(short);
                let _ = write!(
                    self.out,
                    "<image x=\"{x}\" y=\"{y}\" width=\"{width}\" height=\"{height}\" preserveAspectRatio=\"none\" \
                     href=\"data:image/{kind};base64,{data}\"/>"
                );
            }
            Mark::Link { x, y, width, height, address } => {
                // A click inside of the preview has nowhere to go.
                let is_open = ["https://", "http://", "mailto:"].iter().any(|start| address.starts_with(start));
                if is_open {
                    let [x, y, width, height] = [*x, *y, *width, *height].map(short);
                    let _ = write!(
                        self.out,
                        "<a href=\"{}\" target=\"_blank\"><rect x=\"{x}\" y=\"{y}\" width=\"{width}\" height=\"{height}\" \
                         fill=\"transparent\"/></a>",
                        safe(address)
                    );
                }
            }
            Mark::Field { x, y, inside, value, kind, .. } => {
                let is_empty = *kind == crate::view::FieldKind::Check && value.is_empty();
                if !is_empty {
                    let _ = write!(self.out, "<g transform=\"translate({} {})\">", short(*x), short(*y));
                    self.marks(inside.iter());
                    self.out += "</g>";
                }
            }
            Mark::Begin { opacity, turn, clip } => {
                let _ = write!(self.out, "<g opacity=\"{}\"", short(*opacity));
                if let Some((degrees, x, y)) = turn {
                    let _ = write!(self.out, " transform=\"rotate({degrees} {} {})\"", short(*x), short(*y));
                }
                if let Some(clip) = clip {
                    let id = format!("p{page}c{}", self.clips);
                    self.clips += 1;
                    let _ = write!(self.glyphs, "<clipPath id=\"{id}\"><path d=\"{}\"/></clipPath>", path(clip, 1.0));
                    let _ = write!(self.out, " clip-path=\"url(#{id})\"");
                }
                self.out.push('>');
            }
            Mark::End => self.out += "</g>",
        }
    }

    fn line(&mut self, line: &Line) {
        let face = &self.layout.faces[line.face];
        let text: String = line.glyphs.iter().map(|(_, letter, _)| *letter).collect();
        let [x, y, size] = [line.x, line.y, line.size].map(short);
        let fill = color(line.color);
        if face.postscript().is_some() {
            // Its outlines are in a language of their own; the font of the browser stands in.
            let width: f64 = line.glyphs.iter().map(|(glyph, _, more)| (face.advance(*glyph) + more) * line.size).sum();
            let _ = write!(
                self.out,
                "<text x=\"{x}\" y=\"{y}\" font-size=\"{size}\" fill=\"{fill}\" textLength=\"{}\">{}</text>",
                short(width),
                safe(&text)
            );
            return;
        }
        let _ = write!(self.out, "<g fill=\"{fill}\" aria-label=\"{}\">", safe(&text));
        let mut at = line.x;
        for (glyph, letter, more) in &line.glyphs {
            if *letter != ' ' {
                let id = format!("p{}f{}g{glyph}", self.page, line.face);
                if self.known.insert((line.face, *glyph)) {
                    // Large numbers, since three digits are too few for a share of the size.
                    let outline: Vec<Seg> =
                        crate::drawing::changed(&face.drawn(*glyph), [1000.0, 0.0, 0.0, 1000.0, 0.0, 0.0]);
                    let _ = write!(self.glyphs, "<path id=\"{id}\" d=\"{}\"/>", path(&outline, -1.0));
                }
                let scale = line.size / 1000.0;
                let _ = write!(
                    self.out,
                    "<use href=\"#{id}\" transform=\"translate({} {y}) scale({scale:.5})\"/>",
                    short(at)
                );
            }
            at += (face.advance(*glyph) + more) * line.size;
        }
        self.out += "</g>";
    }
}
