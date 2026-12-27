//! Writes the PDF file: objects, streams and the table of where they are.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use crate::drawing::{Paint, Seg, Shape};
use crate::font::Face;
use crate::layout::{DECORATION, Drawn, Entry, Layout, Line, Mark, Node, Rgb};
use crate::secret::{Secret, sha256};
use crate::view::FieldKind;
use crate::{Error, Setup, archive, deflate};

enum Place {
    Nowhere,
    At(usize),
    /// In another object, at this place.
    In(usize, usize),
}

struct File {
    bytes: Vec<u8>,
    places: Vec<Place>,
    /// Objects that are packed together at the end.
    small: Vec<(usize, String)>,
    secret: Option<Secret>,
}

impl File {
    /// The number of an object that is written later.
    fn reserve(&mut self) -> usize {
        self.places.push(Place::Nowhere);
        self.places.len()
    }

    fn write(&mut self, number: usize, content: String) {
        self.small.push((number, content));
    }

    fn add(&mut self, content: String) -> usize {
        let number = self.reserve();
        self.write(number, content);
        number
    }

    fn open(&mut self, number: usize, content: &[u8]) {
        self.places[number - 1] = Place::At(self.bytes.len());
        self.bytes.extend(format!("{number} 0 obj\n").as_bytes());
        self.bytes.extend(content);
        self.bytes.extend(b"\nendobj\n");
    }

    fn stream(&mut self, about: &str, data: &[u8]) -> usize {
        let number = self.reserve();
        let hidden = self.secret.as_ref().map(|secret| secret.hide(data));
        self.open_stream(number, about, hidden.as_deref().unwrap_or(data));
        number
    }

    fn open_stream(&mut self, number: usize, about: &str, data: &[u8]) {
        let mut content = format!("<< {about} /Length {} >>\nstream\n", data.len()).into_bytes();
        content.extend(data);
        content.extend(b"\nendstream");
        self.open(number, &content);
    }

    fn packed(&mut self, about: &str, data: &[u8]) -> usize {
        self.stream(&format!("{about} /Filter /FlateDecode"), &deflate::pack(data))
    }

    /// Packs the small objects, and ends with the table.
    fn finish(mut self, catalog: usize, info: usize) -> Vec<u8> {
        let small = std::mem::take(&mut self.small);
        for objects in small.chunks(200) {
            let (mut head, mut body) = (String::new(), String::new());
            let number = self.reserve();
            for (index, (object, content)) in objects.iter().enumerate() {
                let _ = write!(head, "{object} {} ", body.len());
                body += content;
                body.push('\n');
                self.places[object - 1] = Place::In(number, index);
            }
            let about = format!("/Type /ObjStm /N {} /First {} /Filter /FlateDecode", objects.len(), head.len());
            let data = deflate::pack((head + &body).as_bytes());
            let hidden = self.secret.as_ref().map(|secret| secret.hide(&data));
            self.open_stream(number, &about, hidden.as_deref().unwrap_or(&data));
        }
        let secret = self.secret.take().map(|secret| {
            let number = self.reserve();
            self.open(number, secret.about.as_bytes());
            format!(" /Encrypt {number} 0 R")
        });
        let table = self.reserve();
        let start = self.bytes.len();
        self.places[table - 1] = Place::At(start);
        let mut rows = vec![0, 0, 0, 0, 0, 0xFF, 0xFF];
        for place in &self.places {
            let (kind, one, two) = match place {
                Place::Nowhere => (0, 0, 0),
                Place::At(at) => (1, *at, 0),
                Place::In(object, index) => (2, *object, *index),
            };
            rows.push(kind);
            rows.extend((one as u32).to_be_bytes());
            rows.extend((two as u16).to_be_bytes());
        }
        let id: String = sha256(&self.bytes)[..16].iter().map(|byte| format!("{byte:02X}")).collect();
        let about = format!(
            "/Type /XRef /Size {} /W [1 4 2] /Root {catalog} 0 R /Info {info} 0 R /ID [<{id}> <{id}>]{} /Filter /FlateDecode",
            self.places.len() + 1,
            secret.unwrap_or_default()
        );
        self.open_stream(table, &about, &deflate::pack(&rows));
        self.bytes.extend(format!("startxref\n{start}\n%%EOF\n").as_bytes());
        self.bytes
    }
}

/// A text for people, in the only encoding that has every letter.
fn string(text: &str) -> String {
    let letters: String = text.encode_utf16().map(|unit| format!("{unit:04X}")).collect();
    format!("<FEFF{letters}>")
}

/// An address, where only some signs are allowed.
fn address(text: &str) -> String {
    let mut safe = String::from("(");
    for byte in text.bytes() {
        match byte {
            b'(' | b')' | b'\\' => safe.extend(['\\', byte as char]),
            b'!'..=b'~' => safe.push(byte as char),
            _ => safe += &format!("%{byte:02X}"),
        }
    }
    safe + ")"
}

/// A number with no more digits than anybody sees.
pub(crate) fn short(value: f64) -> String {
    if !value.is_finite() {
        return "0".into();
    }
    let text = format!("{value:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0".into() } else { text.into() }
}

fn paint(color: Rgb, sign: &str) -> String {
    let [red, green, blue] = color.map(short);
    format!("{red} {green} {blue} {sign}\n")
}

/// The glyphs of a font that the document uses, each with its letter.
#[derive(Default)]
struct Used {
    numbers: BTreeMap<u16, u16>,
    order: Vec<(u16, char)>,
}

impl Used {
    fn number(&mut self, face: &Face, glyph: u16, letter: char) -> u16 {
        if let Some(number) = self.numbers.get(&glyph) {
            return *number;
        }
        self.order.push((glyph, letter));
        // 0 is the empty box. A PostScript font goes in whole, with its own numbers.
        let number = match (glyph, face.postscript().is_some()) {
            (0, _) => 0,
            (_, true) => face.number(glyph),
            _ => self.order.iter().filter(|(glyph, _)| *glyph != 0).count() as u16,
        };
        self.numbers.insert(glyph, number);
        number
    }
}

struct Writer<'a> {
    setup: &'a Setup,
    layout: &'a Layout<'a>,
    used: Vec<Used>,
    /// In thousandths, for less visible things.
    opacities: BTreeSet<u32>,
    is_tagged: bool,
}

/// What a page has besides its drawing.
#[derive(Default)]
struct Extra<'a> {
    /// The part of the document of each marked piece.
    pieces: Vec<usize>,
    links: Vec<(String, &'a str, usize)>,
    fields: Vec<(&'a Mark, usize)>,
}

impl<'a> Writer<'a> {
    /// The commands that draw something. PDF counts from the bottom.
    fn page(&mut self, marks: impl Iterator<Item = (usize, &'a Mark)>, height: f64) -> (String, Extra<'a>) {
        let (mut out, mut extra) = (String::new(), Extra::default());
        let mut open: Option<usize> = None;
        for (node, mark) in marks {
            let is_drawn = !matches!(mark, Mark::Link { .. } | Mark::Field { .. });
            if is_drawn && self.is_tagged {
                let is_edge = matches!(mark, Mark::Begin { .. } | Mark::End);
                if open.is_some() && (is_edge || open != Some(node)) {
                    out += "EMC\n";
                    open = None;
                }
                if open.is_none() && !is_edge {
                    if node == DECORATION {
                        out += "/Artifact BMC\n";
                    } else {
                        let _ =
                            writeln!(out, "/{} << /MCID {} >> BDC", self.layout.nodes[node].role, extra.pieces.len());
                        extra.pieces.push(node);
                    }
                    open = Some(node);
                }
            }
            match mark {
                Mark::Box { x, y, width, height: high, radius, fill, line } => {
                    out += "q\n";
                    // The line stays inside of the element.
                    let inset = line.map_or(0.0, |(thick, _)| thick / 2.0);
                    if let Some(color) = fill {
                        out += &paint(*color, "rg");
                    }
                    if let Some((thick, color)) = line {
                        let _ = writeln!(out, "{} w", short(*thick));
                        out += &paint(*color, "RG");
                    }
                    let (width, high) = ((width - 2.0 * inset).max(0.0), (high - 2.0 * inset).max(0.0));
                    let radius = (radius - inset).max(0.0);
                    if radius > 0.0 {
                        out += &outline(
                            &crate::drawing::rectangle(x + inset, y + inset, width, high, radius, radius),
                            height,
                        );
                    } else {
                        let place = [x + inset, height - y - inset - high, width, high].map(short).join(" ");
                        let _ = writeln!(out, "{place} re");
                    }
                    out += match (fill, line) {
                        (Some(_), Some(_)) => "B\nQ\n",
                        (Some(_), None) => "f\nQ\n",
                        _ => "S\nQ\n",
                    };
                }
                Mark::Line(line) => self.line(line, height, &mut out),
                Mark::Shape(shape) => self.shape(shape, height, &mut out),
                Mark::Picture { x, y, width: w, height: h, index } => {
                    let (x, y, w, h) = (*x, height - y - h, *w, *h);
                    // A photo that was taken with a turned camera.
                    let place = match self.layout.pictures[*index].2.held {
                        2 => [-w, 0.0, 0.0, h, x + w, y],
                        3 => [-w, 0.0, 0.0, -h, x + w, y + h],
                        4 => [w, 0.0, 0.0, -h, x, y + h],
                        5 => [0.0, -h, -w, 0.0, x + w, y + h],
                        6 => [0.0, -h, w, 0.0, x, y + h],
                        7 => [0.0, h, w, 0.0, x, y],
                        8 => [0.0, h, -w, 0.0, x + w, y],
                        _ => [w, 0.0, 0.0, h, x, y],
                    };
                    let _ = writeln!(out, "q\n{} cm\n/I{index} Do\nQ", place.map(short).join(" "));
                }
                Mark::Link { x, y, width, height: high, address } => {
                    let place = [*x, height - y - high, x + width, height - y].map(short).join(" ");
                    extra.links.push((place, address, node));
                }
                Mark::Field { .. } => extra.fields.push((mark, node)),
                Mark::Begin { opacity, turn, clip } => {
                    out += "q\n";
                    self.fade(*opacity, &mut out);
                    if let Some((degrees, x, y)) = turn {
                        let (sin, cos) = degrees.to_radians().sin_cos();
                        let y = height - y;
                        let move_x = x - cos * x - sin * y;
                        let move_y = y + sin * x - cos * y;
                        // Three digits are too few for the turn of something wide.
                        let _ = writeln!(
                            out,
                            "{cos:.6} {:.6} {sin:.6} {cos:.6} {} {} cm",
                            -sin,
                            short(move_x),
                            short(move_y)
                        );
                    }
                    if let Some(path) = clip {
                        out += &outline(path, height);
                        out += "W n\n";
                    }
                }
                Mark::End => out += "Q\n",
            }
        }
        if open.is_some() {
            out += "EMC\n";
        }
        (out, extra)
    }

    fn fade(&mut self, opacity: f64, out: &mut String) {
        if opacity < 1.0 {
            let share = (opacity * 1000.0).round() as u32;
            self.opacities.insert(share);
            let _ = writeln!(out, "/G{share} gs");
        }
    }

    fn line(&mut self, line: &Line, height: f64, out: &mut String) {
        let face = &self.layout.faces[line.face];
        let used = &mut self.used[line.face];
        let mut codes = String::from("<");
        let mut has_steps = false;
        for (index, (glyph, letter, more)) in line.glyphs.iter().enumerate() {
            let _ = write!(codes, "{:04X}", used.number(face, *glyph, *letter));
            let step = -more * 1000.0;
            if step.abs() >= 0.5 && index + 1 < line.glyphs.len() {
                let _ = write!(codes, "> {} <", step.round());
                has_steps = true;
            }
        }
        let codes = if has_steps { format!("[{codes}>] TJ") } else { format!("{codes}> Tj") };
        let _ = write!(out, "BT\n/F{} {} Tf\n{}", line.face, short(line.size), paint(line.color, "rg"));
        let _ = writeln!(out, "{} {} Td\n{codes}\nET", short(line.x), short(height - line.y));
    }

    fn shape(&mut self, shape: &Shape, height: f64, out: &mut String) {
        let color = |paint: Paint| if let Paint::Fixed(color) = paint { color } else { [0.0; 3] };
        *out += "q\n";
        self.fade(shape.opacity, out);
        if let Some(fill) = shape.fill {
            *out += &paint(color(fill), "rg");
        }
        if let Some(stroke) = &shape.stroke {
            *out += &paint(color(stroke.paint), "RG");
            let _ = writeln!(out, "{} w {} J {} j", short(stroke.width), stroke.cap, stroke.join);
            if !stroke.dash.is_empty() {
                let _ = writeln!(
                    out,
                    "[{}] 0 d",
                    stroke.dash.iter().map(|dash| short(*dash)).collect::<Vec<_>>().join(" ")
                );
            }
        }
        *out += &outline(&shape.path, height);
        *out += match (shape.fill.is_some(), shape.stroke.is_some(), shape.even_odd) {
            (true, true, false) => "B",
            (true, true, true) => "B*",
            (true, false, false) => "f",
            (true, false, true) => "f*",
            (false, true, _) => "S",
            _ => "n",
        };
        *out += "\nQ\n";
    }
}

fn outline(path: &[Seg], height: f64) -> String {
    let mut out = String::new();
    for seg in path {
        let _ = match *seg {
            Seg::Move(x, y) => writeln!(out, "{} {} m", short(x), short(height - y)),
            Seg::Line(x, y) => writeln!(out, "{} {} l", short(x), short(height - y)),
            Seg::Curve([a, b, c, d, e, f]) => {
                writeln!(out, "{} c", [a, height - b, c, height - d, e, height - f].map(short).join(" "))
            }
            Seg::Close => writeln!(out, "h"),
        };
    }
    out
}

pub(crate) fn write(setup: &Setup, layout: &Layout) -> Result<Vec<u8>, Error> {
    let secret = match (&setup.password, &setup.owner_password) {
        (None, None) => None,
        (user, owner) => {
            let user = user.as_deref().unwrap_or_default();
            let owner = owner.as_deref().unwrap_or(user);
            let secret = Secret::new(user, owner, setup.forbidden);
            Some(secret.ok_or_else(|| Error::Layout("there are no random numbers here for a password".into()))?)
        }
    };
    let version = if secret.is_some() { "2.0" } else { "1.7" };
    let mut bytes = format!("%PDF-{version}\n%").into_bytes();
    bytes.extend([0xE2, 0xE3, 0xCF, 0xD3, b'\n']);
    let mut file = File { bytes, places: Vec::new(), small: Vec::new(), secret };
    let (catalog, pages, resources) = (file.reserve(), file.reserve(), file.reserve());
    let mut writer = Writer {
        setup,
        layout,
        used: layout.faces.iter().map(|_| Used::default()).collect(),
        opacities: BTreeSet::new(),
        is_tagged: setup.tagged,
    };

    let pictures: Vec<usize> = layout
        .pictures
        .iter()
        .map(|(_, _, picture)| {
            let size = format!("/Type /XObject /Subtype /Image /Width {} /Height {}", picture.width, picture.height);
            let mask = picture.mask.as_ref().map(|mask| {
                file.stream(&format!("{size} /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /FlateDecode"), mask)
            });
            let mask = mask.map_or(String::new(), |number| format!(" /SMask {number} 0 R"));
            file.stream(&format!("{size} {}{mask}", picture.about), &picture.data)
        })
        .collect();

    let kids: Vec<usize> = layout.pages.iter().map(|_| file.reserve()).collect();
    let mut tree = Tree::new(&layout.nodes);
    let (mut annotations, mut fields) = (kids.len(), Vec::new());
    let mut names = BTreeSet::new();
    for (index, marks) in layout.pages.iter().enumerate() {
        let height = setup.size.1;
        let (content, extra) = writer.page(marks.iter().map(|drawn: &Drawn| (drawn.node, &drawn.mark)), height);
        let content = file.packed("", content.as_bytes());
        for (piece, node) in extra.pieces.iter().enumerate() {
            tree.piece(*node, index, piece);
        }
        let mut found = Vec::new();
        for (place, address, node) in &extra.links {
            let number = file.reserve();
            let to = match address.strip_prefix('#') {
                Some(name) => match layout.anchors.get(name) {
                    Some((page, y)) => destination(&kids, *page, height - y),
                    None => continue,
                },
                None => format!("/A << /S /URI /URI {} >>", self::address(address)),
            };
            let parent = tree.object(*node, "Link", number, annotations);
            let about = if address.starts_with("#\0") { "To this heading".into() } else { string(address) };
            let about = if about.starts_with('<') { about } else { string(&about) };
            let tag = if setup.tagged { format!(" /StructParent {parent}") } else { String::new() };
            annotations += 1;
            file.write(
                number,
                format!(
                    "<< /Type /Annot /Subtype /Link /Border [0 0 0] /F 4 /Rect [{place}] /Contents {about} {to}{tag} >>"
                ),
            );
            found.push(number);
        }
        for (field, node) in &extra.fields {
            let number = file.reserve();
            tree.object(*node, "Form", number, annotations);
            let tag = if setup.tagged { format!(" /StructParent {annotations}") } else { String::new() };
            annotations += 1;
            let content = writer.field(&mut file, field, kids[index], resources, &tag);
            file.write(number, content);
            if let Mark::Field { name, .. } = field
                && !names.insert(name.as_str())
            {
                return Err(Error::Layout(format!("two fields have the name `{name}`: each needs its own")));
            }
            fields.push(number);
            found.push(number);
        }
        let list =
            |numbers: &[usize]| numbers.iter().map(|number| format!("{number} 0 R")).collect::<Vec<_>>().join(" ");
        let links = if found.is_empty() { String::new() } else { format!(" /Annots [{}]", list(&found)) };
        let tags = if setup.tagged { format!(" /StructParents {index} /Tabs /S") } else { String::new() };
        let (width, height) = (short(setup.size.0), short(setup.size.1));
        file.write(
            kids[index],
            format!(
                "<< /Type /Page /Parent {pages} 0 R /MediaBox [0 0 {width} {height}] /Resources {resources} 0 R \
                 /Contents {content} 0 R{links}{tags} >>"
            ),
        );
    }

    let mut fonts = String::new();
    for (index, (face, used)) in layout.faces.iter().zip(&writer.used).enumerate() {
        if !used.order.is_empty() {
            fonts += &format!("/F{index} {} 0 R ", font(&mut file, index, face, used));
        }
    }
    if !fields.is_empty() {
        let plain = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>";
        fonts += &format!("/Helv {} 0 R ", file.add(plain.into()));
    }
    let pictures: String =
        pictures.iter().enumerate().map(|(index, number)| format!("/I{index} {number} 0 R ")).collect();
    let states: String = writer
        .opacities
        .iter()
        .map(|share| {
            let opacity = short(f64::from(*share) / 1000.0);
            format!("/G{share} << /Type /ExtGState /ca {opacity} /CA {opacity} >> ")
        })
        .collect();
    let all = format!("<< /Font << {fonts}>> /XObject << {pictures}>> /ExtGState << {states}>> >>");
    file.write(resources, all);
    let list: String = kids.iter().map(|kid| format!("{kid} 0 R ")).collect();
    file.write(pages, format!("<< /Type /Pages /Count {} /Kids [{list}] >>", kids.len()));

    let mut about = format!("<< /Type /Catalog /Pages {pages} 0 R");
    if let Some(language) = &setup.language {
        about += &format!(" /Lang {}", string(language));
    }
    if setup.title.is_some() {
        about += " /ViewerPreferences << /DisplayDocTitle true >>";
    }
    if setup.tagged {
        about += &format!(" /MarkInfo << /Marked true >> /StructTreeRoot {} 0 R", tree.write(&mut file, &kids));
    }
    if !layout.outline.is_empty() {
        about += &format!(" /Outlines {} 0 R", bookmarks(&mut file, &layout.outline, &kids, setup.size.1));
    }
    if !fields.is_empty() {
        let list: String = fields.iter().map(|number| format!("{number} 0 R ")).collect();
        about += &format!(
            " /AcroForm << /Fields [{list}] /NeedAppearances true /DA (/Helv 0 Tf 0 g) /DR {resources} 0 R >>"
        );
    }
    if !setup.attachments.is_empty() {
        about += &attachments(&mut file, setup);
    }
    let notes = archive::metadata(setup);
    let notes = file.stream("/Type /Metadata /Subtype /XML", notes.as_bytes());
    about += &format!(" /Metadata {notes} 0 R");
    if setup.archive {
        let profile = file.packed("/N 3", &archive::colors());
        about += &format!(
            " /OutputIntents [<< /Type /OutputIntent /S /GTS_PDFA1 /OutputConditionIdentifier (sRGB) /Info (sRGB) \
             /DestOutputProfile {profile} 0 R >>]"
        );
    }
    file.write(catalog, about + " >>");

    let mut info = String::from("<< /Producer (uxpdf)");
    let values = [
        ("Title", &setup.title),
        ("Author", &setup.author),
        ("Subject", &setup.subject),
        ("Keywords", &setup.keywords),
    ];
    for (name, value) in values {
        if let Some(value) = value {
            let _ = write!(info, " /{name} {}", string(value));
        }
    }
    let info = file.add(info + " >>");
    Ok(file.finish(catalog, info))
}

fn destination(kids: &[usize], page: usize, y: f64) -> String {
    let page = page.min(kids.len().saturating_sub(1));
    format!("/Dest [{} 0 R /XYZ null {} null]", kids[page], short(y))
}

impl<'a> Writer<'a> {
    fn field(&mut self, file: &mut File, field: &'a Mark, page: usize, resources: usize, tag: &str) -> String {
        let Mark::Field { x, y, width, height, name, value, kind, size, inside } = field else { return String::new() };
        let place = [*x, self.setup.size.1 - y - height, x + width, self.setup.size.1 - y].map(short).join(" ");
        let was_tagged = std::mem::replace(&mut self.is_tagged, false);
        let (content, _) = self.page(inside.iter().map(|mark| (DECORATION, mark)), *height);
        self.is_tagged = was_tagged;
        let about = format!(
            "/Type /XObject /Subtype /Form /BBox [0 0 {} {}] /Resources {resources} 0 R",
            short(*width),
            short(*height)
        );
        let content = if *kind == FieldKind::Check { content } else { format!("/Tx BMC\n{content}EMC\n") };
        let look = file.packed(&about, content.as_bytes());
        let label = string(name);
        let start =
            format!("<< /Type /Annot /Subtype /Widget /F 4 /Rect [{place}] /P {page} 0 R /T {label} /TU {label}{tag}");
        if *kind == FieldKind::Check {
            let empty = file.packed(&about, b"");
            let state = if value.is_empty() { "/Off" } else { "/Yes" };
            return format!(
                "{start} /FT /Btn /V {state} /AS {state} /AP << /N << /Yes {look} 0 R /Off {empty} 0 R >> >> >>"
            );
        }
        let flags = if *kind == FieldKind::Lines { 4096 } else { 0 };
        format!(
            "{start} /FT /Tx /Ff {flags} /V {} /DA (/Helv {} Tf 0 g) /AP << /N {look} 0 R >> >>",
            string(value),
            short(*size)
        )
    }
}

fn bookmarks(file: &mut File, entries: &[Entry], kids: &[usize], height: f64) -> usize {
    let root = file.reserve();
    let numbers: Vec<usize> = entries.iter().map(|_| file.reserve()).collect();
    // The entry around each one: the last before it with a lower level.
    let mut around: Vec<Option<usize>> = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        around.push(entries[..index].iter().rposition(|other| other.level < entry.level));
    }
    let inside =
        |parent: Option<usize>| -> Vec<usize> { (0..entries.len()).filter(|index| around[*index] == parent).collect() };
    let mut lists: BTreeMap<Option<usize>, Vec<usize>> = BTreeMap::new();
    if entries.len() < 2_000 {
        lists.insert(None, inside(None));
        (0..entries.len()).for_each(|index| {
            lists.insert(Some(index), inside(Some(index)));
        });
    } else {
        // Too many to look for each: gathered in one go.
        for (index, parent) in around.iter().enumerate() {
            lists.entry(*parent).or_default().push(index);
        }
    }
    let ends = |list: Option<&Vec<usize>>| match list.map(|list| (list.first(), list.last(), list.len())) {
        Some((Some(first), Some(last), count)) => {
            format!(" /First {} 0 R /Last {} 0 R /Count {count}", numbers[*first], numbers[*last])
        }
        _ => String::new(),
    };
    for (parent, list) in &lists {
        let parent = parent.map_or(root, |index| numbers[index]);
        for (place, index) in list.iter().enumerate() {
            let entry = &entries[*index];
            let before =
                place.checked_sub(1).map_or(String::new(), |place| format!(" /Prev {} 0 R", numbers[list[place]]));
            let after = list.get(place + 1).map_or(String::new(), |next| format!(" /Next {} 0 R", numbers[*next]));
            // A closed entry counts what is in it below zero.
            let inner = ends(lists.get(&Some(*index))).replace("/Count ", "/Count -");
            let to = destination(kids, entry.page, height - entry.y);
            file.write(
                numbers[*index],
                format!("<< /Title {} /Parent {parent} 0 R{before}{after}{inner} {to} >>", string(&entry.title)),
            );
        }
    }
    file.write(root, format!("<< /Type /Outlines{} >>", ends(lists.get(&None))));
    root
}

fn attachments(file: &mut File, setup: &Setup) -> String {
    let mut files: Vec<(&String, usize)> = Vec::new();
    for (name, data) in &setup.attachments {
        let kind = match name.rsplit('.').next().unwrap_or_default().to_lowercase().as_str() {
            "xml" => "text#2Fxml",
            "csv" => "text#2Fcsv",
            "txt" => "text#2Fplain",
            "json" => "application#2Fjson",
            "pdf" => "application#2Fpdf",
            "png" => "image#2Fpng",
            "jpg" | "jpeg" => "image#2Fjpeg",
            _ => "application#2Foctet-stream",
        };
        let about = format!("/Type /EmbeddedFile /Subtype /{kind} /Params << /Size {} >>", data.len());
        let data = file.packed(&about, data);
        // An invoice for programs says the same as the pages.
        let relation = if name.ends_with(".xml") { "Alternative" } else { "Unspecified" };
        let name_text = string(name);
        let entry = file.add(format!(
            "<< /Type /Filespec /F {name_text} /UF {name_text} /Desc {name_text} /AFRelationship /{relation} \
             /EF << /F {data} 0 R /UF {data} 0 R >> >>"
        ));
        files.push((name, entry));
    }
    let all: String = files.iter().map(|(_, entry)| format!("{entry} 0 R ")).collect();
    files.sort();
    let names: String = files.iter().map(|(name, entry)| format!("{} {entry} 0 R ", string(name))).collect();
    format!(" /AF [{all}] /Names << /EmbeddedFiles << /Names [{names}] >> >>")
}

/// The parts of the document and what belongs to them, for programs that read it
/// aloud or take the text out.
struct Tree<'a> {
    nodes: &'a [Node],
    /// Links around whole elements, each with the part around it.
    added: Vec<(&'static str, usize)>,
    kids: Vec<Vec<Kid>>,
    is_there: Vec<bool>,
    /// The part of each piece of each page.
    pieces: Vec<Vec<usize>>,
    objects: Vec<usize>,
}

enum Kid {
    Node(usize),
    Piece(usize, usize),
    Object(usize),
}

/// Parts that hold text, in which the order of the pieces counts.
fn is_inline(role: &str) -> bool {
    matches!(role, "P" | "H1" | "H2" | "H3" | "H4" | "H5" | "H6" | "Link" | "Lbl" | "Figure" | "Form")
}

impl<'a> Tree<'a> {
    fn new(nodes: &'a [Node]) -> Tree<'a> {
        let mut tree = Tree {
            nodes,
            added: Vec::new(),
            kids: nodes.iter().map(|_| Vec::new()).collect(),
            is_there: vec![false; nodes.len()],
            pieces: Vec::new(),
            objects: Vec::new(),
        };
        tree.is_there[0] = true;
        for (index, node) in nodes.iter().enumerate().skip(1) {
            if !is_inline(nodes[node.parent].role) {
                tree.attach(index);
            }
        }
        tree
    }

    fn parent(&self, node: usize) -> usize {
        self.nodes.get(node).map_or_else(|| self.added[node - self.nodes.len()].1, |node| node.parent)
    }

    fn attach(&mut self, node: usize) {
        if !self.is_there[node] {
            self.is_there[node] = true;
            let parent = self.parent(node);
            self.attach(parent);
            self.kids[parent].push(Kid::Node(node));
        }
    }

    fn piece(&mut self, node: usize, page: usize, piece: usize) {
        self.attach(node);
        self.kids[node].push(Kid::Piece(page, piece));
        if self.pieces.len() <= page {
            self.pieces.resize_with(page + 1, Vec::new);
        }
        self.pieces[page].push(node);
    }

    /// Something that a click changes, in a part with this role.
    fn object(&mut self, node: usize, role: &'static str, object: usize, number: usize) -> usize {
        let around = if node == DECORATION { 0 } else { node };
        let mut node = around;
        if self.nodes[around].role != role {
            self.added.push((role, around));
            self.kids.push(Vec::new());
            self.is_there.push(false);
            node = self.nodes.len() + self.added.len() - 1;
        }
        self.attach(node);
        self.kids[node].push(Kid::Object(object));
        self.objects.push(node);
        number
    }

    fn write(mut self, file: &mut File, pages: &[usize]) -> usize {
        self.pieces.resize_with(pages.len(), Vec::new);
        let root = file.reserve();
        let numbers: Vec<usize> =
            self.is_there.iter().map(|is_there| if *is_there { file.reserve() } else { 0 }).collect();
        for (node, number) in numbers.iter().enumerate().filter(|(_, number)| **number != 0) {
            let first =
                self.kids[node].iter().find_map(|kid| if let Kid::Piece(page, _) = kid { Some(*page) } else { None });
            let kids: String = self.kids[node]
                .iter()
                .map(|kid| match kid {
                    Kid::Node(node) => format!("{} 0 R ", numbers[*node]),
                    Kid::Piece(page, piece) if Some(*page) == first => format!("{piece} "),
                    Kid::Piece(page, piece) => format!("<< /Type /MCR /Pg {} 0 R /MCID {piece} >> ", pages[*page]),
                    Kid::Object(object) => format!("<< /Type /OBJR /Obj {object} 0 R >> "),
                })
                .collect();
            let role = self.nodes.get(node).map_or_else(|| self.added[node - self.nodes.len()].0, |node| node.role);
            let parent = if node == 0 { root } else { numbers[self.parent(node)] };
            let page = first.map_or(String::new(), |page| format!(" /Pg {} 0 R", pages[page]));
            let alt = self.nodes.get(node).and_then(|node| node.alt.as_ref());
            let alt = alt.map_or(String::new(), |alt| format!(" /Alt {}", string(alt)));
            let about = self.nodes.get(node).map_or("", |node| node.about.as_str());
            file.write(
                *number,
                format!("<< /Type /StructElem /S /{role} /P {parent} 0 R /K [{kids}]{page}{alt} {about} >>"),
            );
        }
        let mut parents = String::new();
        for (index, pieces) in self.pieces.iter().enumerate() {
            let list: String = pieces.iter().map(|node| format!("{} 0 R ", numbers[*node])).collect();
            let _ = write!(parents, "{index} [{list}] ");
        }
        for (index, node) in self.objects.iter().enumerate() {
            let _ = write!(parents, "{} {} 0 R ", pages.len() + index, numbers[*node]);
        }
        let next = pages.len() + self.objects.len();
        let table = file.add(format!("<< /Nums [{parents}] >>"));
        file.write(
            root,
            format!(
                "<< /Type /StructTreeRoot /K [{} 0 R] /ParentTree {table} 0 R /ParentTreeNextKey {next} >>",
                numbers[0]
            ),
        );
        root
    }
}

fn font(file: &mut File, index: usize, face: &Face, used: &Used) -> usize {
    // Six letters say that it is only a part of the font.
    let start = |place: usize| (b'A' + (index / place % 26) as u8) as char;
    let subset = format!("UXPD{}{}+{}", start(26), start(1), face.name);
    let mut glyphs: Vec<(u16, u16, char)> =
        used.order.iter().map(|(glyph, letter)| (used.numbers[glyph], *glyph, *letter)).collect();
    if !used.numbers.contains_key(&0) {
        glyphs.push((0, 0, '\0'));
    }
    glyphs.sort_unstable();
    let (name, embedded, kind) = match face.postscript() {
        Some(outlines) => {
            let number = file.packed("/Subtype /CIDFontType0C", outlines);
            (face.name.clone(), format!("/FontFile3 {number} 0 R"), "/CIDFontType0")
        }
        None => {
            let order: Vec<u16> = glyphs.iter().map(|(_, glyph, _)| *glyph).collect();
            let data = face.subset(&order);
            let number = file.packed(&format!("/Length1 {}", data.len()), &data);
            (subset, format!("/FontFile2 {number} 0 R"), "/CIDFontType2 /CIDToGIDMap /Identity")
        }
    };
    let thousand = |share: f64| (share * 1000.0).round() as i32;
    let bounds = face.bounds().map(|value| value.to_string()).join(" ");
    let (ascent, descent) = (thousand(face.ascent), -thousand(face.descent));
    let about = file.add(format!(
        "<< /Type /FontDescriptor /FontName /{name} /Flags 4 /FontBBox [{bounds}] /ItalicAngle 0 /Ascent {ascent} \
         /Descent {descent} /CapHeight {ascent} /StemV 80 {embedded} >>"
    ));
    let widths: String = glyphs
        .iter()
        .map(|(number, glyph, _)| format!("{number} [{}] ", short(face.advance(*glyph) * 1000.0)))
        .collect();
    let inner = file.add(format!(
        "<< /Type /Font /Subtype {kind} /BaseFont /{name} /FontDescriptor {about} 0 R \
         /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /W [{widths}] >>"
    ));
    // Without this, text that is copied out of the document is nonsense.
    let mut map = String::from(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) \
         /Supplement 0 >> def\n/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\n\
         endcodespacerange\n",
    );
    let letters: Vec<String> = glyphs
        .iter()
        .filter(|(_, glyph, _)| *glyph != 0)
        .map(|(number, _, letter)| {
            let letter = if *letter == '\u{a0}' { ' ' } else { *letter };
            let units: String = letter.encode_utf16(&mut [0; 2]).iter().map(|unit| format!("{unit:04X}")).collect();
            format!("<{number:04X}> <{units}>\n")
        })
        .collect();
    for part in letters.chunks(100) {
        let _ = write!(map, "{} beginbfchar\n{}endbfchar\n", part.len(), part.concat());
    }
    map += "endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n";
    let map = file.packed("", map.as_bytes());
    file.add(format!(
        "<< /Type /Font /Subtype /Type0 /BaseFont /{name} /Encoding /Identity-H /DescendantFonts [{inner} 0 R] \
         /ToUnicode {map} 0 R >>"
    ))
}
