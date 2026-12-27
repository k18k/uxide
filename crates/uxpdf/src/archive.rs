//! What PDF/A, PDF/UA and electronic invoices want to find in a file.

use crate::Setup;

/// The part that makes PDF/A one that also takes attached files.
const PART: u8 = 3;

fn safe(text: &str) -> String {
    let text = text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    text.chars().filter(|letter| !letter.is_control()).collect()
}

/// The notes about the file, for programs that sort documents.
pub(crate) fn metadata(setup: &Setup) -> String {
    let mut about = String::new();
    if let Some(title) = &setup.title {
        about += &format!(
            "<dc:title><rdf:Alt><rdf:li xml:lang=\"x-default\">{}</rdf:li></rdf:Alt></dc:title>\n",
            safe(title)
        );
    }
    if let Some(author) = &setup.author {
        about += &format!("<dc:creator><rdf:Seq><rdf:li>{}</rdf:li></rdf:Seq></dc:creator>\n", safe(author));
    }
    if let Some(subject) = &setup.subject {
        about += &format!(
            "<dc:description><rdf:Alt><rdf:li xml:lang=\"x-default\">{}</rdf:li></rdf:Alt></dc:description>\n",
            safe(subject)
        );
    }
    if let Some(keywords) = &setup.keywords {
        about += &format!("<pdf:Keywords>{}</pdf:Keywords>\n", safe(keywords));
    }
    about += "<pdf:Producer>uxpdf</pdf:Producer>\n";
    if setup.archive {
        about += &format!("<pdfaid:part>{PART}</pdfaid:part>\n<pdfaid:conformance>B</pdfaid:conformance>\n");
    }
    if setup.accessible {
        about += "<pdfuaid:part>1</pdfuaid:part>\n";
    }
    let mut more = String::new();
    let mut schemas = String::new();
    if setup.archive && setup.accessible {
        schemas += &schema(
            "PDF/UA",
            "http://www.aiim.org/pdfua/ns/id/",
            "pdfuaid",
            &[("part", "Integer", "The part of the standard")],
        );
    }
    let invoice = setup.attachments.iter().find(|(name, _)| matches!(name.as_str(), "factur-x.xml" | "xrechnung.xml"));
    if let Some((name, file)) = invoice.filter(|_| setup.archive) {
        let text = String::from_utf8_lossy(file).to_lowercase();
        let level = match () {
            _ if text.contains("xrechnung") => "XRECHNUNG",
            _ if text.contains("extended") => "EXTENDED",
            _ if text.contains("basicwl") => "BASIC WL",
            _ if text.contains("urn:factur-x.eu:1p0:minimum") => "MINIMUM",
            _ if text.contains("urn:factur-x.eu:1p0:basic") => "BASIC",
            _ => "EN 16931",
        };
        more = format!(
            "<rdf:Description rdf:about=\"\" xmlns:fx=\"{FACTUR_X}\"><fx:DocumentType>INVOICE</fx:DocumentType>\
             <fx:DocumentFileName>{}</fx:DocumentFileName><fx:Version>1.0</fx:Version>\
             <fx:ConformanceLevel>{level}</fx:ConformanceLevel></rdf:Description>\n",
            safe(name)
        );
        let fields = [
            ("DocumentFileName", "Text", "The name of the attached invoice"),
            ("DocumentType", "Text", "INVOICE"),
            ("Version", "Text", "The version of the standard"),
            ("ConformanceLevel", "Text", "The profile of the invoice"),
        ];
        schemas += &schema("Factur-X", FACTUR_X, "fx", &fields);
    }
    if !schemas.is_empty() {
        more += &format!(
            "<rdf:Description rdf:about=\"\" xmlns:pdfaExtension=\"http://www.aiim.org/pdfa/ns/extension/\" \
             xmlns:pdfaSchema=\"http://www.aiim.org/pdfa/ns/schema#\" xmlns:pdfaProperty=\"http://www.aiim.org/pdfa/ns/property#\">\
             <pdfaExtension:schemas><rdf:Bag>{schemas}</rdf:Bag></pdfaExtension:schemas></rdf:Description>\n"
        );
    }
    format!(
        "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">\n\
         <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n<rdf:Description rdf:about=\"\" \
         xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:pdf=\"http://ns.adobe.com/pdf/1.3/\" \
         xmlns:pdfaid=\"http://www.aiim.org/pdfa/ns/id/\" xmlns:pdfuaid=\"http://www.aiim.org/pdfua/ns/id/\">\n\
         {about}</rdf:Description>\n{more}</rdf:RDF>\n</x:xmpmeta>\n<?xpacket end=\"w\"?>"
    )
}

const FACTUR_X: &str = "urn:factur-x:pdfa:CrossIndustryDocument:invoice:1p0#";

/// PDF/A takes fields of others only with a description.
fn schema(title: &str, address: &str, prefix: &str, fields: &[(&str, &str, &str)]) -> String {
    let fields: String = fields
        .iter()
        .map(|(name, kind, about)| {
            format!(
                "<rdf:li rdf:parseType=\"Resource\"><pdfaProperty:name>{name}</pdfaProperty:name>\
                 <pdfaProperty:valueType>{kind}</pdfaProperty:valueType><pdfaProperty:category>external</pdfaProperty:category>\
                 <pdfaProperty:description>{about}</pdfaProperty:description></rdf:li>"
            )
        })
        .collect();
    format!(
        "<rdf:li rdf:parseType=\"Resource\"><pdfaSchema:schema>{title}</pdfaSchema:schema>\
         <pdfaSchema:namespaceURI>{address}</pdfaSchema:namespaceURI><pdfaSchema:prefix>{prefix}</pdfaSchema:prefix>\
         <pdfaSchema:property><rdf:Seq>{fields}</rdf:Seq></pdfaSchema:property></rdf:li>"
    )
}

/// What red, green and blue mean: the color profile of sRGB, made from its definition.
pub(crate) fn colors() -> Vec<u8> {
    let fixed = |value: f64| ((value * 65536.0).round() as i32).to_be_bytes();
    let point = |values: [f64; 3]| [&b"XYZ \0\0\0\0"[..], &values.map(fixed).concat()].concat();
    let name = b"sRGB\0";
    let mut desc = b"desc\0\0\0\0".to_vec();
    desc.extend((name.len() as u32).to_be_bytes());
    desc.extend(name);
    desc.extend([0; 4 + 4 + 2 + 1 + 67]);
    let mut curve = b"curv\0\0\0\0".to_vec();
    curve.extend(1024_u32.to_be_bytes());
    for step in 0..1024 {
        let value = f64::from(step) / 1023.0;
        let light = if value <= 0.04045 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) };
        curve.extend(((light * 65535.0).round() as u16).to_be_bytes());
    }
    let white = [0.9642, 1.0, 0.8249];
    let parts: [(&[u8; 4], Vec<u8>); 7] = [
        (b"desc", desc),
        (b"cprt", b"text\0\0\0\0No copyright\0".to_vec()),
        (b"wtpt", point(white)),
        (b"rXYZ", point([0.4360747, 0.2225045, 0.0139322])),
        (b"gXYZ", point([0.3850649, 0.7168786, 0.0971045])),
        (b"bXYZ", point([0.1430804, 0.0606169, 0.7141733])),
        (b"rTRC", curve),
    ];
    let mut table = Vec::new();
    let mut data = Vec::new();
    let start = 128 + 4 + 9 * 12;
    for (name, part) in parts {
        // The three colors share one curve.
        let names: &[&[u8; 4]] = if name == b"rTRC" { &[b"rTRC", b"gTRC", b"bTRC"] } else { &[name] };
        for name in names {
            table.extend(*name);
            table.extend(((start + data.len()) as u32).to_be_bytes());
            table.extend((part.len() as u32).to_be_bytes());
        }
        data.extend(part);
        data.resize(data.len().next_multiple_of(4), 0);
    }
    let mut file = ((start + data.len()) as u32).to_be_bytes().to_vec();
    file.extend([0, 0, 0, 0, 2, 0x10, 0, 0]);
    file.extend(b"mntrRGB XYZ ");
    file.extend([2026_u16, 1, 1, 0, 0, 0].map(u16::to_be_bytes).concat());
    file.extend(b"acsp");
    file.resize(68, 0);
    file.extend(white.map(fixed).concat());
    file.resize(128, 0);
    file.extend(9_u32.to_be_bytes());
    file.extend(table);
    file.extend(data);
    file
}
