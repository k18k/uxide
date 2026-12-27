# Passwords, archives, invoices, forms

These are options of the document:

| Option | What it does |
|---|---|
| `title`, `author`, `subject`, `keywords` | What readers and programs that sort files show |
| `language` | `"en"`, `"pl"`, for programs that read texts aloud |
| `password` | The file opens only with it |
| `owner_password` | With it, a reader may do everything |
| `forbid_printing`, `forbid_copying`, `forbid_changing` | A request to the reader, and no lock |
| `archive` | PDF/A-3b |
| `accessible` | PDF/UA-1 |
| `tagged = false` | A smaller file, without the structure below |

## Passwords

```rust
use uxpdf::prelude::*;

#[pdf(password = input.clone(), owner_password = "only we know", forbid_changing = true)]
fn Payslip(input: String) {
    uxpdf! { "Secret" }
}
```

The content is encrypted with AES-256, as PDF 2.0 defines it. Readers since about 2010 open it. A short password can be
guessed, so do not rely on a date of birth.

## For everyone

Files are tagged: headings, paragraphs, lists, tables with their headings, links and pictures with their `alt`. Screen readers
use that, and so does everything that takes texts out of files.

`accessible = true` also says so in the file, as PDF/UA-1 wants it, and checks that there is a `title` and a `language`. Give each
picture that says something an `alt`; one without it counts as decoration.

## For archives

`archive = true` makes PDF/A-3b, which many offices ask for: everything that the file needs is in it. It cannot have a password or
fields to fill in.

## Electronic invoices

Factur-X and ZUGFeRD are PDF/A files with the invoice as XML in them. uxpdf makes the file around it; the XML is yours:

```rust
use uxpdf::prelude::*;

#[pdf(archive = true, title = "Invoice 17")]
fn Invoice() {
    uxpdf! { "Invoice 17" }
}

let xml = "<rsm:CrossIndustryInvoice>…</rsm:CrossIndustryInvoice>";
let bytes = Invoice().attach("factur-x.xml", xml).bytes().unwrap();
# assert!(!bytes.is_empty());
```

`attach` puts any other file in too, such as the rows of a report as CSV.

## Fields to fill in

```rust,picture
# use uxpdf::prelude::*;
# let view =
uxpdf! {
    Row { gap: 10, align: Align::Center, "City" TextField { name: "city", value: "Kraków", grow: 1 } }
    Row { gap: 8, align: Align::Center, padding_top: 10, CheckBox { name: "agree", checked: true } "I agree" }
}
# ;
```

Each needs a `name` of its own. `multiline: true` with a `height` is for longer texts. What people type is shown in the font of their
reader, which may lack letters outside of Western Europe.
