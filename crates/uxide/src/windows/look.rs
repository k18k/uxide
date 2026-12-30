//! Colors, light and dark.

use std::cell::OnceCell;

use windows_core::Interface;

use super::bindings::{
    Brush, Color as Native, Control, ElementTheme, FrameworkElement, GradientBrush, GradientStop, Grid,
    IAppWindowTitleBar3, IMap, IWindow2, LinearGradientBrush, Panel, Point, RadialGradientBrush, SolidColorBrush,
    Thickness, TitleBarTheme, Window,
};
use super::{base, did, shown};
use crate::gradient::Fill;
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
pub(crate) fn follow_theme(window: &Window, root: &Grid) {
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

/// A color as WinUI has it. Reads the theme and the appearance, so an effect that calls it follows
/// both.
pub(crate) fn color(color: Color) -> Native {
    let (color, alpha) = color.parts();
    faded(color, alpha)
}

/// Some of a color that is not see-through itself.
fn faded(color: Color, alpha: f64) -> Native {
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
    Native { a, r, g, b }
}

/// Between two colors.
pub(crate) fn between(from: Native, to: Native, part: f64) -> Native {
    let mix = |from: u8, to: u8| (f64::from(from) + (f64::from(to) - f64::from(from)) * part).round() as u8;
    Native { a: mix(from.a, to.a), r: mix(from.r, to.r), g: mix(from.g, to.g), b: mix(from.b, to.b) }
}

pub(crate) fn solid(color: Native) -> SolidColorBrush {
    did(SolidColorBrush::CreateInstanceWithColor(color))
}

/// Paints nothing, and still feels the pointer.
pub(crate) fn nothing() -> SolidColorBrush {
    solid(Native { a: 0, r: 0, g: 0, b: 0 })
}

/// What makes the app behind a sheet darker.
pub(crate) fn shade() -> SolidColorBrush {
    solid(Native { a: 0x66, r: 0, g: 0, b: 0 })
}

/// Paints with a color. Reads the theme and the appearance.
pub(crate) fn brush(role: Color) -> SolidColorBrush {
    solid(color(role))
}

/// Paints with a color or a gradient. Reads the theme and the appearance.
pub(crate) fn fill(fill: &Fill, opacity: f64) -> Brush {
    let gradient = match fill {
        Fill::Color(color) => return base(&brush(color.alpha(opacity))),
        Fill::Gradient(gradient) => gradient,
    };
    let stops = gradient.stops().into_iter().map(|(at, color, alpha)| {
        let stop = did(GradientStop::new());
        did(stop.SetColor(faded(color, alpha * opacity)));
        did(stop.SetOffset(at));
        stop
    });
    match gradient.ends() {
        Some((from, to)) => {
            let native = did(LinearGradientBrush::new());
            let point = |(x, y): (f64, f64)| Point { x: x as f32, y: y as f32 };
            did(native.SetStartPoint(point(from)));
            did(native.SetEndPoint(point(to)));
            let all = did(base::<GradientBrush>(&native).GradientStops());
            stops.for_each(|stop| did(all.Append(&stop)));
            base(&native)
        }
        None => {
            // Its middle and its size are those of the shape unless said otherwise.
            let native = did(RadialGradientBrush::new());
            let all = did(native.GradientStops());
            stops.for_each(|stop| did(all.Append(&stop)));
            base(&native)
        }
    }
}

/// What the look of a control is made of, by its names.
type Resources = IMap<windows_core::IInspectable, windows_core::IInspectable>;

/// Gives a control another value for something that its look is made of.
fn set(resources: &Resources, name: &str, value: &windows_core::IInspectable) {
    did(resources.Insert(&super::text_of(name), value));
}

/// A brush in the look of a control, in a color of the theme. WinUI reads the names once, so the
/// brush stays the same and its color changes.
fn paint(resources: &Resources, names: &'static [&'static str], role: Color, alpha: f64) {
    let brush = nothing();
    names.iter().for_each(|name| set(resources, name, &base(&brush)));
    effect(move || did(brush.SetColor(color(role.alpha(alpha)))));
}

/// The accent color of the theme in a switch that is on.
pub(crate) fn color_switch(native: &Control) {
    let resources = base(&did(base::<FrameworkElement>(native).Resources()));
    paint(
        &resources,
        &[
            "ToggleSwitchFillOn",
            "ToggleSwitchStrokeOn",
            "ToggleSwitchStrokeOnPointerOver",
            "ToggleSwitchStrokeOnPressed",
        ],
        Color::Accent,
        1.0,
    );
    paint(&resources, &["ToggleSwitchFillOnPointerOver"], Color::Accent, 0.9);
    paint(&resources, &["ToggleSwitchFillOnPressed"], Color::Accent, 0.8);
    paint(
        &resources,
        &["ToggleSwitchKnobFillOn", "ToggleSwitchKnobFillOnPointerOver", "ToggleSwitchKnobFillOnPressed"],
        Color::OnAccent,
        1.0,
    );
}

/// The colors of the theme in a field. One that is `bare` has nothing around its text, whatever
/// the pointer does.
pub(crate) fn color_field(native: &FrameworkElement, bare: bool) {
    let resources = base(&did(native.Resources()));
    paint(
        &resources,
        &["TextControlForeground", "TextControlForegroundPointerOver", "TextControlForegroundFocused"],
        Color::Text,
        1.0,
    );
    if bare {
        let brush = base(&nothing());
        for name in
            ["TextControlBackgroundPointerOver", "TextControlBackgroundFocused", "TextControlBackgroundDisabled"]
        {
            set(&resources, name, &brush);
        }
        let none = base(&windows_reference::IReference::from(Thickness::default()));
        set(&resources, "TextControlBorderThemeThicknessFocused", &none);
    } else {
        paint(&resources, &["TextControlBorderBrushFocused"], Color::Accent, 1.0);
    }
}

/// The accent color of the theme in a slider.
pub(crate) fn color_slider(native: &Control) {
    let resources = base(&did(base::<FrameworkElement>(native).Resources()));
    paint(&resources, &["SliderTrackValueFill", "SliderThumbBackground"], Color::Accent, 1.0);
    paint(&resources, &["SliderTrackValueFillPointerOver", "SliderThumbBackgroundPointerOver"], Color::Accent, 0.9);
    paint(&resources, &["SliderTrackValueFillPressed", "SliderThumbBackgroundPressed"], Color::Accent, 0.8);
}

/// The accent color of the theme in a mark, a dot or a button that is chosen.
pub(crate) fn color_choice(native: &Control) {
    let resources = base(&did(base::<FrameworkElement>(native).Resources()));
    paint(
        &resources,
        &[
            "CheckBoxCheckBackgroundFillChecked",
            "CheckBoxCheckBackgroundStrokeChecked",
            "CheckBoxCheckBackgroundStrokeCheckedPointerOver",
            "RadioButtonOuterEllipseCheckedFill",
            "RadioButtonOuterEllipseCheckedStroke",
            "RadioButtonOuterEllipseCheckedStrokePointerOver",
            "ToggleButtonBackgroundChecked",
        ],
        Color::Accent,
        1.0,
    );
    paint(
        &resources,
        &[
            "CheckBoxCheckBackgroundFillCheckedPointerOver",
            "RadioButtonOuterEllipseCheckedFillPointerOver",
            "ToggleButtonBackgroundCheckedPointerOver",
        ],
        Color::Accent,
        0.9,
    );
    paint(
        &resources,
        &[
            "CheckBoxCheckBackgroundFillCheckedPressed",
            "RadioButtonOuterEllipseCheckedFillPressed",
            "ToggleButtonBackgroundCheckedPressed",
        ],
        Color::Accent,
        0.8,
    );
    paint(
        &resources,
        &[
            "CheckBoxCheckGlyphForegroundChecked",
            "CheckBoxCheckGlyphForegroundCheckedPointerOver",
            "CheckBoxCheckGlyphForegroundCheckedPressed",
            "RadioButtonCheckGlyphFill",
            "RadioButtonCheckGlyphFillPointerOver",
            "RadioButtonCheckGlyphFillPressed",
            "ToggleButtonForegroundChecked",
            "ToggleButtonForegroundCheckedPointerOver",
            "ToggleButtonForegroundCheckedPressed",
        ],
        Color::OnAccent,
        1.0,
    );
}
