# Elements

Two elements do most of the work: a `View` puts things below each other, a `Row` beside each other.

```rust,picture
# use uxpdf::prelude::*;
# let view =
uxpdf! {
    Row { gap: 16,
        View { grow: 1, padding: 12, gap: 4, background: Color::SURFACE, corner_radius: 6,
            Text { bold: true, "A view" }
            "Its children stand below each other,"
            "with a gap between them."
        }
        View { width: 120, padding: 12, border: 1, corner_radius: 6,
            "This one has a width, the other takes the rest."
        }
    }
}
# ;
```

## Space

| Property | What it does |
|---|---|
| `gap` | Space between the children of a `View`, a `Row`, a `List` or `Columns` |
| `padding` | Space inside, on all sides. Also `padding_x`, `padding_y`, `padding_top`, `padding_right`, `padding_bottom`, `padding_left` |
| `width`, `height` | A fixed size. What does not fit into a height stands out at the bottom |
| `max_width`, `min_height` | A limit |
| `grow` | A share of the free space: in a `Row` of its width, in a `View` with a `height` of that |

Without a `width`, a child of a `Row` is as wide as its content, and a child of a `View` as wide as the view.

## Where children stand

`align` is across the direction, `justify` along it:

```rust,picture
# use uxpdf::prelude::*;
# let view =
uxpdf! {
    Row { gap: 12,
        View { grow: 1, height: 80, background: Color::SURFACE, align: Align::Center, justify: Justify::Center,
            "In the middle"
        }
        View { grow: 1, height: 80, background: Color::SURFACE, align: Align::End, justify: Justify::SpaceBetween,
            "One at the top"
            "one at the bottom"
        }
    }
    Row { padding_top: 10, justify: Justify::SpaceBetween, "Left" "Right" }
}
# ;
```

A `Row` with `wrap: true` goes on in another line when it is full, as words do.

## Out of the flow

`place` takes an element out of the row of the others and puts it into a corner, to a side or into the middle of the element
around it. `offset_x` and `offset_y` move it from there. Others stand as if it was not there.

```rust,picture
# use uxpdf::prelude::*;
# let view =
uxpdf! {
    View { height: 90, border: 1, corner_radius: 8, padding: 12,
        "The content"
        Text { place: Place::BottomRight, offset_x: -10, offset_y: -8, color: Color::MUTED, "bottom right" }
        Text { place: Place::Center, rotate: -12, opacity: 0.15, font_size: 34, bold: true, "PAID" }
    }
}
# ;
```

## Everything else

| Property | What it does |
|---|---|
| `background`, `border`, `border_color`, `corner_radius` | How the box looks |
| `opacity`, `rotate`, `clip` | Less visible, turned by degrees, and cut off at its edges |
| `keep_together` | Moves to the next page as a whole if it does not fit |
| `keep_with_next` | Never stands at the end of a page without what follows |
| `link` | Opens an address, or goes to an `anchor`: `link: "#terms"` |
| `anchor`, `bookmark` | A name for links, and an entry in the list that readers show beside the pages |
| `alt` | What a picture shows, for people who cannot see it |

All of them, and the [properties of texts](texts.md), work on every element that has a box. Texts in an element take over how
it looks: `View { font_size: 8, color: Color::MUTED, … }` is enough for all of them.

`Rule {}` is a line across. `height` and `background` change it.
