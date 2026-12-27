//! Lines and areas, and how they are read from an SVG file.

use std::collections::BTreeMap;

use crate::Error;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Seg {
    Move(f64, f64),
    Line(f64, f64),
    Curve([f64; 6]),
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Paint {
    Fixed([f64; 3]),
    /// The color of the texts around.
    Current,
}

#[derive(Clone, Debug)]
pub(crate) struct Stroke {
    pub paint: Paint,
    pub width: f64,
    pub cap: u8,
    pub join: u8,
    pub dash: Vec<f64>,
}

#[derive(Clone, Debug)]
pub(crate) struct Shape {
    pub path: Vec<Seg>,
    pub fill: Option<Paint>,
    pub even_odd: bool,
    pub stroke: Option<Stroke>,
    pub opacity: f64,
}

/// A text in a drawing.
#[derive(Clone, Debug)]
pub(crate) struct Label {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub size: f64,
    /// 0 begins at the place, 1 ends there.
    pub anchor: f64,
    pub turn: f64,
    pub bold: bool,
    pub paint: Paint,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Drawing {
    pub width: f64,
    pub height: f64,
    pub shapes: Vec<Shape>,
    pub labels: Vec<Label>,
    pub warnings: Vec<String>,
}

type Matrix = [f64; 6];

/// What the second does, and then the first.
pub(crate) fn joined(a: Matrix, b: Matrix) -> Matrix {
    [
        a[0] * b[0] + a[2] * b[1],
        a[1] * b[0] + a[3] * b[1],
        a[0] * b[2] + a[2] * b[3],
        a[1] * b[2] + a[3] * b[3],
        a[0] * b[4] + a[2] * b[5] + a[4],
        a[1] * b[4] + a[3] * b[5] + a[5],
    ]
}

pub(crate) fn moved(matrix: Matrix, x: f64, y: f64) -> (f64, f64) {
    (matrix[0] * x + matrix[2] * y + matrix[4], matrix[1] * x + matrix[3] * y + matrix[5])
}

pub(crate) fn changed(path: &[Seg], matrix: Matrix) -> Vec<Seg> {
    let place = |x: f64, y: f64| moved(matrix, x, y);
    path.iter()
        .map(|seg| match *seg {
            Seg::Move(x, y) => Seg::Move(place(x, y).0, place(x, y).1),
            Seg::Line(x, y) => Seg::Line(place(x, y).0, place(x, y).1),
            Seg::Curve([a, b, c, d, e, f]) => {
                let (one, two, end) = (place(a, b), place(c, d), place(e, f));
                Seg::Curve([one.0, one.1, two.0, two.1, end.0, end.1])
            }
            Seg::Close => Seg::Close,
        })
        .collect()
}

/// A rectangle, with round corners if the radii are not 0.
pub(crate) fn rectangle(x: f64, y: f64, width: f64, height: f64, rx: f64, ry: f64) -> Vec<Seg> {
    let (rx, ry) = (rx.min(width / 2.0).max(0.0), ry.min(height / 2.0).max(0.0));
    let (right, bottom) = (x + width, y + height);
    if rx <= 0.0 || ry <= 0.0 {
        return vec![Seg::Move(x, y), Seg::Line(right, y), Seg::Line(right, bottom), Seg::Line(x, bottom), Seg::Close];
    }
    // What is left of the way to the corner in a curve that looks like a quarter of a circle.
    let (nx, ny) = (rx * 0.4477, ry * 0.4477);
    vec![
        Seg::Move(x + rx, y),
        Seg::Line(right - rx, y),
        Seg::Curve([right - nx, y, right, y + ny, right, y + ry]),
        Seg::Line(right, bottom - ry),
        Seg::Curve([right, bottom - ny, right - nx, bottom, right - rx, bottom]),
        Seg::Line(x + rx, bottom),
        Seg::Curve([x + nx, bottom, x, bottom - ny, x, bottom - ry]),
        Seg::Line(x, y + ry),
        Seg::Curve([x, y + ny, x + nx, y, x + rx, y]),
        Seg::Close,
    ]
}

// --- XML ---

#[derive(Default)]
struct Node {
    name: String,
    values: BTreeMap<String, String>,
    children: Vec<Node>,
    text: String,
}

fn plain(text: &str) -> String {
    if !text.contains('&') {
        return text.into();
    }
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out += &rest[..at];
        rest = &rest[at..];
        let end = rest.find(';').filter(|end| *end < 12);
        let sign = end.and_then(|end| match &rest[1..end] {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            code => match code.strip_prefix("#x") {
                Some(hex) => u32::from_str_radix(hex, 16).ok(),
                None => code.strip_prefix('#')?.parse().ok(),
            }
            .and_then(char::from_u32),
        });
        match (sign, end) {
            (Some(sign), Some(end)) => {
                out.push(sign);
                rest = &rest[end + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out + rest
}

/// The elements of a file. Damaged ones give what could be read.
fn read_xml(source: &str) -> Node {
    let mut open = vec![Node::default()];
    let mut rest = source;
    while let Some(at) = rest.find('<') {
        if let Some(node) = open.last_mut() {
            node.text += &plain(&rest[..at]);
        }
        rest = &rest[at..];
        let after = |end: &str| rest.find(end).map_or("", |at| &rest[at + end.len()..]);
        if rest.starts_with("<!--") {
            rest = after("-->");
        } else if let Some(data) = rest.strip_prefix("<![CDATA[") {
            if let Some(node) = open.last_mut() {
                node.text += data.split("]]>").next().unwrap_or_default();
            }
            rest = after("]]>");
        } else if rest.starts_with("<!DOCTYPE") {
            // It can have its own parts in brackets.
            let bracket = rest.find('[').filter(|at| *at < rest.find('>').unwrap_or(0));
            rest = if bracket.is_some() { after("]>") } else { after(">") };
        } else if rest.starts_with("<?") || rest.starts_with("<!") {
            rest = after(">");
        } else if rest.starts_with("</") {
            rest = after(">");
            if open.len() > 1 {
                close(&mut open);
            }
        } else {
            let mut node = Node::default();
            let body = &rest[1..];
            let end = body.find(|sign: char| sign.is_whitespace() || matches!(sign, '>' | '/')).unwrap_or(body.len());
            node.name = body[..end].rsplit(':').next().unwrap_or_default().into();
            let mut body = &body[end..];
            loop {
                body = body.trim_start();
                if let Some(next) = body.strip_prefix("/>") {
                    (rest, body) = (next, "");
                } else if let Some(next) = body.strip_prefix('>') {
                    rest = next;
                    // Deeper than any drawing goes.
                    if open.len() < 200 {
                        open.push(node);
                        break;
                    }
                    body = "";
                } else if let Some(at) = body.find('=') {
                    let name = body[..at].trim().to_string();
                    let value = body[at + 1..].trim_start();
                    let quote = value.chars().next().unwrap_or(' ');
                    let inside = value.get(1..).unwrap_or_default();
                    if matches!(quote, '"' | '\'') && inside.contains(quote) {
                        let end = inside.find(quote).unwrap_or_default();
                        node.values.insert(name, plain(&inside[..end]));
                        body = &inside[end + 1..];
                        continue;
                    }
                    (rest, body) = ("", "");
                } else {
                    (rest, body) = ("", "");
                }
                if body.is_empty() {
                    if let Some(parent) = open.last_mut() {
                        parent.children.push(node);
                    }
                    break;
                }
            }
        }
    }
    while open.len() > 1 {
        close(&mut open);
    }
    open.pop().unwrap_or_default()
}

fn close(open: &mut Vec<Node>) {
    if let (Some(node), Some(parent)) = (open.pop(), open.last_mut()) {
        parent.children.push(node);
    }
}

// --- What the values mean ---

struct Numbers<'a>(&'a str);

impl Numbers<'_> {
    fn skip(&mut self) {
        self.0 = self.0.trim_start_matches(|sign: char| sign.is_whitespace() || sign == ',');
    }

    /// The next number: `-.5`, `1e3`, also without a space after the one before.
    fn next(&mut self) -> Option<f64> {
        self.skip();
        let bytes = self.0.as_bytes();
        let digits = |mut at: usize| {
            while bytes.get(at).is_some_and(u8::is_ascii_digit) {
                at += 1;
            }
            at
        };
        let mut end = digits(usize::from(matches!(bytes.first(), Some(b'-' | b'+'))));
        if bytes.get(end) == Some(&b'.') {
            end = digits(end + 1);
        }
        if matches!(bytes.get(end), Some(b'e' | b'E')) {
            let sign = end + 1 + usize::from(matches!(bytes.get(end + 1), Some(b'-' | b'+')));
            if digits(sign) > sign {
                end = digits(sign);
            }
        }
        let value: f64 = self.0[..end].parse().ok()?;
        self.0 = &self.0[end..];
        Some(if value.is_finite() { value.clamp(-1e7, 1e7) } else { 0.0 })
    }

    /// 0 or 1, which can stand without a space after it.
    fn flag(&mut self) -> Option<bool> {
        self.skip();
        let flag = self.0.chars().next()?;
        self.0 = &self.0[flag.len_utf8()..];
        matches!(flag, '0' | '1').then_some(flag == '1')
    }

    fn all(mut self) -> Vec<f64> {
        std::iter::from_fn(|| self.next()).collect()
    }
}

/// A length, whatever its unit: a drawing has its own.
fn length(text: Option<&String>) -> Option<f64> {
    let text = text?;
    if text.trim_end().ends_with('%') { None } else { Numbers(text).next() }
}

fn color(text: &str) -> Result<Option<Paint>, ()> {
    let text = text.trim().to_ascii_lowercase();
    let code = match text.as_str() {
        "none" | "transparent" => return Ok(None),
        "currentcolor" => return Ok(Some(Paint::Current)),
        "black" => 0x000000,
        "white" => 0xFFFFFF,
        "red" => 0xFF0000,
        "green" => 0x008000,
        "blue" => 0x0000FF,
        "yellow" => 0xFFFF00,
        "orange" => 0xFFA500,
        "purple" => 0x800080,
        "gray" | "grey" => 0x808080,
        "lightgray" | "lightgrey" => 0xD3D3D3,
        "darkgray" | "darkgrey" => 0xA9A9A9,
        "silver" => 0xC0C0C0,
        "navy" => 0x000080,
        "teal" => 0x008080,
        "maroon" => 0x800000,
        "olive" => 0x808000,
        "lime" => 0x00FF00,
        "aqua" | "cyan" => 0x00FFFF,
        "fuchsia" | "magenta" => 0xFF00FF,
        "pink" => 0xFFC0CB,
        "brown" => 0xA52A2A,
        "gold" => 0xFFD700,
        "tomato" => 0xFF6347,
        "steelblue" => 0x4682B4,
        _ if text.starts_with("rgb") => {
            let inside = text.split_once('(').ok_or(())?.1;
            let scale = if inside.contains('%') { 100.0 } else { 255.0 };
            let parts = Numbers(&inside.replace(['%', '/'], " ")).all();
            let [red, green, blue, ..] = parts[..] else { return Err(()) };
            return Ok(Some(Paint::Fixed([red, green, blue].map(|part| (part / scale).clamp(0.0, 1.0)))));
        }
        _ => {
            let digits = text.strip_prefix('#').ok_or(())?;
            let digits: String = match digits.len() {
                3 | 4 => digits.chars().take(3).flat_map(|digit| [digit, digit]).collect(),
                6 | 8 => digits.chars().take(6).collect(),
                _ => return Err(()),
            };
            u32::from_str_radix(&digits, 16).map_err(|_| ())?
        }
    };
    Ok(Some(Paint::Fixed([code >> 16, code >> 8 & 255, code & 255].map(|part| f64::from(part) / 255.0))))
}

fn transform(text: &str) -> Matrix {
    let mut all = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    for part in text.split(')') {
        let Some((name, values)) = part.split_once('(') else { continue };
        let values = Numbers(values).all();
        let value = |at: usize| values.get(at).copied().unwrap_or(0.0);
        let turn = value(0).to_radians();
        let step = match name.trim_matches(|sign: char| sign.is_whitespace() || sign == ',') {
            "matrix" => [value(0), value(1), value(2), value(3), value(4), value(5)],
            "translate" => [1.0, 0.0, 0.0, 1.0, value(0), value(1)],
            "scale" => [value(0), 0.0, 0.0, values.get(1).copied().unwrap_or(value(0)), 0.0, 0.0],
            "rotate" => {
                let turned = [turn.cos(), turn.sin(), -turn.sin(), turn.cos(), 0.0, 0.0];
                let there = joined([1.0, 0.0, 0.0, 1.0, value(1), value(2)], turned);
                joined(there, [1.0, 0.0, 0.0, 1.0, -value(1), -value(2)])
            }
            "skewX" => [1.0, 0.0, turn.tan(), 1.0, 0.0, 0.0],
            "skewY" => [1.0, turn.tan(), 0.0, 1.0, 0.0, 0.0],
            _ => continue,
        };
        all = joined(all, step);
    }
    all
}

fn path(text: &str) -> Vec<Seg> {
    let mut out = Vec::new();
    let mut numbers = Numbers(text);
    let (mut x, mut y, mut start) = (0.0, 0.0, (0.0, 0.0));
    // The point beside the last curve, which the next one can mirror.
    let mut beside: Option<(char, f64, f64)> = None;
    let mut command = ' ';
    loop {
        numbers.skip();
        match numbers.0.chars().next() {
            None => return out,
            Some(letter) if letter.is_ascii_alphabetic() => {
                command = letter;
                numbers.0 = &numbers.0[1..];
            }
            // More numbers repeat the command; after a move they are lines.
            Some(_) if command == 'M' => command = 'L',
            Some(_) if command == 'm' => command = 'l',
            Some(_) if matches!(command, 'z' | 'Z' | ' ') => return out,
            Some(_) => {}
        }
        let is_relative = command.is_ascii_lowercase();
        let (from_x, from_y) = if is_relative { (x, y) } else { (0.0, 0.0) };
        let kind = command.to_ascii_uppercase();
        if kind == 'Z' {
            out.push(Seg::Close);
            ((x, y), beside) = (start, None);
            continue;
        }
        // A path that breaks off is drawn up to there.
        let Some(first) = numbers.next() else { return out };
        let pair = |numbers: &mut Numbers| Some((from_x + numbers.next()?, from_y + numbers.next()?));
        let mirrored = |kind: char| match beside {
            Some((last, bx, by)) if last == kind => (2.0 * x - bx, 2.0 * y - by),
            _ => (x, y),
        };
        let mut around = None;
        let done = match kind {
            'M' | 'L' | 'T' => numbers.next().map(|second| {
                let to = (from_x + first, from_y + second);
                match kind {
                    'M' => {
                        out.push(Seg::Move(to.0, to.1));
                        start = to;
                    }
                    'L' => out.push(Seg::Line(to.0, to.1)),
                    _ => {
                        let over = mirrored('Q');
                        out.push(quadratic((x, y), over, to));
                        around = Some(('Q', over.0, over.1));
                    }
                }
                to
            }),
            'H' => {
                out.push(Seg::Line(from_x + first, y));
                Some((from_x + first, y))
            }
            'V' => {
                out.push(Seg::Line(x, from_y + first));
                Some((x, from_y + first))
            }
            'C' => numbers.next().and_then(|second| {
                let one = (from_x + first, from_y + second);
                let (two, to) = (pair(&mut numbers)?, pair(&mut numbers)?);
                out.push(Seg::Curve([one.0, one.1, two.0, two.1, to.0, to.1]));
                around = Some(('C', two.0, two.1));
                Some(to)
            }),
            'S' => numbers.next().and_then(|second| {
                let (one, two) = (mirrored('C'), (from_x + first, from_y + second));
                let to = pair(&mut numbers)?;
                out.push(Seg::Curve([one.0, one.1, two.0, two.1, to.0, to.1]));
                around = Some(('C', two.0, two.1));
                Some(to)
            }),
            'Q' => numbers.next().and_then(|second| {
                let over = (from_x + first, from_y + second);
                let to = pair(&mut numbers)?;
                out.push(quadratic((x, y), over, to));
                around = Some(('Q', over.0, over.1));
                Some(to)
            }),
            'A' => (|| {
                let (ry, turn) = (numbers.next()?, numbers.next()?);
                let (is_large, is_clockwise) = (numbers.flag()?, numbers.flag()?);
                let to = pair(&mut numbers)?;
                arc(&mut out, (x, y), (first, ry), turn, is_large, is_clockwise, to);
                Some(to)
            })(),
            _ => None,
        };
        let Some(to) = done else { return out };
        ((x, y), beside) = (to, around);
    }
}

fn quadratic(from: (f64, f64), over: (f64, f64), to: (f64, f64)) -> Seg {
    let near = |a: f64, b: f64| a + (b - a) * 2.0 / 3.0;
    Seg::Curve([near(from.0, over.0), near(from.1, over.1), near(to.0, over.0), near(to.1, over.1), to.0, to.1])
}

/// A part of an ellipse as curves (SVG 1.1, F.6).
fn arc(
    out: &mut Vec<Seg>,
    from: (f64, f64),
    radii: (f64, f64),
    turn: f64,
    large: bool,
    clockwise: bool,
    to: (f64, f64),
) {
    let (mut rx, mut ry) = (radii.0.abs(), radii.1.abs());
    if rx == 0.0 || ry == 0.0 || from == to {
        return out.push(Seg::Line(to.0, to.1));
    }
    let (sin, cos) = turn.to_radians().sin_cos();
    let (dx, dy) = ((from.0 - to.0) / 2.0, (from.1 - to.1) / 2.0);
    let (px, py) = (cos * dx + sin * dy, cos * dy - sin * dx);
    // Too small an ellipse grows until it reaches both points.
    let reach = (px / rx).powi(2) + (py / ry).powi(2);
    if reach > 1.0 {
        (rx, ry) = (rx * reach.sqrt(), ry * reach.sqrt());
    }
    let below = (rx * py).powi(2) + (ry * px).powi(2);
    let factor = (((rx * ry).powi(2) - below) / below).max(0.0).sqrt() * if large == clockwise { -1.0 } else { 1.0 };
    let (qx, qy) = (factor * rx * py / ry, -factor * ry * px / rx);
    let center = (cos * qx - sin * qy + (from.0 + to.0) / 2.0, sin * qx + cos * qy + (from.1 + to.1) / 2.0);
    let first = ((py - qy) / ry).atan2((px - qx) / rx);
    let last = ((-py - qy) / ry).atan2((-px - qx) / rx);
    let mut sweep = last - first;
    if clockwise && sweep < 0.0 {
        sweep += std::f64::consts::TAU;
    } else if !clockwise && sweep > 0.0 {
        sweep -= std::f64::consts::TAU;
    }
    let steps = (sweep.abs() / std::f64::consts::FRAC_PI_2 - 1e-9).ceil().max(1.0);
    let step = sweep / steps;
    let reach = 4.0 / 3.0 * (step / 4.0).tan();
    let place = |x: f64, y: f64| (center.0 + cos * rx * x - sin * ry * y, center.1 + sin * rx * x + cos * ry * y);
    for index in 0..steps as usize {
        let (a, b) = (first + step * index as f64, first + step * (index + 1) as f64);
        let one = place(a.cos() - reach * a.sin(), a.sin() + reach * a.cos());
        let two = place(b.cos() + reach * b.sin(), b.sin() - reach * b.cos());
        let end = if index + 1 == steps as usize { to } else { place(b.cos(), b.sin()) };
        out.push(Seg::Curve([one.0, one.1, two.0, two.1, end.0, end.1]));
    }
}

// --- The drawing ---

#[derive(Clone)]
struct State {
    matrix: Matrix,
    fill: Option<Paint>,
    stroke: Option<Paint>,
    current: Paint,
    width: f64,
    cap: u8,
    join: u8,
    dash: Vec<f64>,
    opacity: f64,
    fill_opacity: f64,
    stroke_opacity: f64,
    even_odd: bool,
    size: f64,
    anchor: f64,
    bold: bool,
}

struct Reader<'a> {
    /// `(selector, name, value)`
    rules: Vec<(String, String, String)>,
    named: BTreeMap<&'a str, &'a Node>,
    out: Drawing,
}

fn named<'a>(node: &'a Node, found: &mut BTreeMap<&'a str, &'a Node>, styles: &mut String) {
    if let Some(id) = node.values.get("id") {
        found.insert(id, node);
    }
    if node.name == "style" {
        *styles += &node.text;
    }
    node.children.iter().for_each(|child| named(child, found, styles));
}

fn declarations(text: &str) -> impl Iterator<Item = (String, String)> {
    text.split(';')
        .filter_map(|part| part.split_once(':'))
        .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.replace("!important", "").trim().to_string()))
}

impl Drawing {
    pub fn svg(source: &str) -> Result<Drawing, Error> {
        let file = read_xml(source);
        let root = file.children.iter().find(|node| node.name == "svg");
        let root = root.ok_or_else(|| Error::Image("this is not an SVG".into()))?;
        let view = root.values.get("viewBox").map(|view| Numbers(view).all()).filter(|view| view.len() == 4);
        let (width, height) = (length(root.values.get("width")), length(root.values.get("height")));
        let (x, y, inner_width, inner_height) = match view.as_deref() {
            Some([x, y, width, height]) => (*x, *y, *width, *height),
            _ => (0.0, 0.0, width.unwrap_or(300.0), height.unwrap_or(150.0)),
        };
        if inner_width <= 0.0 || inner_height <= 0.0 {
            return Err(Error::Image("the SVG has no size".into()));
        }
        let scale = match (width, height) {
            (Some(width), _) => width / inner_width,
            (None, Some(height)) => height / inner_height,
            _ => 1.0,
        };
        let scale = if scale > 0.0 { scale } else { 1.0 };

        let (mut ids, mut styles) = (BTreeMap::new(), String::new());
        named(&file, &mut ids, &mut styles);
        let mut rules = Vec::new();
        for rule in styles.split('}') {
            let Some((selectors, body)) = rule.split_once('{') else { continue };
            for selector in selectors.split(',') {
                let selector = selector.trim().to_string();
                rules.extend(declarations(body).map(|(name, value)| (selector.clone(), name, value)));
            }
        }
        let mut reader = Reader {
            rules,
            named: ids,
            out: Drawing { width: inner_width * scale, height: inner_height * scale, ..Drawing::default() },
        };
        let state = State {
            matrix: [scale, 0.0, 0.0, scale, -x * scale, -y * scale],
            fill: Some(Paint::Fixed([0.0; 3])),
            stroke: None,
            current: Paint::Current,
            width: 1.0,
            cap: 0,
            join: 0,
            dash: Vec::new(),
            opacity: 1.0,
            fill_opacity: 1.0,
            stroke_opacity: 1.0,
            even_odd: false,
            size: 16.0,
            anchor: 0.0,
            bold: false,
        };
        reader.walk(root, &state, 0);
        reader.out.warnings.sort();
        reader.out.warnings.dedup();
        Ok(reader.out)
    }
}

impl Reader<'_> {
    fn paint(&mut self, text: &str, state: &State) -> Option<Paint> {
        if let Some(id) = text.trim().strip_prefix("url(") {
            let id = id.trim_matches(|sign| matches!(sign, '#' | ')' | '"' | '\'' | ' ')).split(')').next();
            let mut node = id.and_then(|id| self.named.get(id).copied());
            // The colors of one gradient can stand in another.
            for _ in 0..4 {
                let Some(gradient) = node else { break };
                if let Some(stop) = gradient.children.iter().find(|child| child.name == "stop") {
                    self.warn("a gradient in an SVG shows as its first color");
                    let styled = stop.values.get("style").and_then(|style| {
                        declarations(style).find(|(name, _)| name == "stop-color").map(|(_, value)| value)
                    });
                    let value = styled.or_else(|| stop.values.get("stop-color").cloned()).unwrap_or("black".into());
                    return color(&value).ok().flatten();
                }
                let link = gradient.values.get("href").or_else(|| gradient.values.get("xlink:href"));
                node = link.and_then(|link| self.named.get(link.trim_start_matches('#')).copied());
            }
            self.warn("a pattern in an SVG is left out");
            return None;
        }
        match color(text) {
            Ok(Some(Paint::Current)) => Some(state.current),
            Ok(paint) => paint,
            Err(()) => {
                self.warn(&format!("the color `{}` in an SVG is not known", text.trim()));
                Some(Paint::Fixed([0.0; 3]))
            }
        }
    }

    fn warn(&mut self, text: &str) {
        if self.out.warnings.len() < 20 {
            self.out.warnings.push(text.into());
        }
    }

    fn state(&mut self, node: &Node, parent: &State) -> Option<State> {
        let mut state = parent.clone();
        if let Some(text) = node.values.get("transform") {
            state.matrix = joined(state.matrix, transform(text));
        }
        let classes: Vec<&str> =
            node.values.get("class").map_or(Vec::new(), |names| names.split_whitespace().collect());
        let id = node.values.get("id").map(String::as_str).unwrap_or_default();
        let fits = |selector: &str| match (selector.strip_prefix('.'), selector.strip_prefix('#')) {
            (Some(class), _) => classes.contains(&class),
            (_, Some(name)) => name == id,
            _ => selector == node.name,
        };
        // The later ones win: attributes, the rules of the file, the own style.
        let mut values: Vec<(String, String)> =
            node.values.iter().map(|(name, value)| (name.clone(), value.clone())).collect();
        values.extend(
            self.rules
                .iter()
                .filter(|(selector, ..)| fits(selector))
                .map(|(_, name, value)| (name.clone(), value.clone())),
        );
        values.extend(node.values.get("style").into_iter().flat_map(|style| declarations(style)));
        // The others can name it.
        if let Some((_, value)) = values.iter().rev().find(|(name, _)| name == "color")
            && let Ok(Some(paint @ Paint::Fixed(_))) = color(value)
        {
            state.current = paint;
        }
        for (name, value) in &values {
            if value == "inherit" {
                continue;
            }
            let share = || Numbers(value).next().map(|share| if value.ends_with('%') { share / 100.0 } else { share });
            match name.as_str() {
                "fill" => state.fill = self.paint(value, &state),
                "stroke" => state.stroke = self.paint(value, &state),
                "stroke-width" => state.width = Numbers(value).next().unwrap_or(state.width),
                "stroke-linecap" => {
                    state.cap = ["butt", "round", "square"].iter().position(|cap| cap == value).unwrap_or(0) as u8
                }
                "stroke-linejoin" => {
                    state.join = ["miter", "round", "bevel"].iter().position(|join| join == value).unwrap_or(0) as u8
                }
                "stroke-dasharray" => state.dash = Numbers(value).all(),
                "fill-rule" => state.even_odd = value == "evenodd",
                "opacity" => state.opacity *= share().unwrap_or(1.0).clamp(0.0, 1.0),
                "fill-opacity" => state.fill_opacity = share().unwrap_or(1.0).clamp(0.0, 1.0),
                "stroke-opacity" => state.stroke_opacity = share().unwrap_or(1.0).clamp(0.0, 1.0),
                "font-size" => state.size = Numbers(value).next().unwrap_or(state.size),
                "font-weight" => {
                    state.bold = matches!(value.as_str(), "bold" | "bolder" | "600" | "700" | "800" | "900")
                }
                "text-anchor" => {
                    state.anchor = if value == "middle" {
                        0.5
                    } else if value == "end" {
                        1.0
                    } else {
                        0.0
                    }
                }
                "display" if value == "none" => return None,
                "visibility" if value == "hidden" => return None,
                "clip-path" | "mask" | "filter" if value != "none" => {
                    self.warn(&format!("`{name}` in an SVG has no effect"));
                }
                _ => {}
            }
        }
        Some(state)
    }

    fn walk(&mut self, node: &Node, parent: &State, depth: usize) {
        if depth > 200 || self.out.shapes.len() > 200_000 {
            return;
        }
        let Some(mut state) = self.state(node, parent) else { return };
        let value = |name: &str| length(node.values.get(name)).unwrap_or(0.0);
        let segments = match node.name.as_str() {
            "svg" | "g" | "a" | "switch" => {
                if depth > 0 && node.name == "svg" {
                    state.matrix = joined(state.matrix, [1.0, 0.0, 0.0, 1.0, value("x"), value("y")]);
                }
                return node.children.iter().for_each(|child| self.walk(child, &state, depth + 1));
            }
            "use" => {
                let link = node.values.get("href").or_else(|| node.values.get("xlink:href"));
                let Some(other) = link.and_then(|link| self.named.get(link.trim_start_matches('#')).copied()) else {
                    return;
                };
                state.matrix = joined(state.matrix, [1.0, 0.0, 0.0, 1.0, value("x"), value("y")]);
                // One that uses itself ends there.
                if other.name == "symbol" {
                    return other.children.iter().for_each(|child| self.walk(child, &state, depth + 50));
                }
                return self.walk(other, &state, depth + 50);
            }
            "path" => node.values.get("d").map(|text| path(text)).unwrap_or_default(),
            "rect" => {
                let (rx, ry) = (length(node.values.get("rx")), length(node.values.get("ry")));
                let (rx, ry) = (rx.or(ry).unwrap_or(0.0), ry.or(rx).unwrap_or(0.0));
                rectangle(value("x"), value("y"), value("width"), value("height"), rx, ry)
            }
            "circle" | "ellipse" => {
                let (rx, ry) =
                    if node.name == "circle" { (value("r"), value("r")) } else { (value("rx"), value("ry")) };
                rectangle(value("cx") - rx, value("cy") - ry, rx * 2.0, ry * 2.0, rx, ry)
            }
            "line" => vec![Seg::Move(value("x1"), value("y1")), Seg::Line(value("x2"), value("y2"))],
            "polyline" | "polygon" => {
                let numbers = node.values.get("points").map(|points| Numbers(points).all()).unwrap_or_default();
                let mut path: Vec<Seg> = numbers.as_chunks().0.iter().map(|[x, y]| Seg::Line(*x, *y)).collect();
                if let Some(Seg::Line(x, y)) = path.first().copied() {
                    path[0] = Seg::Move(x, y);
                }
                if node.name == "polygon" && !path.is_empty() {
                    path.push(Seg::Close);
                }
                path
            }
            "text" => return self.label(node, &state, (value("x"), value("y"))),
            "image" | "foreignObject" => {
                self.warn(&format!("`{}` in an SVG is left out", node.name));
                return;
            }
            _ => return,
        };
        let matrix = state.matrix;
        let scale = (matrix[0] * matrix[3] - matrix[1] * matrix[2]).abs().sqrt();
        let stroke = state.stroke.filter(|_| state.width > 0.0).map(|paint| Stroke {
            paint,
            width: state.width * scale,
            cap: state.cap,
            join: state.join,
            dash: state.dash.iter().map(|dash| dash.abs() * scale).collect(),
        });
        let stroke = stroke.map(|stroke| Stroke {
            dash: if stroke.dash.iter().sum::<f64>() > 0.0 { stroke.dash } else { Vec::new() },
            ..stroke
        });
        let fill = state.fill.filter(|_| node.name != "line");
        if segments.is_empty() || (fill.is_none() && stroke.is_none()) {
            return;
        }
        let path = changed(&segments, matrix);
        let shape = Shape { path, fill, even_odd: state.even_odd, stroke, opacity: state.opacity * state.fill_opacity };
        if state.fill_opacity == state.stroke_opacity || shape.fill.is_none() || shape.stroke.is_none() {
            let own = if shape.fill.is_none() { state.stroke_opacity } else { state.fill_opacity };
            self.out.shapes.push(Shape { opacity: state.opacity * own, ..shape });
        } else {
            self.out.shapes.push(Shape { stroke: None, ..shape.clone() });
            self.out.shapes.push(Shape { fill: None, opacity: state.opacity * state.stroke_opacity, ..shape });
        }
    }

    fn label(&mut self, node: &Node, state: &State, at: (f64, f64)) {
        let shift = |node: &Node, size: f64| {
            let text = node.values.get("dy").cloned().unwrap_or_default();
            let shift = Numbers(&text).next().unwrap_or(0.0);
            if text.ends_with("em") { shift * size } else { shift }
        };
        let mut labels = Vec::new();
        let mut add = |text: &str, state: &State, (x, y): (f64, f64)| {
            let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
            let Some(paint) = state.fill.filter(|_| !text.is_empty()) else { return };
            let matrix = state.matrix;
            let (x, y) = moved(matrix, x, y);
            let size = state.size * (matrix[0] * matrix[3] - matrix[1] * matrix[2]).abs().sqrt();
            let turn = matrix[1].atan2(matrix[0]).to_degrees();
            labels.push(Label { text, x, y, size, anchor: state.anchor, turn, bold: state.bold, paint });
        };
        let at = (at.0, at.1 + shift(node, state.size));
        add(&node.text, state, at);
        for part in node.children.iter().filter(|child| child.name == "tspan") {
            let Some(state) = self.state(part, state) else { continue };
            let place = |name: &str, usual: f64| length(part.values.get(name)).unwrap_or(usual);
            let place = (place("x", at.0), place("y", at.1) + shift(part, state.size));
            add(&part.text, &state, place);
        }
        self.out.labels.extend(labels);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(inside: &str) -> Drawing {
        Drawing::svg(&format!("<?xml version='1.0'?><!DOCTYPE svg><svg viewBox='0 0 10 20'>{inside}</svg>")).unwrap()
    }

    #[test]
    fn a_path_can_be_written_as_short_as_possible() {
        assert_eq!(path("m1 1 2 0-1 4z"), [Seg::Move(1.0, 1.0), Seg::Line(3.0, 1.0), Seg::Line(2.0, 5.0), Seg::Close]);
        assert_eq!(path("M1-2.5.5"), [Seg::Move(1.0, -2.5)], "what breaks off ends the path");
        let half = path("M0 0a5 5 0 0110 0");
        assert_eq!(half.len(), 3, "two quarters: {half:?}");
        let Seg::Curve([.., x, y]) = half[1] else { panic!() };
        assert!((x - 5.0).abs() < 1e-9 && (y + 5.0).abs() < 1e-9, "over the top, {x} {y}");
    }

    #[test]
    fn styles_come_from_attributes_rules_and_the_groups_around() {
        let drawing = read(
            "<style>.a{fill:#f00;stroke:blue} #b{fill:none}</style><g fill='green' transform='translate(2 3) scale(2)'>\
             <rect class='a' width='1' height='1'/><rect id='b' width='1' height='1'/><circle r='1'/>\
             <path d='M0 0L1 1' style='stroke:currentColor;stroke-width:3'/></g>",
        );
        let fills: Vec<_> = drawing.shapes.iter().map(|shape| shape.fill).collect();
        let green = Some(Paint::Fixed([0.0, 128.0 / 255.0, 0.0]));
        assert_eq!(fills, [Some(Paint::Fixed([1.0, 0.0, 0.0])), green, green], "nothing to see is left out");
        assert_eq!(drawing.shapes[0].path[0], Seg::Move(2.0, 3.0));
        let stroke = drawing.shapes[2].stroke.as_ref().unwrap();
        assert_eq!((stroke.width, stroke.paint), (6.0, Paint::Current));
    }

    #[test]
    fn what_cannot_be_drawn_is_a_warning() {
        let drawing = read(
            "<defs><linearGradient id='g'><stop stop-color='#00f'/></linearGradient><path id='p' d='M0 0h1'/></defs>\
             <rect fill='url(#g)' width='2' height='2'/><use href='#p' x='3' stroke='red'/><image/><g id='x'><use href='#x'/></g>\
             <text x='1' y='2' text-anchor='middle'>a &amp; b</text>",
        );
        assert_eq!(drawing.shapes[0].fill, Some(Paint::Fixed([0.0, 0.0, 1.0])));
        assert_eq!(drawing.shapes[1].path[0], Seg::Move(3.0, 0.0));
        assert_eq!((drawing.labels[0].text.as_str(), drawing.labels[0].anchor), ("a & b", 0.5));
        assert_eq!(drawing.warnings.len(), 2, "{:?}", drawing.warnings);
        assert!(Drawing::svg("<html/>").is_err());
    }
}
