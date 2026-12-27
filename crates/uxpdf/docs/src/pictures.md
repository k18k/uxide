# Pictures, codes and charts

## Photos and drawings

```rust,picture
# use uxpdf::prelude::*;
# let view =
uxpdf! {
    Row { gap: 20, align: Align::Center,
        Image { data: include_bytes!("photo.jpg"), height: 86, alt: "An app with paintings" }
        Image { data: include_bytes!("photo.jpg"), width: 70, height: 70, fit: Fit::Cover, corner_radius: 35 }
        Svg { data: include_str!("logo.svg"), width: 60, alt: "The logo" }
    }
}
# ;
```

- `Image` takes the contents of a JPEG or a PNG: `include_bytes!("photo.jpg")`, or what `std::fs::read` gave. Photos stand
  upright however the phone was held.
- With only a `width` or a `height` a picture keeps its shape. With both, `fit` says what happens: `Contain` shows all of it,
  `Cover` fills the space and cuts off the rest, `Fill` changes its shape.
- A picture that is used many times is in the file once.
- `Svg` takes the text of an SVG file, and stays sharp at any size. It draws paths, shapes, groups, texts, styles and
  transformations. A gradient becomes its first color; filters and masks are left out, with a warning.
- `alt` says what the picture shows. Without it, programs for blind people skip the picture as decoration.

A program can also make the SVG itself. The crates that draw charts, such as `plotters` and `charming`, write SVG too.

## QR codes and bar codes

```rust,picture
# use uxpdf::prelude::*;
# let view =
uxpdf! {
    Row { gap: 30, align: Align::Center,
        QrCode { data: "https://k18k.github.io/uxide/uxpdf/", width: 80 }
        View { align: Align::Center, gap: 4, BarCode { data: "UX-2026-0042", height: 40 } Text { font_size: 8, letter_spacing: 1, "UX-2026-0042" } }
    }
}
# ;
```

Leave free space around a code: readers want four of the squares of a QR code. A `BarCode` is of the kind Code 128, which
takes letters, digits and signs of ASCII.

## Charts

```rust,picture
# use uxpdf::prelude::*;
# let view =
uxpdf! {
    Row { gap: 24,
        View { grow: 1, BarChart { data: [("Mon", 12.0), ("Tue", 19.0), ("Wed", 7.5), ("Thu", 23.0)], height: 80 } }
        View { grow: 1, LineChart { data: [("Jan", 4.0), ("Feb", 9.0), ("Mar", 6.0), ("Apr", 14.0)], height: 80, alt: "Rising" } }
    }
}
# ;
```

These two are for a quick look at a few numbers. `data` takes pairs of a name and a value, `color` and `height` change the look,
and `show: |value| format!("{value} €")` writes the values. For more, put an SVG in.
