# Tables

A `TableHead` and `TableRow`s, in which each element is a cell:

```rust,picture
# use uxpdf::prelude::*;
# let view =
uxpdf! {
    Table { columns: [Column::share(1), Column::fit().end(), Column::points(70).end()],
        TableHead { "Product" "Pieces" "Price" }
        TableRow { "Green tea" "12" "48.00" }
        TableRow { "Teapot, cast iron" "1" "85.50" }
        TableRow { bold: true, Text { span: 2, "Total" } "133.50" }
    }
}
# ;
```

When a table goes on over several pages, its heading is there again on each of them, and no row is torn apart.

## Columns

| Column | How wide |
|---|---|
| `Column::share(1)` | A part of the width that is left: 2 is twice as wide as 1 |
| `Column::fit()` | As wide as its widest cell |
| `Column::points(70)` | Fixed |

`.end()` moves the cells to the right, as numbers should stand, and `.center()` into the middle. Without `columns`, all have the
same width.

## Looks

`look` is one of four, and the [theme](themes.md) has the one for tables that do not say it:

```rust,picture
# use uxpdf::prelude::*;
# let view =
uxpdf! {
    Row { gap: 14, font_size: 8.5,
        Table { grow: 1, look: TableLook::Lines, TableHead { "Lines" "" } TableRow { "a" "1" } TableRow { "b" "2" } }
        Table { grow: 1, look: TableLook::Stripes, TableHead { "Stripes" "" } TableRow { "a" "1" } TableRow { "b" "2" } }
        Table { grow: 1, look: TableLook::Grid, TableHead { "Grid" "" } TableRow { "a" "1" } TableRow { "b" "2" } }
        Table { grow: 1, look: TableLook::Plain, TableHead { "Plain" "" } TableRow { "a" "1" } TableRow { "b" "2" } }
    }
}
# ;
```

Rows and cells can have a `background` and all [properties of texts](texts.md). `cell_padding_x` and `cell_padding_y` are the
space in the cells, and `align: Align::Center` on a table or a row puts cells into the middle of its height.

## Cells over several columns and rows

```rust,picture
# use uxpdf::prelude::*;
# let view =
uxpdf! {
    Table { look: TableLook::Grid, align: Align::Center,
        TableHead { Text { row_span: 2, "Team" } Text { span: 2, align: Align::Center, "2026" } }
        TableHead { "Spring" "Autumn" }
        TableRow { Text { row_span: 2, "North" } "14" "21" }
        TableRow { "9" View { background: Color::ACCENT.tint(0.12), "30" } }
    }
}
# ;
```

Rows that are connected by a `row_span` stay on one page.

A cell can be any element, also a `View` with several texts, a picture or another table. An element between the rows that is no
`TableRow` fills the whole width.
