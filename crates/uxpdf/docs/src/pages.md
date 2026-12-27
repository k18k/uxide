# Pages

The content flows over as many pages as it needs. The options of the document say what a page is:

```rust
use uxpdf::prelude::*;

#[pdf(size = PageSize::A5, landscape = true, margin = 40, margin_bottom = 60)]
fn Flyer() {
    uxpdf! { "Hello" }
}
```

Sizes are `A3`, `A4`, `A5`, `LETTER` and `LEGAL`, `PageSize::millimeters(210.0, 74.0)` and `PageSize::points(…)`. Without an
option it is A4 with a margin of 48 points.

## On every page

`EachPage(page, total)` stands on each page and knows its number and how many there are:

```rust,picture,h100
# use uxpdf::prelude::*;
#[pdf(margin_bottom = 40)]
# fn Two() {
uxpdf! {
    EachPage(page, total) {
        View { height: 6, background: Color::ACCENT }
        Text { place: Place::BottomLeft, font_size: 8, color: Color::MUTED, "The yearly report" }
        Text { place: Place::BottomRight, font_size: 8, color: Color::MUTED, "{page} / {total}" }
    }
    "The first page"
    PageBreak {}
    "The second page"
}
# }
```

- It covers the page up to 24 points from the edge; `inset` changes that. It does not move the content, so the `margin` of the
  document has to leave room for it.
- `if page > 1 { … }` leaves the first page out, and `if page == total { … }` is for the last one.
- It stands behind the content. `front: true` draws it over the content, for a stamp or a watermark.

## Where a page ends

- `PageBreak {}` begins a new one.
- `keep_together: true` moves an element to the next page as a whole.
- A `Row`, a row of a table and a picture are never torn apart, unless they are higher than a page.
- A `Heading` stays with what follows it, and `keep_with_next: true` does that for other elements.

## Contents

`Contents {}` lists the headings with their pages, wherever it stands. A click goes there. `level: 3` includes smaller ones.

Headings are also in the list that readers show beside the pages. `bookmark: "Title"` adds another element to it.

## Links

`link: "https://…"` opens an address. `link: "#terms"` goes to the element with `anchor: "terms"`; if there is none, you get a
warning.
