# Charts and drawings

This page shows how to draw charts and other pictures with `Canvas`, from a list of shapes. Since 0.1.2. The platform draws them itself: Core Graphics on iOS, `android.graphics.Canvas` on Android, SVG in a browser.

```rust
use uxide::prelude::*;

#[component]
fn Sales(values: Signal<Vec<f64>>) -> impl IntoView {
    let chosen = signal(None::<Point>);
    ux! {
        Canvas {
            height: 160,
            label: "Sales in 2026, rising",
            shapes: move |size: Size| {
                let values = values.get();
                let step = size.width / (values.len() - 1) as f64;
                let line: Vec<(f64, f64)> =
                    values.iter().enumerate().map(|(index, value)| (index as f64 * step, size.height - value)).collect();
                let mut shapes = vec![
                    Shape::line([(0, 40), (400, 40)], 1, Color::Separator).dashed(4),
                    Shape::line(line, 3, Color::Accent),
                    Shape::text("40", 0, 36),
                ];
                if let Some(Point { x, .. }) = chosen.get() {
                    shapes.push(Shape::line([(x, 0.0), (x, size.height)], 1, Color::Text));
                }
                shapes
            },
            on_hold: move |place: Option<Point>| chosen.set(place),
        }
    }
}

let app = uxide::headless::Headless::mount(|| ux! { Sales { values: signal(vec![20.0, 35.0, 90.0]) } });
assert_eq!(app.shapes("Sales in 2026, rising").len(), 3);
app.hold("Sales in 2026, rising", Some((120.0, 30.0)));
assert_eq!(app.shapes("Sales in 2026, rising").len(), 4);
```

- `shapes` gets the size of the canvas, and runs again when the size or a signal in it changes.
- Places are in points from the top left corner. Later shapes cover earlier ones.
- Name colors by role: they follow the theme and dark mode.
- A canvas is as wide as its parent and 200 points high, unless you set `height` or `grow`.
- Give it a `label` that says what the picture shows. A screen reader cannot read the shapes.
- Photos cannot be drawn in a canvas. Put an `Image` below it with [`Layers`](motion.md#layers).

## Shapes

| | |
|---|---|
| `Shape::line(points, width, color)` | A line through the points |
| `Shape::area(points, color)` | The filled area between them |
| `Shape::bar(x, y, width, height)` | A rectangle, in the accent color; `.corner_radius(4)` rounds it |
| `Shape::dot(x, y, radius, color)` | A filled circle |
| `Shape::path("M3 12…", color)` | Any outline as SVG path data |
| `Shape::text("Jan", x, y)` | A text whose baseline starts there; `.align(Align::Center)` centers it, and `.font_size(11)`, `.weight(…)` and `.font("Barlow Condensed")` change it. The font is one of [`[[font]]`](../reference/config.md#font), or `"monospace"`; without it that of the theme. `font` since 0.5 |

Every shape takes `.fill(color)` and `.opacity(0.5)`. Instead of a color, `area`, `dot`, `path` and `fill` also take a [gradient](theme.md#gradients) over the area of the shape: `Gradient::vertical([Color::Accent, Color::Clear])` under a line is the usual look of a chart. Outlines also take `.stroke(width, color)`, `.dashed(4)` and `.hollow()`, which leaves the inside empty.

## A box around a text

`bounds()` says where a shape is and how large. A text gets the size that it will have on this device, so a box fits around it, and it can be kept inside of the canvas. Since 0.5.

```rust
use uxide::prelude::*;

/// A card with a text, in the middle over `x` as long as there is space.
fn card(text: &str, x: f64, size: Size) -> Vec<Shape> {
    let label = |x: f64| Shape::text(text, x, 24).fill(Color::Text);
    let width = label(0.0).bounds().width;
    let label = label((x - width / 2.0).clamp(8.0, (size.width - width - 8.0).max(8.0)));
    let area = label.bounds();
    let around = Shape::bar(area.x - 8.0, area.y - 4.0, area.width + 16.0, area.height + 8.0);
    vec![around.corner_radius(6).fill(Color::Surface), label]
}
# let app = uxide::headless::Headless::mount(|| "");
# assert_eq!(card("4 Aug", 0.0, Size { width: 300.0, height: 200.0 }).len(), 2);
```

For digits that all have a cell of the same width, take the widest of them: `('0'..='9').map(|digit| Shape::text(digit, 0, 0).bounds().width)`. A browser fetches a font when a text needs it; the canvas is drawn again when it is there. In a test every letter is 0.55 times as wide as the font is high.

## A finger on the canvas

`on_hold` runs while a finger rests on the canvas and moves over it, with its place, and with `None` when it leaves. A quick swipe scrolls the screen as usual.
