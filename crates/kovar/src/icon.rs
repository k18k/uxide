//! Icons drawn from SVG path data, so they look the same on every platform.
//!
//! ```
//! use kovar::prelude::*;
//!
//! let home = view! { Icon { path: icons::HOME, size: 20, color: Color::Accent } };
//! # let _ = home;
//! ```
//!
//! [`icons`] holds a starter set. Any icon set that draws 24x24 outlines
//! works: paste the `d` attribute of its `<path>` as the `path`. Icons made
//! of several shapes are written as one path with several `M` commands.

/// A starter set of outline icons on a 24x24 grid.
pub mod icons {
    pub const HOME: &str = "M3 11 12 3l9 8 M5 9.5V21h5v-6h4v6h5V9.5";
    pub const USER: &str = "M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8Z M4 21a8 8 0 0 1 16 0";
    pub const USERS: &str = "M9 11a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7Z M2 20a7 7 0 0 1 14 0 M16 4.5a3.5 3.5 0 0 1 0 6.5 M18 14.5a6 6 0 0 1 4 5.5";
    pub const SETTINGS: &str = "M4 6h10 M18 6h2 M4 12h4 M12 12h8 M4 18h12 M20 18h0 M16 4v4 M10 10v4 M18 16v4";
    pub const SEARCH: &str = "M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14Z M20 20l-4-4";
    pub const PLUS: &str = "M12 5v14 M5 12h14";
    pub const MINUS: &str = "M5 12h14";
    pub const CHECK: &str = "M5 12.5 10 17.5 19 7";
    pub const CLOSE: &str = "M6 6l12 12 M18 6 6 18";
    pub const CHEVRON_LEFT: &str = "M15 5l-7 7 7 7";
    pub const CHEVRON_RIGHT: &str = "M9 5l7 7-7 7";
    pub const CHEVRON_UP: &str = "M5 15l7-7 7 7";
    pub const CHEVRON_DOWN: &str = "M5 9l7 7 7-7";
    pub const ARROW_LEFT: &str = "M19 12H5 M11 6l-6 6 6 6";
    pub const ARROW_RIGHT: &str = "M5 12h14 M13 6l6 6-6 6";
    pub const MENU: &str = "M4 6h16 M4 12h16 M4 18h16";
    pub const MORE: &str = "M5 12h.01 M12 12h.01 M19 12h.01";
    pub const CALENDAR: &str =
        "M5 5h14a1 1 0 0 1 1 1v13a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1Z M4 10h16 M8 3v4 M16 3v4";
    pub const CLOCK: &str = "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18Z M12 7v5l3 2";
    pub const LIST: &str = "M9 6h11 M9 12h11 M9 18h11 M4 6h.01 M4 12h.01 M4 18h.01";
    pub const EDIT: &str = "M4 20h4L19 9l-4-4L4 16v4Z M13.5 6.5l4 4";
    pub const TRASH: &str = "M4 7h16 M9 7V4h6v3 M6 7l1 13h10l1-13 M10 11v6 M14 11v6";
    pub const BELL: &str = "M6 17V11a6 6 0 0 1 12 0v6l2 2H4l2-2Z M10 21h4";
    pub const MAIL: &str =
        "M4 6h16a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1Z M3.5 7.5 12 13l8.5-5.5";
    pub const PHONE: &str =
        "M5 4h4l2 5-2.5 1.5a11 11 0 0 0 5 5L15 13l5 2v4a1 1 0 0 1-1 1A16 16 0 0 1 4 5a1 1 0 0 1 1-1Z";
    pub const LOCK: &str =
        "M6 11h12a1 1 0 0 1 1 1v8a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1v-8a1 1 0 0 1 1-1Z M8 11V8a4 4 0 0 1 8 0v3";
    pub const CAMERA: &str = "M4 8h3l2-3h6l2 3h3a1 1 0 0 1 1 1v9a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V9a1 1 0 0 1 1-1Z M12 17a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7Z";
    pub const IMAGE: &str =
        "M5 4h14a1 1 0 0 1 1 1v14a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1Z M4 16l5-5 4 4 3-3 4 4 M15 9h.01";
    pub const SHARE: &str = "M12 15V3 M7 8l5-5 5 5 M5 13v6a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-6";
    pub const STAR: &str = "M12 3l2.7 5.8 6.3.8-4.6 4.4 1.2 6.3L12 17.2 6.4 20.3l1.2-6.3L3 9.6l6.3-.8L12 3Z";
    pub const HEART: &str = "M12 20S4 15 4 9.5A4.5 4.5 0 0 1 12 7a4.5 4.5 0 0 1 8 2.5C20 15 12 20 12 20Z";
    pub const INFO: &str = "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18Z M12 11v6 M12 7.5h.01";
    pub const ALERT: &str = "M12 4 2.5 20h19L12 4Z M12 10v5 M12 17.5h.01";
    pub const REFRESH: &str = "M20 12a8 8 0 1 1-2.5-5.8 M20 4v4h-4";
    pub const EYE: &str = "M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7S2 12 2 12Z M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6Z";
    pub const LOG_OUT: &str = "M10 4H5a1 1 0 0 0-1 1v14a1 1 0 0 0 1 1h5 M15 8l4 4-4 4 M19 12H9";
    pub const BUILDING: &str =
        "M5 21V4a1 1 0 0 1 1-1h8a1 1 0 0 1 1 1v17 M15 9h3a1 1 0 0 1 1 1v11 M3 21h18 M9 7h2 M9 11h2 M9 15h2";
    pub const FILE: &str = "M7 3h7l5 5v12a1 1 0 0 1-1 1H7a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1Z M14 3v5h5";
}

/// One step of an outline, in absolute coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Segment {
    MoveTo(f64, f64),
    LineTo(f64, f64),
    /// Two control points, then the end point.
    CurveTo(f64, f64, f64, f64, f64, f64),
    Close,
}

/// Turns SVG path data into absolute moves, lines and cubic curves, which is
/// what every platform's drawing API understands. Unknown or malformed input
/// ends the outline early instead of failing.
pub fn parse_path(data: &str) -> Vec<Segment> {
    let mut numbers = Tokens::new(data);
    let mut segments = Vec::new();
    let (mut x, mut y) = (0.0, 0.0);
    let (mut start_x, mut start_y) = (0.0, 0.0);
    // The previous curve's second control point, for the smooth commands.
    let mut control: Option<(f64, f64)> = None;
    let mut command = ' ';

    loop {
        match numbers.command() {
            Some(next) => command = next,
            None if numbers.at_number() && command != ' ' => {
                // A repeated command; after a move, more pairs are lines.
                if command == 'M' {
                    command = 'L';
                } else if command == 'm' {
                    command = 'l';
                }
            }
            None => break,
        }
        let relative = command.is_ascii_lowercase();
        let (base_x, base_y) = if relative { (x, y) } else { (0.0, 0.0) };
        let mut next_control = None;
        match command.to_ascii_uppercase() {
            'M' => {
                let (Some(px), Some(py)) = (numbers.number(), numbers.number()) else { break };
                (x, y) = (base_x + px, base_y + py);
                (start_x, start_y) = (x, y);
                segments.push(Segment::MoveTo(x, y));
            }
            'L' => {
                let (Some(px), Some(py)) = (numbers.number(), numbers.number()) else { break };
                (x, y) = (base_x + px, base_y + py);
                segments.push(Segment::LineTo(x, y));
            }
            'H' => {
                let Some(px) = numbers.number() else { break };
                x = base_x + px;
                segments.push(Segment::LineTo(x, y));
            }
            'V' => {
                let Some(py) = numbers.number() else { break };
                y = base_y + py;
                segments.push(Segment::LineTo(x, y));
            }
            'C' | 'S' => {
                let (x1, y1) = if command.eq_ignore_ascii_case(&'C') {
                    let (Some(px), Some(py)) = (numbers.number(), numbers.number()) else { break };
                    (base_x + px, base_y + py)
                } else {
                    // Smooth: mirror the previous control point.
                    control.map_or((x, y), |(cx, cy)| (2.0 * x - cx, 2.0 * y - cy))
                };
                let (Some(px2), Some(py2), Some(px), Some(py)) =
                    (numbers.number(), numbers.number(), numbers.number(), numbers.number())
                else {
                    break;
                };
                let (x2, y2) = (base_x + px2, base_y + py2);
                (x, y) = (base_x + px, base_y + py);
                segments.push(Segment::CurveTo(x1, y1, x2, y2, x, y));
                next_control = Some((x2, y2));
            }
            'Q' => {
                let (Some(pqx), Some(pqy), Some(px), Some(py)) =
                    (numbers.number(), numbers.number(), numbers.number(), numbers.number())
                else {
                    break;
                };
                let (qx, qy) = (base_x + pqx, base_y + pqy);
                let (end_x, end_y) = (base_x + px, base_y + py);
                // A quadratic curve as the equivalent cubic.
                segments.push(Segment::CurveTo(
                    x + 2.0 / 3.0 * (qx - x),
                    y + 2.0 / 3.0 * (qy - y),
                    end_x + 2.0 / 3.0 * (qx - end_x),
                    end_y + 2.0 / 3.0 * (qy - end_y),
                    end_x,
                    end_y,
                ));
                (x, y) = (end_x, end_y);
            }
            'A' => {
                let (Some(rx), Some(ry), Some(rotation), Some(large), Some(sweep), Some(px), Some(py)) = (
                    numbers.number(),
                    numbers.number(),
                    numbers.number(),
                    numbers.flag(),
                    numbers.flag(),
                    numbers.number(),
                    numbers.number(),
                ) else {
                    break;
                };
                let (end_x, end_y) = (base_x + px, base_y + py);
                arc(&mut segments, (x, y), (rx, ry), rotation, large, sweep, (end_x, end_y));
                (x, y) = (end_x, end_y);
            }
            'Z' => {
                segments.push(Segment::Close);
                (x, y) = (start_x, start_y);
            }
            _ => break,
        }
        control = next_control;
    }
    segments
}

/// Appends an elliptical arc as cubic curves (the SVG "endpoint" form).
fn arc(
    segments: &mut Vec<Segment>,
    (x1, y1): (f64, f64),
    (mut rx, mut ry): (f64, f64),
    rotation_degrees: f64,
    large: bool,
    sweep: bool,
    (x2, y2): (f64, f64),
) {
    if (x1 - x2).abs() < 1e-9 && (y1 - y2).abs() < 1e-9 {
        return;
    }
    (rx, ry) = (rx.abs(), ry.abs());
    if rx < 1e-9 || ry < 1e-9 {
        segments.push(Segment::LineTo(x2, y2));
        return;
    }
    let (sin, cos) = rotation_degrees.to_radians().sin_cos();
    // The start point in the ellipse's own, unrotated frame.
    let (dx, dy) = ((x1 - x2) / 2.0, (y1 - y2) / 2.0);
    let (px, py) = (cos * dx + sin * dy, -sin * dx + cos * dy);
    // Radii too small to span the points are scaled up, as the SVG rules say.
    let scale = (px * px) / (rx * rx) + (py * py) / (ry * ry);
    if scale > 1.0 {
        rx *= scale.sqrt();
        ry *= scale.sqrt();
    }
    let numerator = rx * rx * ry * ry - rx * rx * py * py - ry * ry * px * px;
    let denominator = rx * rx * py * py + ry * ry * px * px;
    let mut factor = (numerator / denominator).max(0.0).sqrt();
    if large == sweep {
        factor = -factor;
    }
    let (center_px, center_py) = (factor * rx * py / ry, -factor * ry * px / rx);
    let center_x = cos * center_px - sin * center_py + (x1 + x2) / 2.0;
    let center_y = sin * center_px + cos * center_py + (y1 + y2) / 2.0;

    let angle = |ux: f64, uy: f64| uy.atan2(ux);
    let start = angle((px - center_px) / rx, (py - center_py) / ry);
    let mut delta = angle((-px - center_px) / rx, (-py - center_py) / ry) - start;
    if sweep && delta < 0.0 {
        delta += std::f64::consts::TAU;
    } else if !sweep && delta > 0.0 {
        delta -= std::f64::consts::TAU;
    }

    // At most a quarter turn per curve keeps the approximation tight.
    let pieces = (delta.abs() / std::f64::consts::FRAC_PI_2).ceil().max(1.0) as usize;
    let step = delta / pieces as f64;
    let handle = 4.0 / 3.0 * (step / 4.0).tan();
    let point = |theta: f64| {
        let (s, c) = theta.sin_cos();
        (center_x + cos * rx * c - sin * ry * s, center_y + sin * rx * c + cos * ry * s)
    };
    let tangent = |theta: f64| {
        let (s, c) = theta.sin_cos();
        (-cos * rx * s - sin * ry * c, -sin * rx * s + cos * ry * c)
    };
    for piece in 0..pieces {
        let (from, to) = (start + step * piece as f64, start + step * (piece + 1) as f64);
        let ((from_x, from_y), (to_x, to_y)) = (point(from), point(to));
        let ((from_dx, from_dy), (to_dx, to_dy)) = (tangent(from), tangent(to));
        segments.push(Segment::CurveTo(
            from_x + handle * from_dx,
            from_y + handle * from_dy,
            to_x - handle * to_dx,
            to_y - handle * to_dy,
            to_x,
            to_y,
        ));
    }
}

/// Reads commands and numbers out of path data.
struct Tokens<'a> {
    rest: &'a str,
}

impl<'a> Tokens<'a> {
    fn new(data: &'a str) -> Self {
        Tokens { rest: data }
    }

    fn skip_separators(&mut self) {
        self.rest = self.rest.trim_start_matches(|c: char| c.is_whitespace() || c == ',');
    }

    fn at_number(&mut self) -> bool {
        self.skip_separators();
        self.rest.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '-' | '+' | '.'))
    }

    fn command(&mut self) -> Option<char> {
        self.skip_separators();
        let first = self.rest.chars().next().filter(char::is_ascii_alphabetic)?;
        self.rest = &self.rest[1..];
        Some(first)
    }

    fn number(&mut self) -> Option<f64> {
        self.skip_separators();
        let bytes = self.rest.as_bytes();
        let mut end = 0;
        let mut seen_dot = false;
        while end < bytes.len() {
            let c = bytes[end] as char;
            let accepted = c.is_ascii_digit()
                || (matches!(c, '-' | '+') && (end == 0 || matches!(bytes[end - 1] as char, 'e' | 'E')))
                || (c == '.' && !seen_dot)
                || (matches!(c, 'e' | 'E') && end > 0);
            if !accepted {
                break;
            }
            seen_dot |= c == '.';
            end += 1;
        }
        let value = self.rest[..end].parse().ok()?;
        self.rest = &self.rest[end..];
        Some(value)
    }

    /// An arc flag: a single `0` or `1`, which may touch the next number.
    fn flag(&mut self) -> Option<bool> {
        self.skip_separators();
        let flag = match self.rest.chars().next()? {
            '0' => false,
            '1' => true,
            _ => return None,
        };
        self.rest = &self.rest[1..];
        Some(flag)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_relative_moves_and_closing() {
        assert_eq!(
            parse_path("M2 3l4 0v5H2z"),
            [
                Segment::MoveTo(2.0, 3.0),
                Segment::LineTo(6.0, 3.0),
                Segment::LineTo(6.0, 8.0),
                Segment::LineTo(2.0, 8.0),
                Segment::Close,
            ]
        );
    }

    #[test]
    fn numbers_may_touch_and_pairs_after_a_move_are_lines() {
        assert_eq!(
            parse_path("M3 11 12 3l9 8M.5-.5"),
            [
                Segment::MoveTo(3.0, 11.0),
                Segment::LineTo(12.0, 3.0),
                Segment::LineTo(21.0, 11.0),
                Segment::MoveTo(0.5, -0.5),
            ]
        );
    }

    #[test]
    fn a_half_circle_arc_ends_where_it_should_and_passes_through_the_top() {
        // From (0,0) to (10,0) with radius 5: two quarter-turn curves.
        let segments = parse_path("M0 0a5 5 0 0 1 10 0");
        assert_eq!(segments.len(), 3);
        let Segment::CurveTo(.., middle_x, middle_y) = segments[1] else { panic!("a curve") };
        let Segment::CurveTo(.., end_x, end_y) = segments[2] else { panic!("a curve") };
        assert!((middle_x - 5.0).abs() < 1e-6 && (middle_y + 5.0).abs() < 1e-6);
        assert!((end_x - 10.0).abs() < 1e-6 && end_y.abs() < 1e-6);
    }

    #[test]
    fn every_built_in_icon_parses_to_the_end() {
        for (name, path) in [
            ("HOME", icons::HOME),
            ("USER", icons::USER),
            ("USERS", icons::USERS),
            ("SETTINGS", icons::SETTINGS),
            ("SEARCH", icons::SEARCH),
            ("CALENDAR", icons::CALENDAR),
            ("CLOCK", icons::CLOCK),
            ("EDIT", icons::EDIT),
            ("TRASH", icons::TRASH),
            ("BELL", icons::BELL),
            ("MAIL", icons::MAIL),
            ("PHONE", icons::PHONE),
            ("LOCK", icons::LOCK),
            ("CAMERA", icons::CAMERA),
            ("IMAGE", icons::IMAGE),
            ("SHARE", icons::SHARE),
            ("STAR", icons::STAR),
            ("HEART", icons::HEART),
            ("INFO", icons::INFO),
            ("ALERT", icons::ALERT),
            ("REFRESH", icons::REFRESH),
            ("EYE", icons::EYE),
            ("LOG_OUT", icons::LOG_OUT),
            ("BUILDING", icons::BUILDING),
            ("FILE", icons::FILE),
            ("LIST", icons::LIST),
            ("MORE", icons::MORE),
        ] {
            let moves = path.matches(['M', 'm']).count();
            let parsed = parse_path(path).iter().filter(|segment| matches!(segment, Segment::MoveTo(..))).count();
            assert_eq!(parsed, moves, "icon {name} stopped parsing early");
            for segment in parse_path(path) {
                let inside = |v: f64| (-1.0..=25.0).contains(&v);
                let ok = match segment {
                    Segment::MoveTo(x, y) | Segment::LineTo(x, y) | Segment::CurveTo(.., x, y) => {
                        inside(x) && inside(y)
                    }
                    Segment::Close => true,
                };
                assert!(ok, "icon {name} leaves the 24x24 grid: {segment:?}");
            }
        }
    }
}
