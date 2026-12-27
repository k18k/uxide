//! Colors, and the look that a whole document shares.

use crate::{Error, Font};

/// A color: a fixed one, or one of the theme, such as `Color::ACCENT`. A document
/// that uses those gets a new look by changing its [`Theme`] alone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    base: Base,
    /// How much of the color there is; the rest is white.
    share: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Base {
    Fixed([f64; 3]),
    Text,
    Muted,
    Accent,
    OnAccent,
    Line,
    Surface,
}

impl Color {
    /// The texts of the theme.
    pub const TEXT: Color = Color::of(Base::Text);
    /// Notes and labels.
    pub const MUTED: Color = Color::of(Base::Muted);
    /// What stands out.
    pub const ACCENT: Color = Color::of(Base::Accent);
    /// Texts on a background of `ACCENT`.
    pub const ON_ACCENT: Color = Color::of(Base::OnAccent);
    /// Lines between things.
    pub const LINE: Color = Color::of(Base::Line);
    /// Quiet backgrounds.
    pub const SURFACE: Color = Color::of(Base::Surface);

    pub const BLACK: Color = Color::rgb(0, 0, 0);
    pub const WHITE: Color = Color::rgb(255, 255, 255);
    pub const GRAY: Color = Color::rgb(107, 107, 107);
    pub const LIGHT_GRAY: Color = Color::rgb(230, 230, 230);
    pub const RED: Color = Color::hex(0xC92A2A);
    pub const GREEN: Color = Color::hex(0x2B8A3E);
    pub const BLUE: Color = Color::hex(0x1864AB);
    pub const ORANGE: Color = Color::hex(0xD9480F);

    const fn of(base: Base) -> Color {
        Color { base, share: 1.0 }
    }

    /// `Color::hex(0xD9480F)`
    pub const fn hex(code: u32) -> Color {
        Color::rgb((code >> 16) as u8, (code >> 8) as u8, code as u8)
    }

    /// Red, green and blue, each from 0 to 255.
    pub const fn rgb(red: u8, green: u8, blue: u8) -> Color {
        Color::of(Base::Fixed([red as f64 / 255.0, green as f64 / 255.0, blue as f64 / 255.0]))
    }

    /// A lighter one: `Color::ACCENT.tint(0.1)` is a tenth of the color on white.
    pub const fn tint(self, share: f64) -> Color {
        Color { base: self.base, share: self.share * share }
    }

    /// A color out of data: `#D9480F`, `#d40`, or the name of one of the theme, such as `accent`.
    pub fn parse(text: &str) -> Result<Color, Error> {
        let named = match text.trim() {
            "text" => Some(Color::TEXT),
            "muted" => Some(Color::MUTED),
            "accent" => Some(Color::ACCENT),
            "on_accent" => Some(Color::ON_ACCENT),
            "line" => Some(Color::LINE),
            "surface" => Some(Color::SURFACE),
            "black" => Some(Color::BLACK),
            "white" => Some(Color::WHITE),
            _ => None,
        };
        let hex = || {
            let digits = text.trim().strip_prefix('#')?;
            let digits: String = match digits.len() {
                3 => digits.chars().flat_map(|digit| [digit, digit]).collect(),
                6 => digits.into(),
                _ => return None,
            };
            u32::from_str_radix(&digits, 16).ok().map(Color::hex)
        };
        named.or_else(hex).ok_or_else(|| Error::Input(format!("`{text}` is not a color: write `#D9480F`")))
    }

    pub(crate) fn seen(self, theme: &Theme) -> [f64; 3] {
        let color = match self.base {
            Base::Fixed(color) => color,
            Base::Text => theme.fixed(theme.text),
            Base::Muted => theme.fixed(theme.muted),
            Base::Accent => theme.fixed(theme.accent),
            Base::Line => theme.fixed(theme.line),
            Base::Surface => theme.fixed(theme.surface),
            Base::OnAccent => match theme.on_accent {
                Some(color) => theme.fixed(color),
                None => {
                    let [red, green, blue] = theme.fixed(theme.accent);
                    let light = 0.299 * red + 0.587 * green + 0.114 * blue;
                    if light > 0.62 { [0.1; 3] } else { [1.0; 3] }
                }
            },
        };
        color.map(|part| 1.0 - (1.0 - part) * self.share.clamp(0.0, 1.0))
    }
}

/// How a [`Table`](crate::Table) looks without colors of its own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TableLook {
    /// A line below each row.
    Lines,
    /// A heading in the accent color, and every second row on a quiet background.
    Stripes,
    /// Lines around each cell.
    Grid,
    /// Nothing but the texts.
    Plain,
}

/// The look of a document: `#[pdf(theme = Theme::new(Color::hex(0x1864AB)))]`.
///
/// Elements use its colors by name, such as `Color::ACCENT`. With the feature
/// `json` or `yaml` a theme can come with the data:
/// `{"accent": "#1864AB", "font_size": 10}`.
#[derive(Clone)]
pub struct Theme {
    pub(crate) text: Color,
    pub(crate) muted: Color,
    pub(crate) accent: Color,
    pub(crate) on_accent: Option<Color>,
    pub(crate) line: Color,
    pub(crate) surface: Color,
    pub(crate) font: Font,
    pub(crate) heading_font: Option<Font>,
    pub(crate) heading_color: Color,
    pub(crate) heading_sizes: [f64; 3],
    pub(crate) font_size: f64,
    pub(crate) line_height: f64,
    pub(crate) table: TableLook,
}

impl Default for Theme {
    fn default() -> Theme {
        Theme {
            text: Color::hex(0x1A1A1A),
            muted: Color::hex(0x6B6B6B),
            accent: Color::hex(0x1A1A1A),
            on_accent: None,
            line: Color::hex(0xDDDDDD),
            surface: Color::hex(0xF5F5F5),
            font: Font::default(),
            heading_font: None,
            heading_color: Color::TEXT,
            heading_sizes: [2.0, 1.45, 1.15],
            font_size: 10.5,
            line_height: 1.4,
            table: TableLook::Lines,
        }
    }
}

macro_rules! change {
    ($($(#[$about:meta])* $name:ident: $type:ty => $field:ident = $value:expr;)*) => {
        $($(#[$about])*
        pub fn $name(mut self, $name: $type) -> Theme {
            self.$field = $value;
            self
        })*
    };
}

impl Theme {
    /// The usual theme with this accent, and stripes in tables.
    pub fn new(accent: Color) -> Theme {
        Theme { accent, table: TableLook::Stripes, ..Theme::default() }
    }

    change! {
        /// Texts without a color of their own.
        text: Color => text = text;
        muted: Color => muted = muted;
        accent: Color => accent = accent;
        /// Texts on the accent. Without it they are white, or dark if the accent is light.
        on_accent: Color => on_accent = Some(on_accent);
        line: Color => line = line;
        surface: Color => surface = surface;
        font: Font => font = font;
        /// Another font for headings.
        heading_font: Font => heading_font = Some(heading_font);
        heading_color: Color => heading_color = heading_color;
        /// The first three levels, as multiples of `font_size`: `[2.0, 1.45, 1.15]` without it.
        heading_sizes: [f64; 3] => heading_sizes = heading_sizes;
        /// In points; 10.5 without it.
        font_size: impl Into<f64> => font_size = font_size.into();
        /// From one line to the next, as a multiple of the size; 1.4 without it.
        line_height: impl Into<f64> => line_height = line_height.into();
        /// How tables look that do not say it.
        table: TableLook => table = table;
    }

    /// A color of the theme, which can name another one, such as `accent` for lines.
    fn fixed(&self, color: Color) -> [f64; 3] {
        // One step is enough, and there is no way to go around in circles.
        let (color, share) = match color.base {
            Base::Fixed(_) => (color, 1.0),
            Base::Accent => (self.accent, color.share),
            Base::Muted => (self.muted, color.share),
            _ => (self.text, color.share),
        };
        let share = (share * color.share).clamp(0.0, 1.0);
        match color.base {
            Base::Fixed(parts) => parts.map(|part| 1.0 - (1.0 - part) * share),
            _ => [1.0 - share; 3],
        }
    }
}

#[cfg(any(feature = "json", feature = "yaml"))]
mod data {
    use super::{Color, TableLook, Theme};
    use serde::de::{Deserialize, Deserializer, Error, MapAccess, Visitor};

    impl<'de> Deserialize<'de> for Color {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Color, D::Error> {
            let text = String::deserialize(deserializer)?;
            Color::parse(&text).map_err(|_| D::Error::custom(format!("`{text}` is not a color: write `#D9480F`")))
        }
    }

    struct Fields;

    impl<'de> Visitor<'de> for Fields {
        type Value = Theme;

        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a theme, such as {\"accent\": \"#1864AB\"}")
        }

        fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Theme, M::Error> {
            let mut theme = Theme::default();
            while let Some(name) = map.next_key::<String>()? {
                theme = match name.as_str() {
                    "text" => theme.text(map.next_value()?),
                    "muted" => theme.muted(map.next_value()?),
                    "accent" => theme.accent(map.next_value()?),
                    "on_accent" => theme.on_accent(map.next_value()?),
                    "line" => theme.line(map.next_value()?),
                    "surface" => theme.surface(map.next_value()?),
                    "heading_color" => theme.heading_color(map.next_value()?),
                    "font_size" => theme.font_size(map.next_value::<f64>()?),
                    "line_height" => theme.line_height(map.next_value::<f64>()?),
                    "table" => {
                        let look = map.next_value::<String>()?;
                        theme.table(match look.as_str() {
                            "lines" => TableLook::Lines,
                            "stripes" => TableLook::Stripes,
                            "grid" => TableLook::Grid,
                            "plain" => TableLook::Plain,
                            _ => return Err(M::Error::custom("a table is `lines`, `stripes`, `grid` or `plain`")),
                        })
                    }
                    _ => return Err(M::Error::custom(format!("a theme has no `{name}`"))),
                };
            }
            Ok(theme)
        }
    }

    impl<'de> Deserialize<'de> for Theme {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Theme, D::Error> {
            deserializer.deserialize_map(Fields)
        }
    }
}
