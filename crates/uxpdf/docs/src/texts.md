# Texts

A text in quotes is enough. `Text { … }` gives it a look, and `Span { … }` gives one to a part of it.

```rust,picture
# use uxpdf::prelude::*;
# let view =
uxpdf! {
    "Just a text."
    Text { font_size: 16, bold: true, "A larger one" }
    Text {
        "The total is " Span { bold: true, color: Color::ACCENT, "120.00" } ", due "
        Span { underline: true, "tomorrow" } ". See " Span { link: "https://example.com", color: Color::BLUE, "the terms" } "."
    }
    Text { "Water is H" Span { subscript: true, "2" } "O, and a room has 20 m" Span { superscript: true, "2" } "." }
}
# ;
```

| Property | What it does |
|---|---|
| `font_size` | In points |
| `bold`, `italic`, `underline`, `strikethrough` | `true` or `false`: `bold: total > 100.0` |
| `color` | [A color](themes.md) |
| `line_height` | From one line to the next, as a multiple of the size |
| `letter_spacing` | More space between letters, in points |
| `align` | `Start`, `Center`, `End`, or `Stretch` for lines that end below each other |
| `max_lines` | Ends with … if there is more |
| `font` | [Another font](themes.md#fonts) |

A line break in the text begins a new line. Lines end between words and after hyphens; a soft hyphen (`\u{ad}`) shows only
where a line ends. Neither the first nor the last line of a paragraph stands alone on a page.

## Headings

```rust,picture
# use uxpdf::prelude::*;
# let view =
uxpdf! {
    Heading { level: 2, "A chapter" }
    "A heading stays with what follows it, also at the end of a page, and is a bookmark in the reader."
    Heading { level: 3, "A smaller one" }
}
# ;
```

There are six levels, and `Heading { … }` alone is the first. From the third on they look the same. How they look comes from the
[theme](themes.md). `Contents {}` lists them [with their pages](pages.md#contents).

## Lists

```rust,picture
# use uxpdf::prelude::*;
# let view =
uxpdf! {
    Row { gap: 24,
        List { grow: 1, "Apples" "Pears" List { marker: "–", "green ones" "yellow ones" } }
        List { grow: 1, numbered: true, start: 3, "The third step" "The fourth step" }
    }
}
# ;
```

A point can be any element, and lists can stand in lists.

## Columns

```rust,picture
# use uxpdf::prelude::*;
# let view =
uxpdf! {
    Columns { count: 3, gap: 16, font_size: 8.5,
        "In columns, a long text goes on at the top of the next one. All of them get about the same length, and they can go on over several pages. Few people like to read lines that are much longer than sixty letters, so columns help on wide paper."
    }
}
# ;
```

## Numbers

`Numbers` writes them as people in a country do:

```rust
use uxpdf::Numbers;

assert_eq!(Numbers::ENGLISH.show(1234.5, 2), "1,234.50");
assert_eq!(Numbers::GERMAN.show(1234.5, 2), "1.234,50");
assert_eq!(Numbers::POLISH.show(1234.5, 0), "1\u{a0}234"); // with a space at which no line ends
assert_eq!(Numbers::new('_', '.').show(1234.5, 1), "1_234.5");
```
