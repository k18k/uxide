//! The app's look in one place: colors for light and dark appearance, the
//! font, and which appearance to use.
//!
//! ```
//! use uxide::prelude::*;
//!
//! set_theme(
//!     Theme::new()
//!         .color(Color::Accent, 0x1F5FBF, 0x7FB0FF)
//!         .color(Color::Background, 0xFAF8F4, 0x121212)
//!         .custom("ink", 0x14213D, 0xE8ECF4)
//!         .font("Atkinson Hyperlegible Next"),
//! );
//! set_theme_mode(Mode::Dark);
//! ```
//!
//! Elements name colors by role (`Color::Accent`, `Color::Custom("ink")`), so
//! changing the theme, or switching between light and dark, restyles the
//! whole app. A role the theme does not set uses the platform's own color.

use std::cell::OnceCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::reactive::{Signal, permanent_signal};
use crate::view::Color;

/// Which appearance the app uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    /// Follow the device's setting.
    #[default]
    System,
    Light,
    Dark,
}

/// A fixed color as red, green and blue.
pub type Rgb = (u8, u8, u8);

fn rgb(hex: u32) -> Rgb {
    ((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// Colors and font for the whole app. Build one with [`Theme::new`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Theme {
    /// Role -> (light, dark).
    colors: HashMap<Color, (Rgb, Rgb)>,
    /// How much of a color there is, where that is less than all of it.
    alphas: HashMap<Color, (u8, u8)>,
    /// The font family for all text; the platform's font when `None`.
    font: Option<String>,
}

impl Theme {
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets a role's color for light and for dark appearance, as hex numbers
    /// like `0x1F5FBF`.
    pub fn color(mut self, role: Color, light: u32, dark: u32) -> Self {
        self.colors.insert(role, (rgb(light), rgb(dark)));
        self.alphas.remove(&role);
        self
    }

    /// Adds a color of your own, used as `Color::Custom("name")`.
    pub fn custom(self, name: &'static str, light: u32, dark: u32) -> Self {
        self.color(Color::Custom(name), light, dark)
    }

    /// Adds a see-through color of your own. Each hex number is followed by how
    /// much of the color there is, from 0 to 1:
    /// `custom_alpha("scrim", 0x000000, 0.4, 0x000000, 0.6)`.
    pub fn custom_alpha(self, name: &'static str, light: u32, light_alpha: f64, dark: u32, dark_alpha: f64) -> Self {
        let mut theme = self.custom(name, light, dark);
        let part = |alpha: f64| (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
        theme.alphas.insert(Color::Custom(name), (part(light_alpha), part(dark_alpha)));
        theme
    }

    /// Sets the font family for all text. The font's files are listed in
    /// `uxide.toml`.
    pub fn font(mut self, family: impl Into<String>) -> Self {
        self.font = Some(family.into());
        self
    }

    /// The themed (light, dark) colors of a role, if the theme sets it.
    pub fn colors_of(&self, role: Color) -> Option<(Rgb, Rgb)> {
        self.colors.get(&role).copied()
    }

    /// How much of a role's color there is in light and in dark appearance,
    /// from 0 to 1.
    pub fn alphas_of(&self, role: Color) -> (f64, f64) {
        let (light, dark) = self.alphas.get(&role).copied().unwrap_or((255, 255));
        (f64::from(light) / 255.0, f64::from(dark) / 255.0)
    }

    /// Every color the theme sets, for backends that publish them at once.
    pub fn all_colors(&self) -> impl Iterator<Item = (Color, Rgb, Rgb)> + '_ {
        self.colors.iter().map(|(role, (light, dark))| (*role, *light, *dark))
    }

    pub fn font_family(&self) -> Option<&str> {
        self.font.as_deref()
    }
}

thread_local! {
    static THEME: OnceCell<Signal<Rc<Theme>>> = const { OnceCell::new() };
    static MODE: OnceCell<Signal<Mode>> = const { OnceCell::new() };
}

fn theme_signal() -> Signal<Rc<Theme>> {
    THEME.with(|cell| *cell.get_or_init(|| permanent_signal(Rc::new(Theme::default()))))
}

fn mode_signal() -> Signal<Mode> {
    MODE.with(|cell| *cell.get_or_init(|| permanent_signal(Mode::System)))
}

/// Replaces the app's theme. Everything on screen restyles itself.
pub fn set_theme(theme: Theme) {
    theme_signal().set(Rc::new(theme));
}

/// The current theme. Inside an effect, this subscribes to theme changes.
pub fn theme() -> Rc<Theme> {
    theme_signal().get()
}

/// Chooses light, dark, or the device's setting.
pub fn set_theme_mode(mode: Mode) {
    mode_signal().set(mode);
}

/// The chosen appearance. Inside an effect or a reactive property, this
/// subscribes to changes.
pub fn theme_mode() -> Mode {
    mode_signal().get()
}
