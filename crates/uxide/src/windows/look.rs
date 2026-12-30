//! Colors, light and dark.

use std::cell::OnceCell;

use windows_core::Interface;

use super::bindings::{
    Color as Native, ElementTheme, FrameworkElement, Grid, IAppWindowTitleBar3, IWindow2, Panel, SolidColorBrush,
    TitleBarTheme, Window,
};
use super::{base, did, shown};
use crate::platform::guard;
use crate::reactive::{Signal, effect, permanent_signal};
use crate::theme::{Mode, Rgb, theme, theme_mode};
use crate::view::Color;

/// The colors of roles the theme does not set: (role, light, dark). Those of WinUI, without the
/// see-through part.
const DEFAULT_COLORS: [(Color, Rgb, Rgb); 10] = [
    (Color::Text, (0x1B, 0x1B, 0x1B), (0xFF, 0xFF, 0xFF)),
    (Color::SecondaryText, (0x5D, 0x5D, 0x5D), (0xCC, 0xCC, 0xCC)),
    (Color::Background, (0xF3, 0xF3, 0xF3), (0x20, 0x20, 0x20)),
    (Color::Surface, (0xFB, 0xFB, 0xFB), (0x2B, 0x2B, 0x2B)),
    (Color::Accent, (0x00, 0x5F, 0xB8), (0x60, 0xCD, 0xFF)),
    (Color::OnAccent, (0xFF, 0xFF, 0xFF), (0x00, 0x00, 0x00)),
    (Color::Danger, (0xC4, 0x2B, 0x1C), (0xFF, 0x99, 0xA4)),
    (Color::Success, (0x0F, 0x7B, 0x0F), (0x6C, 0xCB, 0x5F)),
    (Color::Warning, (0x9D, 0x5D, 0x00), (0xFC, 0xE1, 0x00)),
    (Color::Separator, (0xE5, 0xE5, 0xE5), (0x32, 0x32, 0x32)),
];

thread_local! {
    /// Whether the app shows its dark colors.
    static DARK: OnceCell<Signal<bool>> = const { OnceCell::new() };
}

fn dark() -> Signal<bool> {
    DARK.with(|cell| *cell.get_or_init(|| permanent_signal(false)))
}

fn look_again(root: &Grid) {
    let is_dark = did(base::<FrameworkElement>(root).ActualTheme()) == ElementTheme::Dark;
    if dark().get_untracked() != is_dark {
        dark().set(is_dark);
    }
}

/// Gives the window the colors of the theme, and follows the system between light and dark.
pub(super) fn follow_theme(window: &Window, root: &Grid) {
    did(base::<FrameworkElement>(root).ActualThemeChanged(|_, _| {
        guard(|| {
            if let Some(shown) = shown() {
                look_again(&shown.root);
            }
        });
    }))
    .into_token();
    let (target, view) = (root.clone(), base::<FrameworkElement>(root));
    effect(move || {
        // WinUI's own controls follow this too.
        did(view.SetRequestedTheme(match theme_mode() {
            Mode::System => ElementTheme::Default,
            Mode::Light => ElementTheme::Light,
            Mode::Dark => ElementTheme::Dark,
        }));
        look_again(&target);
    });
    let window = window.clone();
    effect(move || {
        let theme = if dark().get() { TitleBarTheme::Dark } else { TitleBarTheme::Light };
        let bar = did(did(base::<IWindow2>(&window).AppWindow()).TitleBar());
        // Since version 1.7 of the Windows App SDK. Before, the bar is always light.
        if let Ok(bar) = bar.cast::<IAppWindowTitleBar3>() {
            did(bar.SetPreferredTheme(theme));
        }
    });
    let target: Panel = base(root);
    effect(move || did(target.SetBackground(&brush(Color::Background))));
}

/// Paints with a color. Reads the theme and the appearance, so an effect that calls it follows
/// both.
pub(super) fn brush(color: Color) -> SolidColorBrush {
    let (color, alpha) = color.parts();
    let (is_dark, theme) = (dark().get(), theme());
    let pick = |(light, in_dark): (Rgb, Rgb)| if is_dark { in_dark } else { light };
    let (r, g, b) = match (theme.colors_of(color), color) {
        (Some(both), _) => pick(both),
        (None, Color::Rgb(red, green, blue)) => (red, green, blue),
        (None, role) => {
            // A custom color missing from the theme falls back to the text color.
            let role = if matches!(role, Color::Custom(_)) { Color::Text } else { role };
            let known = DEFAULT_COLORS.iter().find(|(known, ..)| *known == role);
            known.map_or((0, 0, 0), |(_, light, dark)| pick((*light, *dark)))
        }
    };
    let (in_light, in_dark) = theme.alphas_of(color);
    let a = (alpha * if is_dark { in_dark } else { in_light } * 255.0).round() as u8;
    did(SolidColorBrush::CreateInstanceWithColor(Native { a, r, g, b }))
}
