//! Writes the PDF file: objects, streams and the table of where they are.

use std::collections::BTreeMap;
use std::fmt::Write;

use crate::font::Face;
use crate::layout::{Layout, Mark};
use crate::view::Color;
use crate::{Setup, deflate};

struct File {
    bytes: Vec<u8>,
    places: Vec<usize>,
}

impl File {
    /// The number of an object that is written later.
    fn reserve(&mut self) -> usize {
        self.places.push(0);
        self.places.len()
    }

    fn write(&mut self, number: usize, content: &[u8]) {
        self.places[number - 1] = self.bytes.len();
        self.bytes.extend(format!("{number} 0 obj\n").as_bytes());
        self.bytes.extend(content);
        self.bytes.extend(b"\nendobj\n");
    }

    fn add(&mut self, content: &str) -> usize {
        let number = self.reserve();
        self.write(number, content.as_bytes());
        number
    }

    fn stream(&mut self, about: &str, data: &[u8]) -> usize {
        let number = self.reserve();
        let mut content = format!("<< {about} /Length {} >>\nstream\n", data.len()).into_bytes();
        content.extend(data);
        content.extend(b"\nendstream");
        self.write(number, &content);
        number
    }

    fn packed(&mut self, about: &str, data: &[u8]) -> usize {
        self.stream(&format!("{about} /Filter /FlateDecode"), &deflate::pack(data))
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
fn short(value: f64) -> String {
    let text = format!("{value:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0".into() } else { text.into() }
}

fn paint(color: Color, sign: &str) -> String {
    let [red, green, blue] = color.0.map(short);
    format!("{red} {green} {blue} {sign}\n")
}

/// The glyphs of a font that the document uses, each with its letter.
#[derive(Default)]
struct Used {
    numbers: BTreeMap<u16, usize>,
    order: Vec<(u16, char)>,
}

impl Used {
    fn number(&mut self, glyph: u16, letter: char) -> usize {
        if let Some(number) = self.numbers.get(&glyph) {
            return *number;
        }
        self.order.push((glyph, letter));
        // 0 is the empty box.
        let number = if glyph == 0 { 0 } else { self.order.iter().filter(|(glyph, _)| *glyph != 0).count() };
        self.numbers.insert(glyph, number);
        number
    }
}

pub(crate) fn write(setup: &Setup, layout: &Layout) -> Vec<u8> {
    let mut file = File { bytes: b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec(), places: Vec::new() };
    let (catalog, pages) = (file.reserve(), file.reserve());
    let mut used: Vec<Used> = layout.faces.iter().map(|_| Used::default()).collect();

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

    let resources = file.reserve();
    let mut kids = Vec::new();
    for marks in &layout.pages {
        let (content, links) = page(setup, marks, &mut used);
        let content = file.packed("", content.as_bytes());
        let links: Vec<String> = links.iter().map(|link| format!("{} 0 R", file.add(link))).collect();
        let links = if links.is_empty() { String::new() } else { format!(" /Annots [{}]", links.join(" ")) };
        let (width, height) = (short(setup.size.0), short(setup.size.1));
        kids.push(file.add(&format!(
            "<< /Type /Page /Parent {pages} 0 R /MediaBox [0 0 {width} {height}] /Resources {resources} 0 R \
             /Contents {content} 0 R{links} >>"
        )));
    }

    let fonts: String = layout
        .faces
        .iter()
        .zip(&used)
        .enumerate()
        .map(|(index, (face, used))| format!("/F{index} {} 0 R ", font(&mut file, index, face, used)))
        .collect();
    let pictures: String =
        pictures.iter().enumerate().map(|(index, number)| format!("/I{index} {number} 0 R ")).collect();
    file.write(resources, format!("<< /Font << {fonts}>> /XObject << {pictures}>> >>").as_bytes());
    let list: String = kids.iter().map(|kid| format!("{kid} 0 R ")).collect();
    file.write(pages, format!("<< /Type /Pages /Count {} /Kids [{list}] >>", kids.len()).as_bytes());
    let language = setup.language.as_ref().map_or(String::new(), |language| format!(" /Lang {}", string(language)));
    let title = if setup.title.is_some() { " /ViewerPreferences << /DisplayDocTitle true >>" } else { "" };
    file.write(catalog, format!("<< /Type /Catalog /Pages {pages} 0 R{language}{title} >>").as_bytes());

    let mut about = String::from("<< /Producer (uxpdf)");
    for (name, value) in [("Title", &setup.title), ("Author", &setup.author)] {
        if let Some(value) = value {
            let _ = write!(about, " /{name} {}", string(value));
        }
    }
    let about = file.add(&(about + " >>"));

    let start = file.bytes.len();
    let count = file.places.len() + 1;
    let mut end = format!("xref\n0 {count}\n0000000000 65535 f \n");
    for place in &file.places {
        let _ = writeln!(end, "{place:010} 00000 n ");
    }
    let _ =
        write!(end, "trailer\n<< /Size {count} /Root {catalog} 0 R /Info {about} 0 R >>\nstartxref\n{start}\n%%EOF\n");
    file.bytes.extend(end.as_bytes());
    file.bytes
}

/// The commands that draw a page, and its links. PDF counts from the bottom.
fn page(setup: &Setup, marks: &[Mark], used: &mut [Used]) -> (String, Vec<String>) {
    let height = setup.size.1;
    let (mut out, mut links) = (String::new(), Vec::new());
    for mark in marks {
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
                let (width, high) = (width - 2.0 * inset, high - 2.0 * inset);
                let radius = (radius - inset).min(width / 2.0).min(high / 2.0);
                out += &outline(x + inset, height - y - inset - high, width, high, radius);
                out += match (fill, line) {
                    (Some(_), Some(_)) => "B\nQ\n",
                    (Some(_), None) => "f\nQ\n",
                    _ => "S\nQ\n",
                };
            }
            Mark::Line { x, y, size, color, face, glyphs, text } => {
                let codes: String = glyphs
                    .iter()
                    .zip(text.chars())
                    .map(|(glyph, letter)| format!("{:04X}", used[*face].number(*glyph, letter)))
                    .collect();
                let _ = write!(out, "BT\n/F{face} {} Tf\n{}", short(*size), paint(*color, "rg"));
                let _ = writeln!(out, "{} {} Td\n<{codes}> Tj\nET", short(*x), short(height - y));
            }
            Mark::Picture { x, y, width, height: high, index } => {
                let place = [*width, 0.0, 0.0, *high, *x, height - y - high].map(short).join(" ");
                let _ = writeln!(out, "q\n{place} cm\n/I{index} Do\nQ");
            }
            Mark::Link { x, y, width, height: high, address: to } => {
                let place = [*x, height - y - high, x + width, height - y].map(short).join(" ");
                links.push(format!(
                    "<< /Type /Annot /Subtype /Link /Border [0 0 0] /Rect [{place}] /A << /S /URI /URI {} >> >>",
                    address(to)
                ));
            }
        }
    }
    (out, links)
}

fn outline(x: f64, y: f64, width: f64, height: f64, radius: f64) -> String {
    if radius <= 0.0 {
        return format!("{} re\n", [x, y, width, height].map(short).join(" "));
    }
    // A curve that looks like a quarter of a circle.
    let near = radius * 0.4477;
    let (right, top) = (x + width, y + height);
    let line = |points: [f64; 2]| points.map(short).join(" ") + " l\n";
    let curve = |points: [f64; 6]| points.map(short).join(" ") + " c\n";
    [
        [x + radius, y].map(short).join(" ") + " m\n",
        line([right - radius, y]),
        curve([right - near, y, right, y + near, right, y + radius]),
        line([right, top - radius]),
        curve([right, top - near, right - near, top, right - radius, top]),
        line([x + radius, top]),
        curve([x + near, top, x, top - near, x, top - radius]),
        line([x, y + radius]),
        curve([x, y + near, x + near, y, x + radius, y]),
        "h\n".into(),
    ]
    .concat()
}

fn font(file: &mut File, index: usize, face: &Face, used: &Used) -> usize {
    let order: Vec<(u16, char)> = used.order.iter().copied().filter(|(glyph, _)| *glyph != 0).collect();
    let glyphs: Vec<u16> = std::iter::once(0).chain(order.iter().map(|(glyph, _)| *glyph)).collect();
    let data = face.subset(&glyphs);
    let embedded = file.packed(&format!("/Length1 {}", data.len()), &data);
    // Six letters say that it is only a part of the font.
    let name = format!("UXPDF{}+Font{index}", (b'A' + (index % 26) as u8) as char);
    let thousand = |share: f64| (share * 1000.0).round() as i32;
    let bounds = face.bounds().map(|value| value.to_string()).join(" ");
    let (ascent, descent) = (thousand(face.ascent), -thousand(face.descent));
    let about = file.add(&format!(
        "<< /Type /FontDescriptor /FontName /{name} /Flags 4 /FontBBox [{bounds}] /ItalicAngle 0 /Ascent {ascent} \
         /Descent {descent} /CapHeight {ascent} /StemV 80 /FontFile2 {embedded} 0 R >>"
    ));
    let widths: Vec<String> = glyphs.iter().map(|glyph| thousand(face.advance(*glyph)).to_string()).collect();
    let inner = file.add(&format!(
        "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /{name} /CIDToGIDMap /Identity /FontDescriptor {about} 0 R \
         /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /W [0 [{}]] >>",
        widths.join(" ")
    ));
    // Without this, text that is copied out of the document is nonsense.
    let mut map = String::from(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CMapName /Letters def\n/CMapType 2 def\n\
         1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
    );
    let letters: Vec<String> = order
        .iter()
        .enumerate()
        .map(|(index, (_, letter))| {
            let units: String = letter.encode_utf16(&mut [0; 2]).iter().map(|unit| format!("{unit:04X}")).collect();
            format!("<{:04X}> <{units}>\n", index + 1)
        })
        .collect();
    for part in letters.chunks(100) {
        let _ = write!(map, "{} beginbfchar\n{}endbfchar\n", part.len(), part.concat());
    }
    map += "endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n";
    let map = file.packed("", map.as_bytes());
    file.add(&format!(
        "<< /Type /Font /Subtype /Type0 /BaseFont /{name} /Encoding /Identity-H /DescendantFonts [{inner} 0 R] \
         /ToUnicode {map} 0 R >>"
    ))
}
