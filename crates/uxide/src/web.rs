//! Web backend: creates one DOM element per element, once.
//!
//! | Element      | DOM                                         |
//! |--------------|---------------------------------------------|
//! | `View`       | `<div>` laid out as a flex column           |
//! | `Row`        | `<div>` laid out as a flex row             |
//! | `ScrollView` | scrolling `<div>`                           |
//! | `Text`       | `<div>` with text                           |
//! | `Button`     | `<button>`                                  |
//! | `TextInput`  | `<input>`                                   |
//! | `Image`      | `<img>`                                     |
//! | `Switch`     | `<input type="checkbox">`                   |
//! | `Spinner`    | animated `<div>`                            |
//! | `List`       | scrolling `<div>` with a pool of reused rows|
//! | `Tabs`       | a bar of buttons under the tab's screen     |
//! | `Stack`      | a title bar with a back button              |
//!
//! As on the other platforms, a property that depends on signals gets an
//! effect that sets that one DOM property; nothing is re-rendered or diffed.
//!
//! The list keeps only as many rows as fit on screen (plus a few spare) and
//! reuses them while scrolling by changing the index each one shows, so its
//! cost does not grow with the number of items.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::prelude::JsValue;
use web_sys::{
    Document, Element, Event, EventTarget, HtmlDialogElement, HtmlElement, HtmlInputElement, HtmlTextAreaElement,
    ResizeObserver, XmlHttpRequest, XmlHttpRequestResponseType,
};

use crate::canvas::{Mark, Point, Shape, Size};
use crate::gradient::{Fill, Gradient};
use crate::handles::ScrollTo;
use crate::header::Header;
use crate::icon::Segment;
use crate::language::{self, language, right_to_left, words};
use crate::late;

/// What an element becomes, and the app's root.
pub(crate) type Built = HtmlElement;
pub(crate) type BuiltRoot = HtmlElement;

use crate::module::{Cancel, NativeCall};
use crate::platform::{BuildScreen, Confirmed, Dialog, HttpDone, Platform, Request, Response, set_platform};
use crate::reactive::{Scope, Signal, effect, hot, on_cleanup, signal};
use crate::router::{self, Place};
use crate::theme::{Mode, Rgb, theme, theme_mode};
use crate::view::{
    Align, Appear, Color, ContentType, Drag, Edges, Frame, Justify, Keyboard, KeyedRows, List, Native, Node, Pinch,
    Prop, Refresh, ReturnKey, Scrolling, Separators, TextInput, moved_index,
};
use crate::window::{
    AppState, set_app_state, set_keyboard_visible, set_reduced_motion, set_text_scale, set_window_size, wide,
};

// For custom native elements and the code `#[uxide::main]` generates.
pub use wasm_bindgen;
pub use web_sys;

/// Creates the DOM element of a custom element on the web.
pub type NativeView = Rc<dyn Fn(&Document) -> Element>;

impl Native {
    /// Sets what this element is on the web: a function that creates its
    /// DOM element. It runs once, when the element is placed on the page.
    pub fn web(mut self, build: impl Fn(&Document) -> Element + 'static) -> Self {
        self.web = Some(Rc::new(build));
        self
    }
}

const STYLE: &str = "
html, body { margin: 0; height: 100%; }
body { background: var(--background); color: var(--text);
  font: 1.0625rem/1.3 var(--uxide-font, -apple-system, system-ui, 'Segoe UI', Roboto, sans-serif); }
.uxide-app { position: relative; height: 100vh; height: 100dvh;
  max-width: var(--uxide-max-width, none); margin: 0 auto;
  display: flex; flex-direction: column; overflow: hidden; }
.uxide-col { display: flex; flex-direction: column; min-height: 0; box-sizing: border-box; }
.uxide-row { display: flex; flex-direction: row; box-sizing: border-box; }
/* Content keeps its natural size: a column that is too tall scrolls or
   overflows instead of squeezing its children. */
.uxide-col > *, .uxide-col > .uxide-region > *, .uxide-col > .uxide-region > .uxide-region > *,
.uxide-col > .uxide-region > .uxide-region > .uxide-region > * { flex-shrink: 0; }
.uxide-row > *, .uxide-row > .uxide-region > *, .uxide-row > .uxide-region > .uxide-region > *,
.uxide-row > .uxide-region > .uxide-region > .uxide-region > * { min-width: 0; }
/* Scrolling parts take the height that is left, and so does every column
   around them; columns of plain content keep their natural height. */
.uxide-fill, .uxide-col:has(.uxide-fill), .uxide-row:has(.uxide-fill) { flex: 1 1 0; min-height: 0; }
/* What grows is at least as high as its content, unless something in it
   scrolls, and the columns around it make room for it. `auto` would be 0 for
   one with round corners, which cut off what is in them. */
.uxide-grows:not(.uxide-fill):not(:has(.uxide-fill)),
.uxide-col:has(> .uxide-grows, > .uxide-region > .uxide-grows, > .uxide-region > .uxide-region > .uxide-grows,
  > .uxide-col > .uxide-grows, > .uxide-col > .uxide-region > .uxide-grows,
  > .uxide-region > .uxide-col > .uxide-grows):not(.uxide-fill):not(:has(.uxide-fill)) { min-height: min-content; }
.uxide-col:has(> .uxide-grows, > .uxide-region > .uxide-grows, > .uxide-region > .uxide-region > .uxide-grows,
  > .uxide-col > .uxide-grows, > .uxide-col > .uxide-region > .uxide-grows,
  > .uxide-region > .uxide-col > .uxide-grows) { flex: 1 1 0; }
/* A size that is given wins over filling and growing. */
:is(.uxide-row, .uxide-row > .uxide-region, .uxide-row > .uxide-region > .uxide-region) > .uxide-wide-fixed,
:is(.uxide-col, .uxide-col > .uxide-region, .uxide-col > .uxide-region > .uxide-region) > .uxide-high-fixed {
  flex: 0 0 auto !important; }
/* A text gives way in a row the more, the longer it is, but not within a word. */
:is(.uxide-row, .uxide-row > .uxide-region, .uxide-row > .uxide-region > .uxide-region) > .uxide-text {
  min-width: auto; max-width: 100%; overflow-wrap: break-word; flex-shrink: var(--uxide-length, 1); }
.uxide-scroll { overflow-y: auto; }
.uxide-region { display: contents; }
/* Layers share one cell; only what can be tapped or scrolled takes touches. */
.uxide-layers { display: grid; grid-template: minmax(0, 1fr) / minmax(0, 1fr); box-sizing: border-box; }
.uxide-layers > *, .uxide-layers > .uxide-region > * { grid-area: 1 / 1; min-width: 0; min-height: 0;
  position: relative; z-index: 0; }
.uxide-layers:has(.uxide-fill) { flex: 1 1 0; min-height: 0; }
.uxide-layers * { pointer-events: auto; }
.uxide-layers .uxide-col, .uxide-layers .uxide-row, .uxide-layers .uxide-text,
.uxide-layers .uxide-image, .uxide-layers .uxide-icon { pointer-events: none; }
.uxide-layers .uxide-tappable, .uxide-layers .uxide-scroll { pointer-events: auto; }
@keyframes uxide-fade { from { opacity: 0; } }
@keyframes uxide-rise { from { opacity: 0; translate: 0 16px; } }
@keyframes uxide-grow { from { opacity: 0; scale: 0.9; } }
@media (prefers-reduced-motion: reduce) {
  .uxide-app * { transition-duration: 0s !important; }
  .uxide-app *:not(.uxide-spinner) { animation-duration: 0s !important; }
}
.uxide-text { white-space: pre-wrap; overflow-wrap: anywhere; }
.uxide-link { color: inherit; text-decoration: none; cursor: pointer; pointer-events: auto; border-radius: 3px;
  -webkit-tap-highlight-color: transparent; }
.uxide-link:active { opacity: 0.55; }
.uxide-button { font: inherit; color: var(--accent); background: none; border: 0;
  padding: 12px; cursor: pointer; }
.uxide-button:disabled { opacity: 0.35; cursor: default; }
.uxide-input { font: inherit; color: var(--text); background: var(--background);
  border: 1px solid var(--separator); border-radius: 8px; padding: 10px; box-sizing: border-box;
  /* Its name above it, and what is wrong below it, come into view with it. */
  scroll-margin: 2.2em 0; }
textarea.uxide-input { resize: none; field-sizing: content; min-height: 4.2em; }
.uxide-input.uxide-bare { background: none; border: 0; border-radius: 0; padding: 0; outline: none; min-height: 0; }
.uxide-switch { appearance: none; -webkit-appearance: none; margin: 0; width: 51px; height: 31px;
  flex: 0 0 auto; border-radius: 16px; background: var(--separator); position: relative; cursor: pointer;
  transition: background 0.2s; }
.uxide-switch::after { content: ''; position: absolute; top: 2px; left: 2px; width: 27px; height: 27px;
  border-radius: 50%; background: #fff; box-shadow: 0 1px 3px rgb(0 0 0 / 0.3); transition: transform 0.2s; }
.uxide-switch:checked { background: var(--success); }
.uxide-switch:checked::after { transform: translateX(20px); }
.uxide-image { object-fit: cover; background: var(--surface); display: block; max-width: 100%; }
.uxide-icon { display: block; flex: 0 0 auto; }
.uxide-held { -webkit-touch-callout: none; user-select: none; -webkit-user-select: none; }
.uxide-wheel-holder { height: 0; align-self: center; z-index: 1; }
.uxide-wheel { transition: margin-top .15s, opacity .15s; }
.uxide-swiped { position: relative; overflow: hidden; touch-action: pan-y; }
.uxide-swiping { background: var(--danger); }
.uxide-swiping > :first-child { position: relative; z-index: 1; background: var(--background);
  box-shadow: 0 0 0 16px var(--background); }
.uxide-swiping > .uxide-swipe { opacity: 1; }
.uxide-lifted { position: fixed; top: 0; left: 0; margin: 0; box-sizing: border-box; z-index: 10; pointer-events: none;
  background: var(--background); box-shadow: 0 4px 16px rgb(0 0 0 / 0.25); }
.uxide-ghost { position: absolute; margin: 0; pointer-events: none; }
.uxide-swipe { position: absolute; inset-block: 0; inset-inline-end: 0; padding: 0 16px; border: 0; font: inherit;
  color: #fff; background: var(--danger); opacity: 0; }
.uxide-swipe:focus-visible { opacity: 1; }
@media (hover: hover) { .uxide-swiped:hover > .uxide-swipe { opacity: 1; } }
@media (hover: none) { .uxide-swipe { pointer-events: none; } }
.uxide-canvas { overflow: hidden; user-select: none; -webkit-user-select: none; -webkit-touch-callout: none; }
.uxide-canvas svg { display: block; width: 100%; height: 100%; }
.uxide-spinner { width: 20px; height: 20px; border-radius: 50%; align-self: center; flex: 0 0 auto;
  border: 3px solid var(--separator); border-top-color: var(--accent);
  animation: uxide-spin 0.9s linear infinite; }
@keyframes uxide-spin { to { transform: rotate(360deg); } }
@keyframes uxide-turn { to { rotate: 360deg; } }
@keyframes uxide-pulse { 50% { opacity: 0.35; } }
.uxide-list-row { padding: var(--uxide-row-space, 12px 16px); position: relative; }
.uxide-list-row::after { content: ''; display: var(--uxide-line, block); position: absolute; bottom: 0;
  inset-inline: var(--uxide-line-start, 0) 0; height: 1px; background: var(--separator); pointer-events: none; }
.uxide-tappable { cursor: pointer; user-select: none; -webkit-tap-highlight-color: transparent; }
.uxide-tappable:active { opacity: 0.55; }
.uxide-tappable[aria-disabled='true'] { cursor: default; }
.uxide-text.uxide-selectable { user-select: text; -webkit-user-select: text; cursor: text; pointer-events: auto; }
.uxide-stack { position: relative; }
.uxide-cover { position: absolute; inset: 0; z-index: 30; background: var(--background); }
.uxide-over { z-index: 31; }
.uxide-screen { position: absolute; inset: 0; background: var(--background); }
.uxide-bar { display: grid; align-items: center; height: 48px; flex: 0 0 auto; padding: 0 4px; font-weight: 600;
  grid-template-columns: minmax(max-content, 1fr) minmax(0, auto) minmax(max-content, 1fr);
  border-bottom: 1px solid var(--separator); }
.uxide-title { min-width: 0; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; padding: 0 12px; grid-column: 2; }
.uxide-actions.uxide-first { grid-column: 1; justify-self: start; align-items: center; }
.uxide-actions { grid-column: 3; justify-self: end; display: flex; }
.uxide-actions .uxide-button { display: flex; padding: 10px 12px; }
.uxide-tabbar { display: flex; flex: 0 0 auto; border-top: 1px solid var(--separator); }
.uxide-tab { flex: 1; font: inherit; font-size: .75rem; padding: 8px 4px 10px; background: none; border: 0;
  color: var(--secondary); cursor: pointer; display: flex; flex-direction: column; align-items: center; gap: 3px; }
.uxide-tab[aria-selected='true'] { color: var(--accent); font-weight: 600; }
.uxide-tab-icon { position: relative; height: 24px; }
.uxide-badge { position: absolute; top: -4px; left: 14px; min-width: 16px; height: 16px; padding: 0 4px;
  box-sizing: border-box; border-radius: 8px; background: var(--danger); color: #fff;
  font-size: .6875rem; font-weight: 600; line-height: 1rem; }
.uxide-badge:empty { display: none; }
.uxide-scrim { position: absolute; inset: 0; background: rgb(0 0 0 / 0.4); display: flex;
  flex-direction: column; justify-content: flex-end; z-index: 10; }
/* A sheet is as tall as its content, so what scrolls in it starts from its own
   height and shrinks, instead of sharing out a height that is not there. */
:is(.uxide-sheet, .uxide-sheet :not(.uxide-row)) > :is(.uxide-fill, .uxide-col:has(.uxide-fill),
  .uxide-row:has(.uxide-fill), .uxide-layers:has(.uxide-fill)) { flex-basis: auto; }
/* The screens of a stack give a sheet its height, all in the same place. */
.uxide-sheet .uxide-stack { display: grid; grid-template: minmax(0, 1fr) / minmax(0, 1fr); }
.uxide-sheet .uxide-stack > .uxide-screen { position: relative; grid-area: 1 / 1; }
.uxide-sheet { background: var(--background); border-radius: 16px 16px 0 0; max-height: 85%;
  display: flex; flex-direction: column; overflow-y: auto; padding-top: 8px; }
/* Where there is room (`uxide::wide`), tabs move to the side and a sheet
   becomes a panel in the middle. */
.uxide-wide .uxide-tabs { flex-direction: row; }
.uxide-wide .uxide-tabs > * { min-width: 0; }
.uxide-wide .uxide-tabbar { order: -1; flex-direction: column; gap: 2px; width: 220px; padding: 12px;
  box-sizing: border-box; overflow-y: auto; border-top: 0; border-right: 1px solid var(--separator); }
.uxide-wide .uxide-tab { flex: 0 0 auto; flex-direction: row; gap: 12px; padding: 10px 12px; font-size: .9375rem;
  text-align: start; border-radius: 8px; }
.uxide-wide .uxide-tab[aria-selected='true'] { background: var(--surface); }
/* Beside a label there is no room over the icon: the badge goes to the end. */
.uxide-wide .uxide-tab { position: relative; }
.uxide-wide .uxide-tab-icon { position: static; }
.uxide-wide .uxide-badge { top: calc(50% - 8px); left: auto; right: 12px; }
.uxide-wide .uxide-tab:has(.uxide-badge:not(:empty)) { padding-right: 52px; }
.uxide-wide .uxide-scrim { justify-content: center; align-items: center; }
.uxide-wide .uxide-sheet { width: 560px; max-width: 90%; border-radius: 16px;
  border: 1px solid var(--separator); }
.uxide-missing { color: var(--danger); }
.uxide-dialog { background: var(--background); color: var(--text); border: 1px solid var(--separator);
  border-radius: 14px; padding: 20px; width: 320px; max-width: 85%; box-sizing: border-box; }
.uxide-dialog::backdrop { background: rgb(0 0 0 / 0.4); }
.uxide-dialog h2 { font-size: 1.0625rem; margin: 0; }
.uxide-dialog p { font-size: .9375rem; margin: 8px 0 0; white-space: pre-wrap; }
.uxide-dialog form { display: flex; justify-content: flex-end; gap: 8px; margin: 16px -8px -8px 0; }
.uxide-destructive { color: var(--danger); font-weight: 600; }
";

/// The platform's own colors, used for roles the theme does not set.
const DEFAULT_COLORS: [(Color, &str, &str); 10] = [
    (Color::Text, "#000000", "#ffffff"),
    (Color::SecondaryText, "#6b6b70", "#98989f"),
    (Color::Background, "#ffffff", "#000000"),
    (Color::Surface, "#f2f2f7", "#1c1c1e"),
    (Color::Accent, "#007aff", "#0a84ff"),
    (Color::OnAccent, "#ffffff", "#ffffff"),
    (Color::Danger, "#ff3b30", "#ff453a"),
    (Color::Success, "#34c759", "#30d158"),
    (Color::Warning, "#ff9500", "#ff9f0a"),
    (Color::Separator, "#d1d1d6", "#38383a"),
];

/// The CSS variable that holds a role's color.
fn variable(color: Color) -> String {
    match color {
        Color::Text => "--text".into(),
        Color::SecondaryText => "--secondary".into(),
        Color::Background => "--background".into(),
        Color::Surface => "--surface".into(),
        Color::Accent => "--accent".into(),
        Color::OnAccent => "--on-accent".into(),
        Color::Danger => "--danger".into(),
        Color::Success => "--success".into(),
        Color::Warning => "--warning".into(),
        Color::Separator => "--separator".into(),
        Color::Custom(name) => format!("--custom-{}", name.replace(|c: char| !c.is_ascii_alphanumeric(), "-")),
        Color::Rgb(..) | Color::Clear | Color::Translucent(_) => String::new(),
    }
}

fn hex((red, green, blue): Rgb, alpha: f64) -> String {
    let alpha = if alpha < 1.0 { format!("{:02x}", (alpha * 255.0).round() as u8) } else { String::new() };
    format!("#{red:02x}{green:02x}{blue:02x}{alpha}")
}

/// The stylesheet that publishes the theme: one variable per color role, in
/// a light and a dark set, and the font. Switching the theme or the
/// appearance only rewrites this sheet; no element is touched.
fn theme_css() -> String {
    let theme = theme();
    let (mut light, mut dark) = (String::new(), String::new());
    for (role, default_light, default_dark) in DEFAULT_COLORS {
        let (in_light, in_dark) =
            theme.colors_of(role).map_or((default_light.to_string(), default_dark.to_string()), |(light, dark)| {
                (hex(light, 1.0), hex(dark, 1.0))
            });
        light.push_str(&format!("{}: {in_light}; ", variable(role)));
        dark.push_str(&format!("{}: {in_dark}; ", variable(role)));
    }
    for (role, in_light, in_dark) in theme.all_colors().filter(|(role, ..)| matches!(role, Color::Custom(_))) {
        let (light_alpha, dark_alpha) = theme.alphas_of(role);
        light.push_str(&format!("{}: {}; ", variable(role), hex(in_light, light_alpha)));
        dark.push_str(&format!("{}: {}; ", variable(role), hex(in_dark, dark_alpha)));
    }
    if let Some(family) = theme.font_family() {
        light.push_str(&format!("--uxide-font: '{}', system-ui, sans-serif; ", family.replace('\'', "")));
    }
    match theme_mode() {
        Mode::Light => format!(":root {{ color-scheme: light; {light}}}"),
        Mode::Dark => format!(":root {{ color-scheme: dark; {light}{dark}}}"),
        Mode::System => format!(
            ":root {{ color-scheme: light dark; {light}}}\n@media (prefers-color-scheme: dark) {{ :root {{ {dark}}} }}"
        ),
    }
}

thread_local! {
    static HISTORY: RefCell<Option<History>> = const { RefCell::new(None) };
    /// The stack of screens the user is looking at.
    static ACTIVE_STACK: RefCell<Option<Rc<StackState>>> = const { RefCell::new(None) };
    /// The element the whole app lives in; sheets are added to it.
    static APP: RefCell<Option<HtmlElement>> = const { RefCell::new(None) };
    /// Open sheets with the scopes that own their signals; topmost last.
    static SHEETS: RefCell<Vec<(u64, HtmlElement, Scope)>> = const { RefCell::new(Vec::new()) };
    /// The screens over everything, by their id.
    static COVERS: RefCell<Vec<(u64, HtmlElement, Scope)>> = const { RefCell::new(Vec::new()) };
    /// The signals and effects of the screens created at launch.
    static APP_SCOPE: RefCell<Option<Scope>> = const { RefCell::new(None) };
}

fn document() -> Document {
    web_sys::window().and_then(|window| window.document()).expect("the app runs in a page")
}

/// Creates `<tag class="class">`.
fn element(tag: &str, class: &str) -> HtmlElement {
    let element: HtmlElement = document().create_element(tag).expect("a valid tag name").unchecked_into();
    element.set_class_name(class);
    element
}

fn style(element: &HtmlElement, property: &str, value: &str) {
    let _ = element.style().set_property(property, value);
}

fn pixels(value: f64) -> String {
    format!("{value}px")
}

/// The usual size of texts in a browser, which people can change.
const ROOT_SIZE: f64 = 16.0;

/// A length that grows with the size people set for texts, up to `max` times.
fn text_length(points: f64, max: Option<f64>) -> String {
    let length = format!("{}rem", points / ROOT_SIZE);
    max.map_or(length.clone(), |max| format!("min({length}, {}px)", points * max))
}

fn css_color(color: Color) -> String {
    let (color, alpha) = color.parts();
    let css = match color {
        Color::Rgb(red, green, blue) => format!("rgb({red} {green} {blue})"),
        // A custom color missing from the theme falls back to the text color.
        Color::Custom(_) => format!("var({}, var(--text))", variable(color)),
        role => format!("var({})", variable(role)),
    };
    match alpha {
        1.0 => css,
        0.0 => "transparent".into(),
        // Works for variables too, and so follows the theme.
        alpha => format!("color-mix(in srgb, {css} {:.1}%, transparent)", alpha * 100.0),
    }
}

/// An inline SVG drawing of path data on the 24x24 grid, in the current color.
fn icon_svg(path: &str, size: f64, stroke: f64) -> String {
    let path = path.replace(['"', '<', '>', '&'], "");
    format!(
        "<svg class=\"uxide-icon\" width=\"{size}\" height=\"{size}\" viewBox=\"0 0 24 24\" fill=\"none\" \
         stroke=\"currentColor\" stroke-width=\"{stroke}\" stroke-linecap=\"round\" stroke-linejoin=\"round\" \
         aria-hidden=\"true\"><path d=\"{path}\"/></svg>"
    )
}

/// Some of a color that is not see-through itself.
fn faded(color: Color, alpha: f64) -> String {
    // Not `alpha(0.0)`: that forgets which color it was.
    if alpha <= 0.0 { "transparent".into() } else { css_color(color.alpha(alpha)) }
}

fn css_gradient(gradient: &Gradient) -> String {
    let direction = match gradient.ends() {
        None => "radial-gradient(farthest-side",
        Some(((_, _), (0.0, _))) => "linear-gradient(to bottom",
        Some(((_, y), (_, end))) if y == end => "linear-gradient(to right",
        Some(((_, 0.0), _)) => "linear-gradient(to bottom right",
        Some(_) => "linear-gradient(to top right",
    };
    let stops =
        gradient.stops().into_iter().map(|(at, color, alpha)| format!(", {} {}%", faded(color, alpha), at * 100.0));
    format!("{direction}{})", stops.collect::<String>())
}

/// A gradient over the area of the shape that uses it.
fn svg_gradient(gradient: &Gradient, id: &str) -> Element {
    let created = match gradient.ends() {
        Some((from, to)) => {
            let created = svg_element("linearGradient");
            for (name, value) in [("x1", from.0), ("y1", from.1), ("x2", to.0), ("y2", to.1)] {
                let _ = created.set_attribute(name, &value.to_string());
            }
            created
        }
        // From the middle to the sides, unless told otherwise.
        None => svg_element("radialGradient"),
    };
    let _ = created.set_attribute("id", id);
    for (at, color, alpha) in gradient.stops() {
        let stop = svg_element("stop");
        let _ = stop.set_attribute("offset", &at.to_string());
        // SVG goes by way of the color, so it has to know it at 0 too.
        let _ = stop.set_attribute("style", &format!("stop-color:{};stop-opacity:{alpha}", css_color(color)));
        let _ = created.append_child(&stop);
    }
    created
}

/// Creates an element of a drawing.
fn svg_element(tag: &str) -> Element {
    document().create_element_ns(Some("http://www.w3.org/2000/svg"), tag).expect("a valid tag name")
}

/// One shape of a `Canvas`. The colors are CSS variables, so they follow the
/// theme and the appearance by themselves.
fn svg_shape(shape: &Shape) -> Element {
    let created = match &shape.mark {
        Mark::Outline { segments, fill, stroke, dash } => {
            let mut data = String::new();
            for segment in segments {
                match segment {
                    Segment::MoveTo(x, y) => data.push_str(&format!("M{x} {y}")),
                    Segment::LineTo(x, y) => data.push_str(&format!("L{x} {y}")),
                    Segment::CurveTo(x1, y1, x2, y2, x, y) => {
                        data.push_str(&format!("C{x1} {y1} {x2} {y2} {x} {y}"));
                    }
                    Segment::Close => data.push('Z'),
                }
            }
            let mut own_gradient = None;
            let inside = match fill {
                None => "none".to_string(),
                Some(Fill::Color(color)) => css_color(*color),
                Some(Fill::Gradient(gradient)) => {
                    thread_local! {
                        static LAST: Cell<u64> = const { Cell::new(0) };
                    }
                    LAST.set(LAST.get() + 1);
                    let id = format!("uxide-gradient-{}", LAST.get());
                    own_gradient = Some(svg_gradient(gradient, &id));
                    format!("url(#{id})")
                }
            };
            let mut look = format!("fill:{inside};");
            if let Some((width, color)) = stroke {
                look.push_str(&format!("stroke:{};stroke-width:{width};stroke-linejoin:round;", css_color(*color)));
                look.push_str(&if *dash > 0.0 {
                    format!("stroke-dasharray:{dash};")
                } else {
                    "stroke-linecap:round;".to_string()
                });
            }
            let path = svg_element("path");
            let _ = path.set_attribute("d", &data);
            let _ = path.set_attribute("style", &look);
            match own_gradient {
                None => path,
                Some(gradient) => {
                    let group = svg_element("g");
                    let _ = group.append_child(&gradient);
                    let _ = group.append_child(&path);
                    group
                }
            }
        }
        Mark::Label { text, at, size, weight, font, color, align } => {
            let label = svg_element("text");
            label.set_text_content(Some(text));
            let anchor = match align {
                Align::Start | Align::Stretch => "start",
                Align::Center => "middle",
                Align::End => "end",
            };
            let mut look = format!(
                "fill:{};font-size:{}rem;font-weight:{};text-anchor:{anchor}",
                css_color(*color),
                size / ROOT_SIZE,
                weight.number()
            );
            if let Some(family) = font {
                look.push_str(&format!(";font-family:{}", css_family(family)));
            }
            let _ = label.set_attribute("x", &at.x.to_string());
            let _ = label.set_attribute("y", &at.y.to_string());
            let _ = label.set_attribute("style", &look);
            label
        }
    };
    if shape.opacity < 1.0 {
        let _ = created.set_attribute("opacity", &shape.opacity.to_string());
    }
    created
}

/// A text with its look, still without a word.
fn text_view(text: &crate::Text) -> HtmlElement {
    let native = element("div", if text.selectable { "uxide-text uxide-selectable" } else { "uxide-text" });
    if let Some(size) = text.font_size {
        style(&native, "font-size", &text_length(size, text.max_scale));
    }
    if text.font_size.is_none() && text.max_scale.is_some() {
        style(&native, "font-size", &text_length(17.0, text.max_scale));
    }
    style(&native, "font-weight", &text.weight.number().to_string());
    if let Some(line_height) = text.line_height {
        style(&native, "line-height", &text_length(line_height, text.max_scale));
    }
    if let Some(family) = &text.font {
        style(&native, "font-family", &css_family(family));
    }
    match text.align {
        Align::Center => style(&native, "text-align", "center"),
        Align::End => style(&native, "text-align", "end"),
        Align::Start | Align::Stretch => {}
    }
    if text.max_lines > 0 {
        style(&native, "display", "-webkit-box");
        style(&native, "-webkit-box-orient", "vertical");
        style(&native, "-webkit-line-clamp", &text.max_lines.to_string());
        style(&native, "overflow", "hidden");
    }
    if let Some(color) = &text.color {
        let target = native.clone();
        color.bind(move |color| style(&target, "color", &css_color(color)));
    }
    native
}

/// Tells the style sheet how long a text is.
fn text_length_changed(native: &HtmlElement, content: &str) {
    let length = content.chars().count() as f64;
    style(native, "--uxide-length", &(length * length).max(1.0).to_string());
}

/// Builds a `Text` whose parts have looks of their own.
pub(crate) fn build_spans(text: &crate::Text) -> HtmlElement {
    let native = text_view(text);
    if let Some(spans) = &text.spans {
        let (target, max_scale) = (native.clone(), text.max_scale);
        // Owns what listens to the links that are there now, for as long as the text is there.
        let links = Rc::new(RefCell::new(None));
        on_cleanup({
            let links = links.clone();
            move || drop(links.take())
        });
        spans.bind(move |spans| {
            target.set_text_content(None);
            links.replace(None);
            let ((), scope) = Scope::run(|| {
                for span in &spans {
                    let _ = target.append_child(&build_span(span, max_scale));
                }
            });
            links.replace(Some(scope));
            text_length_changed(&target, &target.text_content().unwrap_or_default());
        });
    }
    native
}

/// A part of a text with a look of its own.
fn build_span(span: &crate::Span, max_scale: Option<f64>) -> HtmlElement {
    let native = match &span.on_click {
        Some(on_click) => link(span.address.as_deref(), on_click.clone()),
        None => element("span", ""),
    };
    native.set_text_content(Some(&span.text));
    if let Some(color) = span.color {
        style(&native, "color", &css_color(color));
    }
    if let Some(color) = span.background {
        style(&native, "background", &css_color(color));
    }
    if let Some(weight) = span.weight {
        style(&native, "font-weight", &weight.number().to_string());
    }
    if span.italic {
        style(&native, "font-style", "italic");
    }
    let lines = [(span.underline, "underline"), (span.strike, "line-through")];
    let lines: Vec<&str> = lines.iter().filter(|(is_on, _)| *is_on).map(|(_, name)| *name).collect();
    if !lines.is_empty() {
        style(&native, "text-decoration", &lines.join(" "));
    }
    if let Some(family) = &span.font {
        style(&native, "font-family", &css_family(family));
    }
    if let Some(size) = span.font_size {
        style(&native, "font-size", &text_length(size, max_scale));
    }
    native
}

/// A part of a text that somebody can tap, and reach with the keyboard.
fn link(address: Option<&str>, on_click: Rc<dyn Fn()>) -> HtmlElement {
    let native = element("a", "uxide-link");
    match address {
        Some(address) => {
            let _ = native.set_attribute("href", address);
        }
        // Without an address a browser does not take it for a link.
        None => {
            let _ = native.set_attribute("role", "link");
            native.set_tab_index(0);
            let on_click = on_click.clone();
            listen(&native, "keydown", move |event| {
                if property(&event, "key").as_string().as_deref() == Some("Enter") {
                    event.prevent_default();
                    event.stop_propagation();
                    on_click();
                }
            });
        }
    }
    let has_address = address.is_some();
    listen(&native, "click", move |event| {
        // Not one on the row around it, too.
        event.stop_propagation();
        // With such a key the browser opens the address in another tab by itself.
        let other_tab = ["ctrlKey", "metaKey", "shiftKey"].iter().any(|key| property(&event, key).is_truthy());
        if !(has_address && other_tab) {
            event.prevent_default();
            on_click();
        }
    });
    native
}

/// A family for CSS. The names of browsers for a kind of font have no quotes.
fn css_family(family: &str) -> String {
    if family == "monospace" { family.into() } else { format!("'{}', system-ui, sans-serif", family.replace('\'', "")) }
}

/// The width of a text, how far it goes above its line, and the height of a line.
pub(crate) fn measure_text(text: &str, size: f64, weight: crate::Weight, family: Option<&str>) -> (f64, f64, f64) {
    thread_local! {
        static PEN: RefCell<Option<JsValue>> = const { RefCell::new(None) };
        /// Counts the fonts that have arrived.
        static FONTS: Signal<u32> = crate::reactive::permanent_signal(0);
    }
    // The browser fetches a font when a text needs it. Until then this measures another one.
    let _ = FONTS.with(|fonts| *fonts).get();
    let method = |object: &JsValue, name: &str| property(object, name).dyn_into::<js_sys::Function>().ok();
    let make_pen = |page: &web_sys::Document| {
        let canvas = page.create_element("canvas").ok()?;
        let arrived = Closure::<dyn FnMut()>::new(|| {
            let fonts = FONTS.with(|fonts| *fonts);
            fonts.set(fonts.get_untracked() + 1);
        });
        if let Ok(fonts) = property(page, "fonts").dyn_into::<EventTarget>() {
            let _ = fonts.add_event_listener_with_callback("loadingdone", arrived.as_ref().unchecked_ref());
            // For as long as the page is open, like the pen.
            arrived.forget();
        }
        method(&canvas, "getContext")?.call1(&canvas, &"2d".into()).ok()
    };
    let run = || {
        let page = web_sys::window()?.document()?;
        let look = |element: &web_sys::Element, name: &str| {
            web_sys::window()?.get_computed_style(element).ok()??.get_property_value(name).ok()
        };
        // The size that the user has set in the browser.
        let root = look(&page.document_element()?, "font-size")?.trim_end_matches("px").parse::<f64>().ok()?;
        let family = match family {
            Some(family) => css_family(family),
            None => look(page.body()?.as_ref(), "font-family")?,
        };
        let pen = PEN.with_borrow_mut(|pen| {
            if pen.is_none() {
                *pen = make_pen(&page);
            }
            pen.clone()
        })?;
        let font = format!("{} {}px {family}", weight.number(), size / ROOT_SIZE * root);
        js_sys::Reflect::set(&pen, &"font".into(), &font.into()).ok()?;
        let found = method(&pen, "measureText")?.call1(&pen, &text.into()).ok()?;
        let number = |name: &str| property(&found, name).as_f64();
        let (above, below) = (number("fontBoundingBoxAscent")?, number("fontBoundingBoxDescent")?);
        Some((number("width")?, above, above + below))
    };
    run().unwrap_or_default()
}

pub(crate) fn build_canvas(canvas: &crate::Canvas) -> HtmlElement {
    let native = element("div", "uxide-canvas");
    let drawing = svg_element("svg");
    // Without a `label` there is nothing to say; the texts alone make no sense.
    let _ = drawing.set_attribute("aria-hidden", "true");
    let _ = native.append_child(&drawing);

    let size = signal(Size::default());
    let measured = native.clone();
    let on_size = Closure::<dyn FnMut()>::new(move || {
        let now = Size { width: measured.client_width().into(), height: measured.client_height().into() };
        if size.is_alive() && size.get_untracked() != now {
            size.set(now);
        }
    });
    if let Ok(observer) = ResizeObserver::new(on_size.as_ref().unchecked_ref()) {
        observer.observe(&native);
        on_cleanup(move || {
            observer.disconnect();
            drop(on_size);
        });
    }
    canvas.bind(size, move |shapes| {
        drawing.set_text_content(None);
        for shape in &shapes {
            let _ = drawing.append_child(&svg_shape(shape));
        }
    });
    if let Some(on_hold) = canvas.on_hold.clone() {
        listen_to_hold(&native, on_hold);
    }
    native
}

/// The place of a pointer event in the window.
fn pointer(event: &Event) -> Point {
    let read = |name| property(event, name).as_f64().unwrap_or_default();
    Point { x: read("clientX"), y: read("clientY") }
}

fn is_touch(event: &Event) -> bool {
    property(event, "pointerType").as_string().as_deref() == Some("touch")
}

/// Whether no other finger was down before this one. It is so for a mouse.
fn is_first_finger(event: &Event) -> bool {
    property(event, "isPrimary").as_bool().unwrap_or(true)
}

/// The pointer of the event stays with the element also outside of it.
fn keep_pointer(native: &HtmlElement, event: &Event) {
    if let Some(id) = property(event, "pointerId").as_f64() {
        let _ = native.set_pointer_capture(id as i32);
    }
}

/// Swallows the click that a browser makes when a gesture ends.
fn skip_next_click(native: &HtmlElement) {
    let swallow = Closure::<dyn FnMut(Event)>::new(|event: Event| {
        event.stop_propagation();
        event.prevent_default();
    });
    let function: js_sys::Function = swallow.into_js_value().unchecked_into();
    let _ = native.add_event_listener_with_callback_and_bool("click", &function, true);
    let native = native.clone();
    // It comes at once, or not at all.
    crate::after(50, move || {
        let _ = native.remove_event_listener_with_callback_and_bool("click", &function, true);
    });
}

/// A resting finger, the right mouse button, or the menu key.
fn listen_to_long_press(native: &HtmlElement, held: Rc<dyn Fn()>) {
    const HOLD_TIME: u32 = 500;
    const SLOP: f64 = 10.0;
    let _ = native.class_list().add_1("uxide-held");
    // Counts the touches, to tell a late timer that its finger is gone.
    let touch = Rc::new(Cell::new(0_u32));
    let start = Rc::new(Cell::new(Point::default()));
    let was_held = Rc::new(Cell::new(false));
    {
        let held = held.clone();
        listen(native, "contextmenu", move |event| {
            event.prevent_default();
            event.stop_propagation();
            // For a finger the timer below has done it already, in Safari alone.
            if property(&event, "pointerType").as_string().as_deref() != Some("touch") {
                held();
            }
        });
    }
    {
        let (touch, start, was_held) = (touch.clone(), start.clone(), was_held.clone());
        listen(native, "pointerdown", move |event| {
            touch.set(touch.get() + 1);
            was_held.set(false);
            start.set(pointer(&event));
            if !is_touch(&event) || !is_first_finger(&event) {
                return;
            }
            let (mine, touch, held, was_held) = (touch.get(), touch.clone(), held.clone(), was_held.clone());
            crate::after(HOLD_TIME, move || {
                if touch.get() == mine {
                    was_held.set(true);
                    held();
                }
            });
        });
    }
    {
        let (touch, start) = (touch.clone(), start.clone());
        listen(native, "pointermove", move |event| {
            let (from, now) = (start.get(), pointer(&event));
            if (now.x - from.x).abs() > SLOP || (now.y - from.y).abs() > SLOP {
                touch.set(touch.get() + 1);
            }
        });
    }
    for end in ["pointerup", "pointercancel"] {
        let (touch, was_held, target) = (touch.clone(), was_held.clone(), native.clone());
        listen(native, end, move |_| {
            touch.set(touch.get() + 1);
            // However long the finger has rested, the click comes when it is lifted.
            if was_held.take() {
                skip_next_click(&target);
            }
        });
    }
}

/// A finger or the mouse that moves an element. In something that scrolls the
/// browser keeps the vertical movements of a finger.
fn listen_to_drag(native: &HtmlElement, dragged: Rc<dyn Fn(Drag)>) {
    const SLOP: f64 = 8.0;
    // Where it began, and whether it is a drag yet.
    let drag = Rc::new(Cell::new(None::<(Point, bool)>));
    let last = Rc::new(Cell::new(Point::default()));
    style(native, "user-select", "none");
    style(native, "-webkit-user-select", "none");
    let scrolls = |native: &HtmlElement| native.closest(".uxide-scroll").ok().flatten().is_some();
    {
        let target = native.clone();
        // Once the element is on the page.
        crate::after(0, move || style(&target, "touch-action", if scrolls(&target) { "pan-y" } else { "none" }));
    }
    {
        let (drag, last, dragged) = (drag.clone(), last.clone(), dragged.clone());
        listen(native, "pointerdown", move |event| {
            if is_first_finger(&event) {
                drag.set(Some((pointer(&event), false)));
            } else if let Some((from, true)) = drag.take() {
                // The second finger ends it.
                let Point { x, y } = last.get();
                dragged(Drag { x: x - from.x, y: y - from.y, done: true });
            }
        });
    }
    {
        let (drag, dragged, target) = (drag.clone(), dragged.clone(), native.clone());
        listen(native, "pointermove", move |event| {
            let Some((from, moving)) = drag.get().filter(|_| is_first_finger(&event)) else {
                return;
            };
            let now = pointer(&event);
            last.set(now);
            let (x, y) = (now.x - from.x, now.y - from.y);
            if !moving {
                if x.abs().max(y.abs()) < SLOP {
                    return;
                }
                if scrolls(&target) && y.abs() > x.abs() {
                    return drag.set(None);
                }
                drag.set(Some((from, true)));
                keep_pointer(&target, &event);
            }
            dragged(Drag { x, y, done: false });
        });
    }
    for end in ["pointerup", "pointercancel"] {
        let (drag, dragged, target) = (drag.clone(), dragged.clone(), native.clone());
        listen(native, end, move |event| {
            if !is_first_finger(&event) {
                return;
            }
            if let Some((from, true)) = drag.take() {
                let now = pointer(&event);
                skip_next_click(&target);
                dragged(Drag { x: now.x - from.x, y: now.y - from.y, done: true });
            }
        });
    }
}

/// Two fingers on an element, on a trackpad, or the wheel of a mouse with Ctrl.
fn listen_to_pinch(native: &HtmlElement, pinched: Rc<dyn Fn(Pinch)>) {
    /// How long a trackpad rests before its pinch is over, in milliseconds.
    const REST: u32 = 200;
    // The fingers by their number, and the distance and scale of a pinch.
    let fingers = Rc::new(RefCell::new(Vec::<(f64, Point)>::new()));
    let pinch = Rc::new(Cell::new(None::<(f64, f64)>));
    let number = |event: &Event| property(event, "pointerId").as_f64().unwrap_or_default();
    let distance = |fingers: &[(f64, Point)]| match fingers {
        [(_, one), (_, two), ..] => (one.x - two.x).hypot(one.y - two.y).max(1.0),
        _ => 1.0,
    };
    {
        let target = native.clone();
        // Once the element is on the page.
        crate::after(0, move || {
            let scrolls = target.closest(".uxide-scroll").ok().flatten().is_some();
            style(&target, "touch-action", if scrolls { "pan-y" } else { "none" });
        });
    }
    {
        let (fingers, pinch, target) = (fingers.clone(), pinch.clone(), native.clone());
        listen(native, "pointerdown", move |event| {
            let mut fingers = fingers.borrow_mut();
            if is_first_finger(&event) {
                fingers.clear();
            }
            fingers.push((number(&event), pointer(&event)));
            if fingers.len() == 2 {
                pinch.set(Some((distance(&fingers), 1.0)));
                keep_pointer(&target, &event);
            }
        });
    }
    {
        let (fingers, pinch, pinched) = (fingers.clone(), pinch.clone(), pinched.clone());
        listen(native, "pointermove", move |event| {
            let mut fingers = fingers.borrow_mut();
            if let Some(finger) = fingers.iter_mut().find(|finger| finger.0 == number(&event)) {
                finger.1 = pointer(&event);
            }
            if let Some((from, _)) = pinch.get() {
                let scale = distance(&fingers) / from;
                drop(fingers);
                pinch.set(Some((from, scale)));
                pinched(Pinch { scale, done: false });
            }
        });
    }
    {
        let pinch = pinch.clone();
        // Keeps the page still while the fingers move.
        listen(native, "touchmove", move |event| {
            if pinch.get().is_some() {
                event.prevent_default();
            }
        });
    }
    for end in ["pointerup", "pointercancel"] {
        let (fingers, pinch, pinched, target) = (fingers.clone(), pinch.clone(), pinched.clone(), native.clone());
        listen(native, end, move |event| {
            fingers.borrow_mut().retain(|finger| finger.0 != number(&event));
            if let Some((_, scale)) = pinch.take() {
                skip_next_click(&target);
                pinched(Pinch { scale, done: true });
            }
        });
    }
    // Browsers report a trackpad as a wheel with Ctrl, except for Safari.
    let turned = Rc::new(Cell::new((1.0, 0_u32)));
    let report = move |scale: f64| {
        let (_, turn) = turned.get();
        turned.set((scale, turn + 1));
        pinched(Pinch { scale, done: false });
        let (turned, pinched) = (turned.clone(), pinched.clone());
        crate::after(REST, move || {
            if turned.get().1 == turn + 1 {
                turned.set((1.0, 0));
                pinched(Pinch { scale, done: true });
            }
        });
    };
    {
        let (report, scale) = (report.clone(), Rc::new(Cell::new((0.0, 1.0))));
        listen(native, "wheel", move |event| {
            if property(&event, "ctrlKey").as_bool() != Some(true) {
                return;
            }
            // Otherwise the page would get larger.
            event.prevent_default();
            let (last, before) = scale.get();
            let begins = event.time_stamp() - last > f64::from(REST);
            let turn = property(&event, "deltaY").as_f64().unwrap_or_default().clamp(-50.0, 50.0);
            let now = if begins { 1.0 } else { before } * (-turn / 100.0).exp();
            scale.set((event.time_stamp(), now));
            report(now);
        });
    }
    listen(native, "gesturestart", |event| event.prevent_default());
    listen(native, "gesturechange", move |event| {
        event.prevent_default();
        // On a touch screen the fingers have been counted above.
        if fingers.borrow().is_empty()
            && let Some(scale) = property(&event, "scale").as_f64()
        {
            report(scale);
        }
    });
}

/// Calls a function of `uxide.js` with an element.
fn helper(name: &str, element: &HtmlElement, number: Option<f64>) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let functions = property(&property(&window, "uxide"), "scrolling");
    if let Ok(function) = property(&functions, name).dyn_into::<js_sys::Function>() {
        let _ = function.call2(&functions, element, &number.map_or(JsValue::NULL, JsValue::from));
    }
}

/// Connects a handle, and keeps the end in view. `row` tells how far from the
/// start a row is.
fn follow_scrolling(native: &HtmlElement, scrolling: &Scrolling, row: impl Fn(usize) -> Option<f64> + 'static) {
    if scrolling.stick_to_end {
        helper("stick", native, None);
    }
    if let Some(handle) = scrolling.handle {
        let target = native.clone();
        handle.bind(move |place| match place {
            ScrollTo::End => helper("to", &target, None),
            ScrollTo::Start => helper("to", &target, Some(0.0)),
            ScrollTo::Offset(points) => helper("to", &target, Some(points)),
            ScrollTo::Row(index) => {
                if let Some(points) = row(index) {
                    helper("to", &target, Some(points));
                }
            }
        });
    }
}

/// A wheel at the top of something that scrolls, which a finger pulls down.
fn add_refresh(scroll: &HtmlElement, refresh: &Refresh) {
    const THRESHOLD: f64 = 80.0;
    let wheel = element("div", "uxide-spinner uxide-wheel");
    let turning = Rc::new(Cell::new(false));
    let show = {
        let wheel = wheel.clone();
        move |pulled: f64| {
            style(&wheel, "opacity", &(pulled / THRESHOLD).clamp(0.0, 1.0).to_string());
            style(&wheel, "margin-top", &format!("{}px", (pulled / 2.0).min(THRESHOLD / 2.0) - 40.0));
        }
    };
    let (stopped, hide) = (turning.clone(), show.clone());
    let pulled = refresh.connect(move || {
        stopped.set(false);
        hide(0.0);
    });
    let Some(pulled) = pulled else {
        return;
    };
    show(0.0);
    let holder = element("div", "uxide-wheel-holder");
    let _ = holder.append_child(&wheel);
    let _ = scroll.insert_before(&holder, scroll.first_child().as_ref());
    // A second scroll of the page, or its reload, would come on top.
    style(scroll, "overscroll-behavior-y", "contain");

    let start = Rc::new(Cell::new(None::<f64>));
    let finger = |event: &Event| {
        let touches = property(event, "touches");
        property(&property(&touches, "0"), "clientY").as_f64()
    };
    {
        let (start, scroll, turning) = (start.clone(), scroll.clone(), turning.clone());
        listen(&scroll.clone(), "touchstart", move |event| {
            start.set(finger(&event).filter(|_| scroll.scroll_top() <= 0 && !turning.get()));
        });
    }
    {
        let (start, show) = (start.clone(), show.clone());
        listen(scroll, "touchmove", move |event| {
            if let (Some(from), Some(now)) = (start.get(), finger(&event)) {
                show((now - from).max(0.0));
            }
        });
    }
    listen(scroll, "touchend", move |event| {
        let Some(from) = start.take() else {
            return;
        };
        let lifted = property(&property(&property(&event, "changedTouches"), "0"), "clientY").as_f64();
        if lifted.is_some_and(|now| now - from > THRESHOLD) {
            turning.set(true);
            show(THRESHOLD);
            pulled();
        } else {
            show(0.0);
        }
    });
}

/// Lets a row of a list be swiped away with a finger. For the mouse, the
/// keyboard and screen readers there is a button at its end.
fn listen_to_swipe(row: &HtmlElement, content: &HtmlElement, name: &str, swiped: Rc<dyn Fn()>) {
    let _ = row.class_list().add_1("uxide-swiped");
    let button = element("button", "uxide-swipe");
    button.set_text_content(Some(name));
    {
        let swiped = swiped.clone();
        listen(&button, "click", move |event| {
            event.stop_propagation();
            swiped();
        });
    }
    let _ = row.append_child(&button);
    let start = Rc::new(Cell::new(None::<(Point, bool)>));
    {
        let start = start.clone();
        listen(row, "pointerdown", move |event| {
            start.set(is_touch(&event).then(|| (pointer(&event), false)));
        });
    }
    {
        let (start, content, row) = (start.clone(), content.clone(), row.clone());
        listen(&row.clone(), "pointermove", move |event| {
            let Some((from, moving)) = start.get() else {
                return;
            };
            let x = (pointer(&event).x - from.x).min(0.0);
            if moving || x < -8.0 {
                start.set(Some((from, true)));
                let _ = row.class_list().add_1("uxide-swiping");
                style(&content, "transform", &format!("translateX({x}px)"));
            }
        });
    }
    for end in ["pointerup", "pointercancel"] {
        let (start, content, row, swiped) = (start.clone(), content.clone(), row.clone(), swiped.clone());
        listen(&row.clone(), end, move |event| {
            let Some((from, true)) = start.take() else {
                return;
            };
            skip_next_click(&row);
            let _ = row.class_list().remove_1("uxide-swiping");
            style(&content, "transform", "");
            let far = f64::from(row.client_width()) * 0.4;
            if event.type_() == "pointerup" && from.x - pointer(&event).x > far {
                swiped();
            }
        });
    }
}

/// Tells where a finger or the mouse is after it has rested on an element for
/// a moment. Until then a swipe scrolls the page.
fn listen_to_hold(native: &HtmlElement, on_hold: Rc<dyn Fn(Option<Point>)>) {
    const HOLD_TIME: u32 = 150;
    style(native, "touch-action", "pan-y");
    // The place, the number of the touch, and whether it has rested.
    let place = Rc::new(Cell::new(Point::default()));
    let touch = Rc::new(Cell::new(0_u32));
    let held = Rc::new(Cell::new(false));
    let find = {
        let native = native.clone();
        move |event: &Event| {
            let area = native.get_bounding_client_rect();
            let read = |name| property(event, name).as_f64().unwrap_or_default();
            Point { x: read("clientX") - area.left(), y: read("clientY") - area.top() }
        }
    };
    {
        let (find, place, touch, held, on_hold) =
            (find.clone(), place.clone(), touch.clone(), held.clone(), on_hold.clone());
        let native = native.clone();
        listen(&native.clone(), "pointerdown", move |event| {
            place.set(find(&event));
            touch.set(touch.get() + 1);
            // The finger may leave the element without letting go.
            if let Some(pointer) = property(&event, "pointerId").as_f64() {
                let _ = native.set_pointer_capture(pointer as i32);
            }
            let (mine, touch, held) = (touch.get(), touch.clone(), held.clone());
            let (place, on_hold) = (place.clone(), on_hold.clone());
            crate::after(HOLD_TIME, move || {
                if touch.get() == mine {
                    held.set(true);
                    on_hold(Some(place.get()));
                }
            });
        });
    }
    {
        let (held, on_hold) = (held.clone(), on_hold.clone());
        listen(native, "pointermove", move |event| {
            place.set(find(&event));
            if held.get() {
                on_hold(Some(place.get()));
            }
        });
    }
    {
        let held = held.clone();
        // Keeps the page still while the finger moves over the drawing.
        listen(native, "touchmove", move |event| {
            if held.get() {
                event.prevent_default();
            }
        });
    }
    for end in ["pointerup", "pointercancel"] {
        let (touch, held, on_hold) = (touch.clone(), held.clone(), on_hold.clone());
        listen(native, end, move |_| {
            touch.set(touch.get() + 1);
            if held.replace(false) {
                on_hold(None);
            }
        });
    }
}

/// How long an element takes to appear, unless it says otherwise.
const APPEAR_TIME: f64 = 250.0;

/// Applies what every visible element has: growing, fixed size, opacity.
fn apply_frame(element: &HtmlElement, frame: &Frame) {
    if let Some(own) = frame.element_ref {
        let number = JsValue::from_f64(own.id() as f64);
        let kept = web_sys::window().map(|window| property(&property(&window, "uxide"), "elements"));
        if let Some(kept) = kept.and_then(|kept| kept.dyn_into::<js_sys::Map>().ok()) {
            kept.set(&number, element);
            on_cleanup(move || {
                kept.delete(&number);
            });
        }
    }
    if frame.grow > 0.0 {
        style(element, "flex", &format!("{} 1 0", frame.grow));
        style(element, "min-width", "0");
        if frame.height.is_none() {
            let _ = element.class_list().add_1("uxide-grows");
        }
    }
    let sizes = [
        ("width", &frame.width, "uxide-wide-fixed"),
        ("height", &frame.height, "uxide-high-fixed"),
        ("min-width", &frame.min_width, ""),
        ("max-width", &frame.max_width, ""),
    ];
    for (name, size, class) in sizes {
        if let Some(size) = size {
            let target = element.clone();
            size.bind(move |size| style(&target, name, &pixels(size)));
            if !class.is_empty() {
                let _ = element.class_list().add_1(class);
            }
        }
    }
    if let Some(opacity) = &frame.opacity {
        let target = element.clone();
        opacity.bind(move |opacity| style(&target, "opacity", &opacity.to_string()));
    }
    // The `transform` puts the parts together, so each can change alone.
    let parts = [
        ("--uxide-x", &frame.offset_x, "px"),
        ("--uxide-y", &frame.offset_y, "px"),
        ("--uxide-scale", &frame.scale, ""),
        ("--uxide-turn", &frame.rotate, "deg"),
        ("--uxide-flip", &frame.flip, "deg"),
    ];
    if parts.iter().any(|(_, value, _)| value.is_some()) {
        const FLAT: &str = "translate(var(--uxide-x, 0), var(--uxide-y, 0)) scale(var(--uxide-scale, 1)) rotate(var(--uxide-turn, 0deg))";
        // Only where it is used: a browser draws such an element as a picture.
        let deep = if frame.flip.is_some() { " perspective(800px) rotateY(var(--uxide-flip, 0deg))" } else { "" };
        style(element, "transform", &format!("{FLAT}{deep}"));
        for (name, value, unit) in parts {
            if let Some(value) = value {
                let target = element.clone();
                value.bind(move |value| style(&target, name, &format!("{value}{unit}")));
            }
        }
    }
    if let Some(time) = frame.animate {
        let changes =
            ["opacity", "transform", "background-color", "border-color"].map(|name| format!("{name} {time}ms"));
        style(element, "transition", &changes.join(", "));
    }
    // What has no role of its own is a group with a name, or a picture.
    if (frame.label.is_some() || frame.selected.is_some())
        && ["DIV", "SPAN"].contains(&element.tag_name().as_str())
        && !element.has_attribute("role")
    {
        let _ = element.set_attribute(
            "role",
            if element.tag_name() == "SPAN" || element.class_name() == "uxide-canvas" { "img" } else { "group" },
        );
    }
    if let Some(label) = &frame.label {
        let target = element.clone();
        label.bind(move |label| {
            let _ = target.set_attribute("aria-label", &label);
        });
    }
    if let Some(selected) = &frame.selected {
        let pressable = element.tag_name() == "BUTTON" || element.get_attribute("role").as_deref() == Some("button");
        let target = element.clone();
        selected.bind(move |selected| {
            let _ =
                target.set_attribute(if pressable { "aria-pressed" } else { "aria-current" }, &selected.to_string());
        });
    }
    let mut motions = Vec::new();
    if let Some(appear) = frame.appear {
        // A picture appears when it is loaded.
        if element.tag_name() != "IMG" {
            let time = frame.animate.unwrap_or(APPEAR_TIME);
            motions.push(format!("{} {time}ms ease-out", motion_name(appear)));
        }
    }
    let repeated =
        [("uxide-turn", "linear", "--uxide-spin", &frame.spin), ("uxide-pulse", "ease", "--uxide-pulse", &frame.pulse)];
    for (motion, pace, variable, time) in repeated {
        if let Some(time) = time {
            let target = element.clone();
            // An endless one that takes no time does nothing.
            time.bind(move |time| style(&target, variable, &format!("{}ms", time.max(0.0))));
            motions.push(format!("{motion} var({variable}) {pace} infinite"));
        }
    }
    if !motions.is_empty() {
        style(element, "animation", &motions.join(", "));
    }
    if let Some(disappear) = frame.disappear {
        let time = frame.animate.unwrap_or(APPEAR_TIME);
        let _ = element
            .set_attribute("data-leaves", &format!("{} {time}ms ease-in reverse forwards", motion_name(disappear)));
    }
}

fn motion_name(motion: Appear) -> &'static str {
    match motion {
        Appear::Fade => "uxide-fade",
        Appear::Rise => "uxide-rise",
        Appear::Grow => "uxide-grow",
    }
}

/// Whether the user points with a finger and not with a mouse.
pub(crate) fn is_for_fingers() -> bool {
    let query = web_sys::window().and_then(|window| window.match_media("(pointer: coarse)").ok()?);
    query.is_some_and(|query| query.matches())
}

/// The pointer over `element` says that it can be dragged to make something larger.
pub(crate) fn show_resizing(element: crate::ElementRef, is_vertical: bool) {
    let kept = web_sys::window().map(|window| property(&property(&window, "uxide"), "elements"));
    let kept = kept.and_then(|kept| kept.dyn_into::<js_sys::Map>().ok());
    let element = kept.map(|kept| kept.get(&JsValue::from_f64(element.id() as f64)));
    if let Some(element) = element.and_then(|element| element.dyn_into::<HtmlElement>().ok()) {
        style(&element, "cursor", if is_vertical { "row-resize" } else { "col-resize" });
    }
}

fn less_motion() -> Option<web_sys::MediaQueryList> {
    web_sys::window()?.match_media("(prefers-reduced-motion: reduce)").ok()?
}

fn wants_less_motion() -> bool {
    less_motion().is_some_and(|query| query.matches())
}

/// The container an `if` or `for` is in, whose layout its children take part in.
fn around(region: &Element) -> Option<Element> {
    let mut parent = region.parent_element();
    while let Some(element) = parent {
        if element.class_name() != "uxide-region" {
            return Some(element);
        }
        parent = element.parent_element();
    }
    None
}

/// Every child of a container, also those in an `if` or `for`.
fn placed(parent: &Element, into: &mut Vec<Element>) {
    let children = parent.children();
    for child in (0..children.length()).filter_map(|index| children.item(index)) {
        if child.class_name() == "uxide-region" { placed(&child, into) } else { into.push(child) }
    }
}

/// Where the children of the container around a region are before it changes,
/// to let them glide from there.
struct Places {
    time: f64,
    children: Vec<(Element, f64, f64)>,
}

impl Places {
    fn before(region: &Element) -> Option<Places> {
        let container = around(region)?;
        let time: f64 = container.get_attribute("data-glide")?.parse().ok()?;
        let mut children = Vec::new();
        placed(&container, &mut children);
        let find = |child: Element| {
            let area = child.get_bounding_client_rect();
            (child, area.left(), area.top())
        };
        (!wants_less_motion()).then(|| Places { time, children: children.into_iter().map(find).collect() })
    }

    /// The change is done: lets every child that is still there come from
    /// where it was.
    fn glide(self) {
        for (child, left, top) in self.children.into_iter().filter(|(child, ..)| child.is_connected()) {
            let now = child.get_bounding_client_rect();
            let (x, y) = (left - now.left(), top - now.top());
            if x.abs() < 0.5 && y.abs() < 0.5 {
                continue;
            }
            // `add` leaves a transform of the element's own alone.
            let steps = format!(
                r#"[[{{"transform":"translate({x}px,{y}px)"}},{{"transform":"translate(0,0)"}}],
                    {{"duration":{},"easing":"ease-in-out","composite":"add"}}]"#,
                self.time
            );
            if let (Ok(steps), Ok(animate)) =
                (js_sys::JSON::parse(&steps), property(&child, "animate").dyn_into::<js_sys::Function>())
            {
                let _ = animate.apply(&child, steps.unchecked_ref());
            }
        }
    }
}

/// Takes an element away. One with `disappear` leaves a copy in its place
/// that goes slowly; the space is free at once.
fn take_away(element: &Element) {
    if element.class_name() == "uxide-region" {
        // A row of a `for`: what is in it goes by itself.
        let mut children = Vec::new();
        placed(element, &mut children);
        children.iter().for_each(take_away);
        return element.remove();
    }
    let leaves = element.get_attribute("data-leaves").filter(|_| element.is_connected() && !wants_less_motion());
    if let (Some(motion), Some(body)) = (leaves, document().body()) {
        let area = element.get_bounding_client_rect();
        if let Ok(ghost) = element.clone_node_with_deep(true).map(|copy| copy.unchecked_into::<HtmlElement>()) {
            let _ = ghost.class_list().add_1("uxide-ghost");
            // Screen readers know that it is gone.
            let _ = ghost.set_attribute("aria-hidden", "true");
            style(&ghost, "left", &pixels(area.left()));
            style(&ghost, "top", &pixels(area.top()));
            style(&ghost, "width", &pixels(area.width()));
            style(&ghost, "height", &pixels(area.height()));
            style(&ghost, "animation", &motion);
            let _ = body.append_child(&ghost);
            let gone = ghost.clone();
            let done = Closure::once_into_js(move || gone.remove());
            // Not at the end of the animation: in a tab in the background that
            // never comes.
            let time = motion.split_whitespace().nth(1).and_then(|time| time.strip_suffix("ms")?.parse::<f64>().ok());
            if let Some(window) = web_sys::window() {
                let time = time.unwrap_or(APPEAR_TIME) as i32;
                let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(done.unchecked_ref(), time);
            }
        }
    }
    element.remove();
}

/// Calls `handler` for every `event` on `target`, for as long as the screen
/// (or `if`/`for` branch) being built now exists.
pub fn listen(target: &EventTarget, event: &str, mut handler: impl FnMut(Event) + 'static) {
    let closure = Closure::<dyn FnMut(Event)>::new(move |event: Event| handler(event));
    let _ = target.add_event_listener_with_callback(event, closure.as_ref().unchecked_ref());
    let (target, event) = (target.clone(), event.to_string());
    on_cleanup(move || {
        // The event that removed this screen may still be on its way up to it.
        let _ = target.remove_event_listener_with_callback(&event, closure.as_ref().unchecked_ref());
        drop(closure);
    });
}

/// Whether the keyboard has ⌘; asked like in `modules/keys/web/`.
pub(crate) fn is_apple() -> bool {
    let navigator = web_sys::window().map(|window| property(&window, "navigator"));
    let platform = navigator.and_then(|navigator| property(&navigator, "platform").as_string()).unwrap_or_default();
    ["Mac", "iPhone", "iPad"].iter().any(|name| platform.contains(name))
}

/// Reads `object.name`.
fn property(object: &JsValue, name: &str) -> JsValue {
    js_sys::Reflect::get(object, &JsValue::from_str(name)).unwrap_or(JsValue::UNDEFINED)
}

// ---------------------------------------------------------------------------
// Screens, stacks and tabs
// ---------------------------------------------------------------------------

struct StackState {
    container: HtmlElement,
    /// Whether screens of this stack show a title bar.
    header: bool,
    /// Owns the signals of a first screen that came with `replace`.
    replaced: RefCell<Option<Scope>>,
    /// Pushed screens with the scopes that own their signals; newest last.
    pushed: RefCell<Vec<(HtmlElement, Scope)>>,
}

/// A column that fills its parent and shows `nodes` from the top.
fn content(nodes: &[Node]) -> HtmlElement {
    let column = element("div", "uxide-col uxide-fill");
    for node in nodes {
        let _ = column.append_child(&build(node));
    }
    column
}

/// A full-size screen; with `header`, under a title bar that has a back
/// button if `back`.
fn screen(header: Option<Header>, nodes: &[Node], back: bool) -> HtmlElement {
    let screen = element("div", "uxide-col uxide-screen");
    if let Some(header) = header {
        let bar = element("div", "uxide-bar");
        let first = element("div", "uxide-actions uxide-first");
        let _ = bar.append_child(&first);
        let title = element("div", "uxide-title");
        let _ = bar.append_child(&title);
        effect(move || title.set_text_content(Some(&header.title())));
        if back {
            let button = element("button", "uxide-button uxide-back");
            button.set_text_content(Some(&format!("‹ {}", words().back)));
            listen(&button, "click", |_| crate::pop());
            let _ = first.append_child(&button);
        }
        let actions = element("div", "uxide-actions");
        let _ = bar.append_child(&actions);
        effect(move || {
            actions.set_inner_html("");
            while let Some(old) = first.query_selector(".uxide-leading").ok().flatten() {
                old.remove();
            }
            for action in header.actions() {
                let button = element("button", "uxide-button");
                if action.destructive {
                    style(&button, "color", "var(--danger)");
                }
                let _ = button.set_attribute("aria-label", &action.label);
                match action.icon {
                    Some(icon) => {
                        button.set_inner_html(&icon_svg(icon, 24.0, 2.0));
                        button.set_title(&action.label);
                    }
                    None => button.set_text_content(Some(&action.label)),
                }
                listen(&button, "click", move |_| (action.on_click)());
                if action.leading {
                    let _ = button.class_list().add_1("uxide-leading");
                }
                let _ = if action.leading { &first } else { &actions }.append_child(&button);
            }
        });
        let _ = screen.append_child(&bar);
    }
    let _ = screen.append_child(&content(nodes));
    screen
}

fn stack(inner: &crate::Stack) -> Rc<StackState> {
    let container = element("div", "uxide-col uxide-fill uxide-stack");
    let header = !inner.hide_header;
    let _ = container.append_child(&screen(header.then_some(inner.header), &inner.children, false));
    Rc::new(StackState { container, header, replaced: RefCell::new(None), pushed: RefCell::new(Vec::new()) })
}

/// Builds the rows of a `for` with a key.
pub(crate) fn build_keyed(keyed: &crate::view::Keyed) -> HtmlElement {
    let region = element("div", "uxide-region");
    let (target, keyed) = (region.clone(), keyed.clone());
    let mut shown = KeyedRows::default();
    effect(move || {
        let focused = document().active_element().filter(|focused| target.contains(Some(focused)));
        let places = Places::before(&target);
        keyed.update(
            &mut shown,
            build,
            |row: &HtmlElement| take_away(row),
            |row, position| {
                let next = target.children().item(position as u32);
                let _ = target.insert_before(row, next.as_deref());
            },
        );
        if let Some(places) = places {
            places.glide();
        }
        // A browser takes the focus from a field that moves with its row.
        if let Some(field) = focused.and_then(|focused| focused.dyn_into::<HtmlElement>().ok())
            && target.contains(Some(&field))
            && document().active_element().as_ref() != Some(&field)
        {
            let _ = field.focus();
        }
    });
    region
}

/// Builds a `Button`.
pub(crate) fn build_button(button: &crate::Button) -> HtmlElement {
    let native = element("button", "uxide-button");
    let target = native.clone();
    button.label.bind(move |label| target.set_text_content(Some(&label)));
    let target = native.clone();
    button.disabled.bind(move |disabled| {
        let _ = if disabled { target.set_attribute("disabled", "") } else { target.remove_attribute("disabled") };
    });
    if let Some(on_click) = button.on_click.clone() {
        listen(&native, "click", move |_| on_click());
    }
    native
}

/// Builds a `Switch`.
pub(crate) fn build_switch(switch: &crate::Switch) -> HtmlElement {
    let native: HtmlInputElement = element("input", "uxide-switch").unchecked_into();
    native.set_type("checkbox");
    if let Some(value) = switch.value {
        let target = native.clone();
        effect(move || target.set_checked(value.get()));
        let source = native.clone();
        listen(&native, "change", move |_| value.set(source.checked()));
    }
    native.unchecked_into()
}

/// Builds a `Spinner`.
pub(crate) fn build_spinner(_: &crate::Spinner) -> HtmlElement {
    element("div", "uxide-spinner")
}

/// Builds an `Icon`.
pub(crate) fn build_icon(icon: &crate::Icon) -> HtmlElement {
    let native = element("span", "");
    native.set_inner_html(&icon_svg(&icon.path, icon.size, icon.stroke));
    style(&native, "display", "flex");
    style(&native, "flex", "0 0 auto");
    if let Some(color) = &icon.color {
        let target = native.clone();
        // The drawing uses the current text color.
        color.bind(move |color| style(&target, "color", &css_color(color)));
    }
    native
}

/// Builds an `Image`.
pub(crate) fn build_image(image: &crate::Image) -> HtmlElement {
    let native = element("img", "uxide-image");
    let _ = native.set_attribute("alt", &image.alt);
    for (event, handler) in [("load", &image.on_load), ("error", &image.on_error)] {
        if let Some(handler) = handler.clone() {
            listen(&native, event, move |_| handler());
        }
    }
    if image.corner_radius > 0.0 {
        style(&native, "border-radius", &pixels(image.corner_radius));
    }
    let _ = native.set_attribute("decoding", "async");
    if let Some(color) = image.placeholder {
        style(&native, "background-color", &css_color(color));
    }
    let fade = image.frame.appear.map(|appear| (motion_name(appear), image.frame.animate.unwrap_or(APPEAR_TIME)));
    if let Some((motion, time)) = fade {
        let target = native.clone();
        listen(&native, "load", move |_| style(&target, "animation", &format!("{motion} {time}ms ease-out")));
    }
    let (target, headers) = (native.clone(), image.headers.clone());
    image.source.bind(move |source| {
        if fade.is_some() {
            style(&target, "animation", "none");
        }
        if headers.is_empty() {
            let _ = target.set_attribute("src", &source);
        } else {
            // An <img> cannot send headers: fetch the bytes, then show them.
            fetch_image(&target, &source, &headers);
        }
    });
    native
}

/// Builds a `Native` element.
pub(crate) fn build_native(native: &crate::Native) -> HtmlElement {
    match (&native.web, &native.js) {
        (Some(build), _) => build(&document()).unchecked_into(),
        (None, Some(tag)) => {
            let created = custom_element(tag, native.value);
            if let Some(data) = &native.data {
                let target = created.clone();
                data.bind(move |data| {
                    let value = js_sys::JSON::parse(&data).unwrap_or(JsValue::NULL);
                    let _ = js_sys::Reflect::set(&target, &JsValue::from_str("data"), &value);
                });
            }
            if let Some(report) = native.on_event.clone() {
                listen(&created, "uxide", move |event| {
                    let event = js_sys::JSON::stringify(&property(&event, "detail")).ok();
                    report(&event.and_then(|event| event.as_string()).unwrap_or("null".into()));
                });
            }
            created
        }
        (None, None) => missing(&format!("`{}` has no web implementation", native.name)),
    }
}

/// Builds a `TextInput`.
pub(crate) fn build_text_input(input: &crate::TextInput) -> HtmlElement {
    if input.multiline { text_area(input) } else { text_field(input) }
}

fn text_area(input: &crate::TextInput) -> HtmlElement {
    let native: HtmlTextAreaElement = element("textarea", "uxide-input").unchecked_into();
    if input.max_lines > 0 {
        let space = if input.bare { "0px" } else { "22px" };
        style(&native, "max-height", &format!("calc({}lh + {space})", input.max_lines));
        style(
            &native,
            "min-height",
            &format!("calc({}lh + {space})", if input.bare { 1 } else { input.max_lines.min(3) }),
        );
    }
    native.set_placeholder(&input.placeholder);
    input_hints(&native, input);
    if let Some(value) = input.value {
        let target = native.clone();
        effect(move || {
            let wanted = value.get();
            if target.value() != wanted {
                target.set_value(&wanted);
            }
        });
        let source = native.clone();
        listen(&native, "input", move |_| value.set(source.value()));
    }
    native.unchecked_into()
}

fn text_field(input: &crate::TextInput) -> HtmlElement {
    let native: HtmlInputElement = element("input", "uxide-input").unchecked_into();
    native.set_type(if input.secure { "password" } else { "text" });
    native.set_placeholder(&input.placeholder);
    input_hints(&native, input);
    if let Some(value) = input.value {
        // Signal -> field, unless the field already shows that text.
        let target = native.clone();
        effect(move || {
            let wanted = value.get();
            if target.value() != wanted {
                target.set_value(&wanted);
            }
        });
        // Field -> signal, on every keystroke.
        let source = native.clone();
        listen(&native, "input", move |_| value.set(source.value()));
    }
    if let Some(on_submit) = input.on_submit.clone() {
        listen(&native, "keydown", move |event| {
            if property(&event, "key").as_string().as_deref() == Some("Enter") {
                on_submit();
            }
        });
    }
    native.unchecked_into()
}

/// Builds the `Tabs` of the app.
pub(crate) fn build_tabs(tabs: &crate::Tabs) -> HtmlElement {
    let holder = element("div", "uxide-col uxide-fill uxide-tabs");
    let bar = element("div", "uxide-tabbar");
    let mut pages: Vec<(HtmlElement, HtmlElement, Option<Rc<StackState>>)> = Vec::new();
    for child in &tabs.children {
        let Node::Tab(tab) = child else {
            continue;
        };
        let (page, own_stack) = match tab.children.as_slice() {
            [Node::Stack(inner)] => {
                let state = stack(inner);
                (state.container.clone(), Some(state))
            }
            children => (content(children), None),
        };
        let button = element("button", "uxide-tab");
        // The icon with its badge, above the title.
        let icon = element("span", "uxide-tab-icon");
        if !tab.icon.is_empty() {
            icon.set_inner_html(&icon_svg(&tab.icon, 24.0, 2.0));
        }
        if let Some(badge) = &tab.badge {
            let mark = element("span", "uxide-badge");
            let _ = icon.append_child(&mark);
            badge.bind(move |badge| mark.set_text_content(Some(&badge)));
        }
        let title = element("span", "");
        title.set_text_content(Some(&tab.title));
        let _ = button.append_child(&icon);
        let _ = button.append_child(&title);
        let _ = holder.append_child(&page);
        let _ = bar.append_child(&button);
        pages.push((page, button, own_stack));
    }
    let pages = Rc::new(pages);
    let select = {
        let pages = pages.clone();
        move |chosen: usize| {
            let chosen = chosen.min(pages.len().saturating_sub(1));
            for (position, (page, button, _)) in pages.iter().enumerate() {
                let shown = position == chosen;
                style(page, "display", if shown { "flex" } else { "none" });
                let _ = button.set_attribute("aria-selected", if shown { "true" } else { "false" });
            }
            ACTIVE_STACK.set(pages.get(chosen).and_then(|(_, _, stack)| stack.clone()));
        }
    };
    for (position, (_, button, _)) in pages.iter().enumerate() {
        let (select, selected) = (select.clone(), tabs.selected);
        listen(button, "click", move |_| match selected {
            Some(selected) => selected.set(position),
            None => select(position),
        });
    }
    match tabs.selected {
        Some(selected) => effect(move || select(selected.get())),
        None => select(0),
    }
    let _ = holder.append_child(&bar);
    holder
}

/// Builds a `Stack`.
pub(crate) fn build_stack(inner: &crate::Stack) -> HtmlElement {
    // A stack beside a sidebar, say: `push` goes to it.
    let state = stack(inner);
    let container = state.container.clone();
    // The one before is next again when this one goes, with a sheet for example.
    let before = ACTIVE_STACK.replace(Some(state.clone())).map(|before| Rc::downgrade(&before));
    on_cleanup(move || {
        ACTIVE_STACK.with_borrow_mut(|active| {
            if active.as_ref().is_some_and(|active| Rc::ptr_eq(active, &state)) {
                *active = before.and_then(|before| before.upgrade());
            }
        });
    });
    container
}

/// Turns the app's root element into the DOM element that shows it.
fn root(node: &Node) -> HtmlElement {
    match node {
        Node::Tabs(tabs) => late::tabs(tabs),
        Node::Stack(inner) => late::stack(inner),
        Node::Fragment(children) if children.len() == 1 => root(&children[0]),
        Node::Dynamic(dynamic) => {
            // Whole layouts that replace each other, such as one for phones
            // and one for computers.
            let region = element("div", "uxide-region");
            let (target, dynamic) = (region.clone(), dynamic.clone());
            let children_scope = RefCell::new(None);
            effect(move || {
                let Some((nodes, state)) = dynamic.render() else {
                    return;
                };
                children_scope.replace(None);
                ACTIVE_STACK.set(None);
                target.set_inner_html("");
                let ((), scope) = Scope::run(|| {
                    let shown = match nodes.as_slice() {
                        [single] => root(single),
                        many => content(many),
                    };
                    let _ = target.append_child(&shown);
                });
                children_scope.replace(Some((scope, state)));
            });
            region
        }
        other => content(std::slice::from_ref(other)),
    }
}

/// Reports how much room the app has on the page.
fn measure(app: &HtmlElement) {
    set_window_size(f64::from(app.client_width()), f64::from(app.client_height()));
    let size = document().document_element().zip(web_sys::window()).and_then(|(root, window)| {
        let look = window.get_computed_style(&root).ok()??;
        look.get_property_value("font-size").ok()?.trim_end_matches("px").parse::<f64>().ok()
    });
    if let Some(size) = size {
        set_text_scale(size / ROOT_SIZE);
    }
}

/// Whether this is a worker of [`background_job`](crate::background_job), which has
/// done its work by now and shows nothing. Called by the code `#[uxide::main]`
/// generates.
pub fn is_worker() -> bool {
    let job = crate::jobs::worker::job();
    if let Some(job) = &job {
        crate::jobs::worker::work(job);
    }
    job.is_some()
}

/// Connects the browser, so that the app's `main` can already use it. Called by
/// the code `#[uxide::main]` generates.
pub fn begin() {
    std::panic::set_hook(Box::new(|info| {
        // A panic stops WebAssembly, so say why before it does.
        let message = info.to_string();
        crate::crashes::panicked(&message);
        web_sys::console::error_1(&JsValue::from_str(&message));
        if let Some(window) = web_sys::window() {
            let _ = window.alert_with_message(&format!("Something went wrong\n\n{message}"));
        }
    }));
    // Before the app's `main`, which may create signals.
    resume();
    set_platform(Rc::new(Web));
}

/// Runs the root component once and shows it in the page: inside the element
/// with id `app` if there is one, otherwise in `<body>`.
pub fn mount(build_root: impl FnOnce() -> Node) {
    begin();

    let document = document();
    if let Some(page) = document.document_element().filter(|_| language::is_known()) {
        let _ = page.set_attribute("lang", &language());
        let _ = page.set_attribute("dir", if right_to_left() { "rtl" } else { "ltr" });
    }
    let sheet = element("style", "");
    sheet.set_text_content(Some(STYLE));
    if let Some(head) = document.head() {
        let _ = head.append_child(&sheet);
    }

    // The theme lives in its own sheet, rewritten whenever it changes.
    let themed = element("style", "");
    if let Some(head) = document.head() {
        let _ = head.append_child(&themed);
    }

    // On the page before anything is built, so that its size is known.
    let app = element("div", "uxide-app");
    let host: Option<Element> = document.get_element_by_id("app").or_else(|| document.body().map(Into::into));
    if let Some(host) = host {
        host.set_inner_html("");
        let _ = host.append_child(&app);
    }
    APP.set(Some(app.clone()));
    measure(&app);
    set_reduced_motion(wants_less_motion());

    let (shown, scope) = Scope::run(|| {
        effect(move || themed.set_text_content(Some(&theme_css())));
        let target = app.clone();
        effect(move || target.set_class_name(if wide() { "uxide-app uxide-wide" } else { "uxide-app" }));
        if let Some(window) = web_sys::window() {
            let target = app.clone();
            listen(&window, "resize", move |_| measure(&target));
            // A phone makes only this part smaller for its keyboard.
            let part = property(&window, "visualViewport");
            if let Ok(part) = part.dyn_into::<EventTarget>() {
                let (window, seen) = (window.clone(), part.clone());
                listen(&part, "resize", move |_| {
                    /// More than the bars of a browser.
                    const KEYBOARD: f64 = 150.0;
                    let number = |value: JsValue| value.as_f64().unwrap_or_default();
                    let covered = number(property(&window, "innerHeight"))
                        - number(property(&seen, "height")) * number(property(&seen, "scale")).max(1.0);
                    set_keyboard_visible(covered > KEYBOARD);
                });
            }
        }
        if let Some(query) = less_motion() {
            listen(&query, "change", |_| set_reduced_motion(wants_less_motion()));
        }
        let (page, shown) = (document.clone(), document.clone());
        listen(&page, "visibilitychange", move |_| {
            let hidden = property(&shown, "visibilityState").as_string().as_deref() == Some("hidden");
            set_app_state(if hidden { AppState::Background } else { AppState::Active });
        });
        root(&build_root())
    });
    APP_SCOPE.set(Some(scope));
    let _ = app.append_child(&shown);
    start_history();
    if cfg!(debug_assertions) && RESUMES.take() {
        // The screens are open already; what is left is to count.
        crate::platform::finish_reload();
    }
}

// ---------------------------------------------------------------------------
// The browser's history and address bar
// ---------------------------------------------------------------------------

/// The part of the browser's history this page has written: a place for each
/// entry, and which of them is current.
struct History {
    /// Tells this page's entries from those of an earlier load.
    page: String,
    places: Vec<Place>,
    now: usize,
    /// Whether a move started here is still on its way: the browser does it
    /// later, and until then nothing new may be written.
    moving: bool,
}

/// The folder the app is served from, like `/` or `/app/`: the page's `<base>`.
fn base_folder() -> String {
    let base = document().base_uri().ok().flatten().unwrap_or_default();
    let path = base.split_once("://").and_then(|(_, rest)| rest.find('/').map(|start| rest[start..].to_string()));
    let path = path.unwrap_or_else(|| "/".to_string());
    path[..=path.rfind('/').unwrap_or(0)].to_string()
}

/// The address in the browser's address bar, without the app's folder.
fn typed_address() -> String {
    let Some(location) = web_sys::window().map(|window| window.location()) else {
        return "/".to_string();
    };
    let (path, query) = (location.pathname().unwrap_or_default(), location.search().unwrap_or_default());
    let inside = path.strip_prefix(base_folder().trim_end_matches('/')).unwrap_or(&path);
    // Some hosts open the page itself.
    let inside = inside.strip_suffix("index.html").unwrap_or(inside);
    format!("{inside}{query}")
}

/// Writes the current entry, as a new one or over the old one.
fn write_entry(history: &History, new: bool) {
    let Some(browser) = web_sys::window().and_then(|window| window.history().ok()) else {
        return;
    };
    let address = &history.places[history.now].address;
    // An app without addresses still gets entries, for the back button.
    let url = (!address.is_empty()).then(|| format!("{}{}", base_folder().trim_end_matches('/'), address));
    let state = JsValue::from_str(&format!("{} {}", history.page, history.now));
    let _ = if new {
        browser.push_state_with_url(&state, "", url.as_deref())
    } else {
        browser.replace_state_with_url(&state, "", url.as_deref())
    };
}

/// Where a page leaves the state of the app for itself, while it is loaded again.
const SAVED: &str = "uxide.hot";

thread_local! {
    /// Whether this start is a hot reload.
    static RESUMES: Cell<bool> = const { Cell::new(false) };
}

/// With `uxide run web --hot`: takes over what the page before has left, and gives the page a way to
/// do the same.
fn resume() {
    if !cfg!(debug_assertions) {
        return;
    }
    let Some(window) = web_sys::window().filter(|window| {
        // `mount` begins once more.
        property(window, "uxideHot").is_truthy() && property(window, "uxideSave").is_undefined()
    }) else {
        return;
    };
    let Some(storage) = window.session_storage().ok().flatten() else { return };
    if let Ok(Some(saved)) = storage.get_item(SAVED) {
        let _ = storage.remove_item(SAVED);
        RESUMES.set(hot::resume(&saved).is_some());
    }
    let save = Closure::<dyn FnMut()>::new(move || {
        let _ = storage.set_item(SAVED, &hot::save());
    });
    let _ = js_sys::Reflect::set(&window, &"uxideSave".into(), save.as_ref());
    save.forget();
}

/// Opens the address the page was loaded with and listens for "back".
fn start_history() {
    let address = typed_address();
    HISTORY.set(None);
    if cfg!(debug_assertions) && RESUMES.get() {
        // The address names only the last of the screens that were open.
        router::restore();
    } else if address != "/" && !address.is_empty() {
        router::open_address(&address);
    }
    let page = format!("{:x}", (js_sys::Math::random() * 1e15) as u64);
    let history = History { page, places: vec![router::place()], now: 0, moving: false };
    write_entry(&history, false);
    HISTORY.set(Some(history));

    if let Some(window) = web_sys::window() {
        let back = Closure::<dyn FnMut(Event)>::new(|event: Event| {
            moved(&property(&event, "state").as_string().unwrap_or_default());
        });
        let _ = window.add_event_listener_with_callback("popstate", back.as_ref().unchecked_ref());
        // Listens for as long as the page is open.
        back.forget();
    }
}

/// The user is somewhere else in the app: brings the browser's history along.
fn follow(place: &Place) {
    HISTORY.with_borrow_mut(|history| {
        let Some(history) = history.as_mut().filter(|history| !history.moving) else {
            return;
        };
        let current = &history.places[history.now];
        if current == place {
            return;
        }
        let same_base = current.base == place.base;
        if same_base && current.address == place.address && current.screens.len() == place.screens.len() {
            // The same screen, built again.
            history.places[history.now] = place.clone();
            return;
        }
        if same_base && place.screens.len() < current.screens.len() {
            // A screen was closed: go back to the entry from before it opened.
            if let Some(entry) = history.places[..history.now].iter().rposition(|earlier| earlier == place) {
                let steps = entry as i32 - history.now as i32;
                if let Some(browser) = web_sys::window().and_then(|window| window.history().ok()) {
                    history.moving = browser.go_with_delta(steps).is_ok();
                }
            } else {
                history.places[history.now] = place.clone();
                write_entry(history, false);
            }
            return;
        }
        history.now += 1;
        history.places.truncate(history.now);
        history.places.push(place.clone());
        write_entry(history, true);
    });
}

/// The browser moved to another entry of its history.
fn moved(state: &str) {
    enum Move {
        Ours,
        To(usize, Place),
        /// An entry of an earlier load, or an address the user typed.
        Elsewhere,
    }
    let what = HISTORY.with_borrow_mut(|history| {
        let history = history.as_mut()?;
        let entry = state
            .split_once(' ')
            .filter(|(page, _)| *page == history.page)
            .and_then(|(_, entry)| entry.parse().ok())
            .filter(|entry| *entry < history.places.len());
        let ours = std::mem::take(&mut history.moving);
        Some(match entry {
            Some(entry) => {
                history.now = entry;
                if ours { Move::Ours } else { Move::To(entry, history.places[entry].clone()) }
            }
            None => Move::Elsewhere,
        })
    });
    // While the app moves, the history already is where it should be.
    let settle = |entry: Option<usize>| {
        HISTORY.with_borrow_mut(|history| {
            let Some(history) = history.as_mut() else {
                return;
            };
            history.moving = false;
            match entry {
                Some(entry) => history.places[entry] = router::place(),
                None => (history.places, history.now) = (vec![router::place()], 0),
            }
            write_entry(history, false);
        });
    };
    let hold = || {
        HISTORY.with_borrow_mut(|history| {
            if let Some(history) = history {
                history.moving = true;
            }
        });
    };
    match what {
        Some(Move::Ours) => follow(&router::place()),
        Some(Move::To(entry, place)) => {
            hold();
            router::travel(&place);
            settle(Some(entry));
        }
        Some(Move::Elsewhere) => {
            hold();
            router::open_link(&typed_address());
            settle(None);
        }
        None => {}
    }
}

/// Mounts the component passed to [`crate::launch`]. Called by the code
/// `#[uxide::main]` generates.
pub fn mount_launched() {
    if let Some(build_root) = crate::take_launched() {
        mount(build_root);
    }
}

// ---------------------------------------------------------------------------
// Platform services
// ---------------------------------------------------------------------------

struct Web;

/// Takes everything under a cover away from the keyboard and screen readers.
fn shut_under_covers() {
    let Some(app) = APP.with_borrow(Clone::clone) else {
        return;
    };
    let top = COVERS.with_borrow(|covers| covers.last().map(|(_, cover, _)| cover.clone()));
    let children = app.children();
    for child in (0..children.length()).filter_map(|index| children.item(index)) {
        let is_open = top.as_ref().is_none_or(|top| **top == child || child.class_list().contains("uxide-over"));
        let _ = if is_open { child.remove_attribute("inert") } else { child.set_attribute("inert", "") };
    }
}

impl Platform for Web {
    fn push(&self, title: String, build: BuildScreen) {
        let Some(stack) = ACTIVE_STACK.with_borrow(Clone::clone) else {
            self.show_error("`push` needs a `Stack`: wrap the screen (or the tab's content) in `Stack { ... }`.");
            return;
        };
        let (pushed, scope) = Scope::run(|| {
            let (header, node) = Header::build(title, build);
            screen(stack.header.then_some(header), &[node], true)
        });
        let _ = stack.container.append_child(&pushed);
        stack.pushed.borrow_mut().push((pushed, scope));
    }

    fn replace(&self, title: String, build: BuildScreen) {
        let Some(stack) = ACTIVE_STACK.with_borrow(Clone::clone) else {
            self.show_error("`replace` needs a `Stack`: wrap the screen (or the tab's content) in `Stack { ... }`.");
            return;
        };
        let (fresh, scope) = Scope::run(|| {
            let (header, node) = Header::build(title, build);
            screen(stack.header.then_some(header), &[node], false)
        });
        stack.container.set_inner_html("");
        let _ = stack.container.append_child(&fresh);
        // The new screen is the only one; the old ones' effects stop here.
        let old = (std::mem::take(&mut *stack.pushed.borrow_mut()), stack.replaced.replace(Some(scope)));
        drop(old);
    }

    fn cover(&self, id: u64, content: BuildScreen) {
        // While the app is being built there is nothing to cover yet.
        let Some(app) = APP.with_borrow(Clone::clone) else {
            return self.timeout(0, Box::new(move || Web.cover(id, content)));
        };
        let (cover, scope) = Scope::run(|| screen(None, &[content()], false));
        let _ = cover.class_list().add_1("uxide-cover");
        let _ = app.append_child(&cover);
        COVERS.with_borrow_mut(|covers| covers.push((id, cover, scope)));
        shut_under_covers();
    }

    fn uncover(&self, id: u64) {
        let gone = COVERS.with_borrow_mut(|covers| {
            let position = covers.iter().position(|(own, ..)| *own == id)?;
            Some(covers.remove(position))
        });
        if let Some((_, cover, scope)) = gone {
            cover.remove();
            drop(scope);
            shut_under_covers();
        }
    }

    fn sheet(&self, id: u64, over_cover: bool, content: BuildScreen) {
        let Some(app) = APP.with_borrow(Clone::clone) else {
            return;
        };
        let scrim = element("div", if over_cover { "uxide-scrim uxide-over" } else { "uxide-scrim" });
        let (panel, scope) = Scope::run(|| {
            let panel = element("div", "uxide-sheet");
            let _ = panel.append_child(&build(&content()));
            // A click on the dimmed area closes the sheet; one inside does not.
            listen(&panel, "click", |event| event.stop_propagation());
            listen(&scrim, "click", move |_| {
                crate::sheets::close_by_user(id);
            });
            panel
        });
        let _ = scrim.append_child(&panel);
        let _ = app.append_child(&scrim);
        SHEETS.with_borrow_mut(|sheets| sheets.push((id, scrim, scope)));
        shut_under_covers();
    }

    fn dismiss_sheet(&self, id: u64) {
        let closed = SHEETS.with_borrow_mut(|sheets| {
            let position = sheets.iter().position(|(own, ..)| *own == id)?;
            Some(sheets.remove(position))
        });
        if let Some((_, scrim, scope)) = closed {
            scrim.remove();
            drop(scope);
        }
    }

    fn timeout(&self, milliseconds: u32, done: Box<dyn FnOnce()>) {
        if let Some(window) = web_sys::window() {
            let fire = Closure::once_into_js(done);
            let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(
                fire.unchecked_ref(),
                milliseconds.min(i32::MAX as u32) as i32,
            );
        }
    }

    fn frame(&self, done: Box<dyn FnOnce(f64)>) {
        if let Some(window) = web_sys::window() {
            let _ = window.request_animation_frame(Closure::once_into_js(done).unchecked_ref());
        }
    }

    fn now(&self) -> f64 {
        // The user can change the clock of `Date`.
        web_sys::window().and_then(|window| window.performance()).map_or_else(js_sys::Date::now, |clock| clock.now())
    }

    fn timestamp(&self) -> f64 {
        js_sys::Date::now()
    }

    fn local_time(&self, at: Option<f64>) -> String {
        let moment = js_sys::Date::new(&JsValue::from_f64(at.unwrap_or_else(js_sys::Date::now)));
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}",
            moment.get_full_year(),
            moment.get_month() + 1,
            moment.get_date(),
            moment.get_hours(),
            moment.get_minutes()
        )
    }

    fn locale(&self) -> String {
        web_sys::window()
            .and_then(|window| property(&property(&window, "navigator"), "language").as_string())
            .unwrap_or_else(|| "en".to_string())
    }

    fn share(&self, text: &str) {
        // `navigator.share({ text })` where the browser has it; the clipboard otherwise.
        let Some(window) = web_sys::window() else {
            return;
        };
        let navigator = property(&window, "navigator");
        match property(&navigator, "share").dyn_into::<js_sys::Function>() {
            Ok(share) => {
                let data = js_sys::Object::new();
                let _ = js_sys::Reflect::set(&data, &JsValue::from_str("text"), &JsValue::from_str(text));
                let _ = share.call1(&navigator, &data);
            }
            Err(_) => self.clipboard_set(text),
        }
    }

    fn pop(&self) {
        let Some(stack) = ACTIVE_STACK.with_borrow(Clone::clone) else {
            return;
        };
        let top = stack.pushed.borrow_mut().pop();
        if let Some((screen, scope)) = top {
            screen.remove();
            drop(scope);
        }
    }

    fn pop_to_root(&self) {
        let Some(stack) = ACTIVE_STACK.with_borrow(Clone::clone) else {
            return;
        };
        let pushed = std::mem::take(&mut *stack.pushed.borrow_mut());
        for (screen, scope) in pushed {
            screen.remove();
            drop(scope);
        }
    }

    fn place_changed(&self, place: &Place) {
        follow(place);
    }

    fn http(&self, wanted: Request, done: HttpDone) {
        let Ok(request) = XmlHttpRequest::new() else {
            done(Err("This browser cannot make requests".into()));
            return;
        };
        if request.open(&wanted.method, &wanted.url).is_err() {
            done(Err(format!("Not a valid address: {}", wanted.url)));
            return;
        }
        request.set_response_type(XmlHttpRequestResponseType::Arraybuffer);
        for (name, value) in &wanted.headers {
            // A browser sends these itself and refuses to let a page set them.
            let own = ["origin", "host", "user-agent", "referer", "cookie", "content-length", "connection"];
            if !own.contains(&name.to_ascii_lowercase().as_str()) {
                let _ = request.set_request_header(name, value);
            }
        }
        let done = Rc::new(Cell::new(Some(done)));

        let (finished, answer) = (done.clone(), request.clone());
        let loaded = Closure::once_into_js(move || {
            if let Some(done) = finished.take() {
                let body = answer.response().map(|body| js_sys::Uint8Array::new(&body).to_vec()).unwrap_or_default();
                let headers = answer.get_all_response_headers().unwrap_or_default();
                let headers = headers.lines().filter_map(|line| line.split_once(": "));
                done(Ok(Response {
                    status: answer.status().unwrap_or(0),
                    body,
                    headers: headers.map(|(name, value)| (name.to_string(), value.to_string())).collect(),
                }));
            }
        });
        let failed = Closure::once_into_js(move || {
            if let Some(done) = done.take() {
                done(Err("Could not reach the server".into()));
            }
        });
        request.set_onload(Some(loaded.unchecked_ref()));
        request.set_onerror(Some(failed.unchecked_ref()));
        let _ = match &wanted.body {
            Some(body) => request.send_with_opt_u8_array(Some(body)),
            None => request.send(),
        };
    }

    fn dialog(&self, dialog: &Dialog, confirmed: Option<Confirmed>) {
        let Some(window) = web_sys::window() else {
            return;
        };
        // Nobody can answer the one of the browser in a test.
        let is_own = dialog.action.is_some() || dialog.cancel.is_some() || dialog.destructive;
        if is_own || crate::testing::is_running() {
            return own_dialog(dialog, confirmed);
        }
        let Dialog { title, message, .. } = dialog;
        let text = format!("{title}\n\n{message}");
        match confirmed {
            Some(confirmed) => {
                if window.confirm_with_message(&text).unwrap_or(false) {
                    confirmed();
                }
            }
            None => {
                let _ = window.alert_with_message(&text);
            }
        }
    }

    fn storage_get(&self, key: &str) -> Option<String> {
        web_sys::window()?.local_storage().ok()??.get_item(key).ok()?
    }

    fn storage_set(&self, key: &str, value: Option<&str>) {
        let storage = web_sys::window().and_then(|window| window.local_storage().ok().flatten());
        if let Some(storage) = storage {
            let _ = match value {
                Some(value) => storage.set_item(key, value),
                None => storage.remove_item(key),
            };
        }
    }

    fn open_url(&self, url: &str) {
        if let Some(window) = web_sys::window() {
            let _ = window.open_with_url_and_target(url, "_blank");
        }
    }

    fn clipboard_set(&self, text: &str) {
        // `navigator.clipboard.writeText(text)`, where the browser has it.
        let Some(window) = web_sys::window() else {
            return;
        };
        let clipboard = property(&property(&window, "navigator"), "clipboard");
        if let Ok(write) = property(&clipboard, "writeText").dyn_into::<js_sys::Function>() {
            let _ = write.call1(&clipboard, &JsValue::from_str(text));
        }
    }

    fn reload(&self) {
        if let Some(window) = web_sys::window() {
            let _ = window.location().reload();
        }
    }

    fn asset(&self, path: &str) -> String {
        let base = document().base_uri().ok().flatten().unwrap_or_default();
        // The base is a folder, whatever address the app is at.
        format!("{}/assets/{path}", base.rsplit_once('/').map_or("", |(folder, _)| folder))
    }

    fn env(&self, name: &str) -> Option<String> {
        let window = web_sys::window()?;
        property(&property(&window, "uxideEnv"), name).as_string()
    }

    fn hide_keyboard(&self) {
        if let Some(field) = document().active_element().and_then(|field| field.dyn_into::<HtmlElement>().ok()) {
            let _ = field.blur();
        }
    }

    fn haptic(&self) {
        // `navigator.vibrate(30)`, on the devices that can. With 10 the motor of many phones
        // has hardly begun to turn: somebody felt only every second one.
        let Some(window) = web_sys::window() else {
            return;
        };
        let navigator = property(&window, "navigator");
        if let Ok(vibrate) = property(&navigator, "vibrate").dyn_into::<js_sys::Function>() {
            let _ = vibrate.call1(&navigator, &JsValue::from_f64(30.0));
        }
    }

    fn native_call(&self, call: NativeCall) -> Cancel {
        let NativeCall { js: module, function, arguments, events, reply, .. } = call;
        // `uxide.js`, a part of every generated page, finds the module.
        let host = web_sys::window().map(|window| property(&window, "uxide")).unwrap_or(JsValue::UNDEFINED);
        let Ok(start) = property(&host, "call").dyn_into::<js_sys::Function>() else {
            reply(r#"{"Err":"this page was made without uxide.js"}"#);
            return Box::new(|| {});
        };
        let own = words();
        let known = js_sys::Object::new();
        for (name, word) in [("cancel", own.cancel), ("ok", own.ok)] {
            let _ = js_sys::Reflect::set(&known, &JsValue::from_str(name), &JsValue::from_str(&word));
        }
        let _ = js_sys::Reflect::set(&host, &JsValue::from_str("words"), &known);
        let answered = {
            let reply = move |answer: String| reply(&answer);
            // One answer frees the closure; events keep it until cancelled.
            if events { Closure::<dyn Fn(String)>::new(reply).into_js_value() } else { Closure::once_into_js(reply) }
        };
        let arguments = js_sys::Array::from_iter([
            JsValue::from_str(module),
            JsValue::from_str(function),
            JsValue::from_str(&arguments),
            JsValue::from_bool(events),
            answered,
        ]);
        let cancel = start.apply(&host, &arguments).ok();
        Box::new(move || {
            if let Some(Ok(cancel)) = cancel.map(|cancel| cancel.dyn_into::<js_sys::Function>()) {
                let _ = cancel.call0(&JsValue::UNDEFINED);
            }
        })
    }

    fn show_error(&self, message: &str) {
        self.dialog(&Dialog::new("Something went wrong").message(message), None);
    }
}

// ---------------------------------------------------------------------------
// Elements
// ---------------------------------------------------------------------------

/// Shows a dialog with buttons of its own, which the browser's `confirm`
/// does not have.
fn own_dialog(dialog: &Dialog, confirmed: Option<Confirmed>) {
    const CONFIRMED: &str = "confirmed";
    let panel: HtmlDialogElement = element("dialog", "uxide-dialog").unchecked_into();
    let title = element("h2", "");
    title.set_text_content(Some(&dialog.title));
    let _ = panel.append_child(&title);
    if !dialog.message.is_empty() {
        let message = element("p", "");
        message.set_text_content(Some(&dialog.message));
        let _ = panel.append_child(&message);
    }
    // The browser closes the dialog with the value of the button.
    let form = element("form", "");
    let _ = form.set_attribute("method", "dialog");
    let button = |label: Option<&String>, usual: &str, value: &str| {
        let button = element("button", "uxide-button");
        button.set_text_content(Some(label.map_or(usual, String::as_str)));
        let _ = button.set_attribute("value", value);
        let _ = form.append_child(&button);
        button
    };
    if confirmed.is_some() {
        button(dialog.cancel.as_ref(), &words().cancel, "");
    }
    let action = button(dialog.action.as_ref(), &words().ok, CONFIRMED);
    if dialog.destructive {
        let _ = action.class_list().add_1("uxide-destructive");
    }
    let _ = panel.append_child(&form);
    let closed = panel.clone();
    let done = Closure::once_into_js(move || {
        closed.remove();
        if let Some(confirmed) = confirmed.filter(|_| closed.return_value() == CONFIRMED) {
            confirmed();
        }
    });
    let _ = panel.add_event_listener_with_callback("close", done.unchecked_ref());
    if let Some(body) = document().body() {
        let _ = body.append_child(&panel);
        let _ = panel.show_modal();
    }
}

/// What a container element asks for, whichever kind it is.
struct Surface<'a> {
    class: &'static str,
    children: &'a [Node],
    padding: Edges,
    gap: f64,
    align: Align,
    justify: Justify,
    background: &'a Option<Prop<Fill>>,
    /// The radius of the upper and of the lower corners.
    corners: (f64, f64),
    borders: Edges,
    border_color: &'a Option<Prop<Color>>,
    shadow: f64,
    wrap: bool,
    animate_layout: Option<f64>,
    on_click: &'a Option<Rc<dyn Fn()>>,
    disabled: &'a Option<Prop<bool>>,
    on_long_press: &'a Option<Rc<dyn Fn()>>,
    on_drag: &'a Option<Rc<dyn Fn(Drag)>>,
    on_pinch: &'a Option<Rc<dyn Fn(Pinch)>>,
    refresh: &'a Refresh,
    scrolling: &'a Scrolling,
}

/// Fills in a [`Surface`] from a `View`, `Row` or `ScrollView`.
macro_rules! container_of {
    ($class:literal, $element:expr) => {
        container(Surface {
            class: $class,
            children: &$element.children,
            padding: $element.padding.edges(),
            gap: $element.gap,
            align: $element.align,
            justify: $element.justify,
            background: &$element.background,
            corners: $element.corners(),
            borders: $element.border_edges(),
            shadow: $element.shadow,
            wrap: $element.wrap,
            animate_layout: $element.animate_layout,
            border_color: &$element.border_color,
            on_click: &$element.on_click,
            disabled: &$element.disabled,
            on_long_press: &$element.on_long_press,
            on_drag: &$element.on_drag,
            on_pinch: &$element.on_pinch,
            refresh: &$element.refresh,
            scrolling: &$element.scrolling,
        })
    };
}

/// Builds a container: a flex box with its children.
fn container(settings: Surface) -> HtmlElement {
    let native = element("div", settings.class);
    let Edges { top, bottom, start, end } = settings.padding;
    if settings.padding != Edges::default() {
        style(&native, "padding-block", &format!("{top}px {bottom}px"));
        style(&native, "padding-inline", &format!("{start}px {end}px"));
    }
    if settings.gap > 0.0 {
        style(&native, "gap", &pixels(settings.gap));
    }
    style(
        &native,
        "align-items",
        match settings.align {
            // As on the phones, where lines cannot stretch what is in them.
            Align::Stretch if settings.wrap => "flex-start",
            Align::Stretch => "stretch",
            Align::Start => "flex-start",
            Align::Center => "center",
            Align::End => "flex-end",
        },
    );
    style(
        &native,
        "justify-content",
        match settings.justify {
            Justify::Start => "flex-start",
            Justify::Center => "center",
            Justify::End => "flex-end",
            Justify::SpaceBetween => "space-between",
        },
    );
    if let Some(background) = settings.background {
        let target = native.clone();
        background.bind(move |fill| {
            let (color, picture) = match fill {
                Fill::Color(color) => (css_color(color), "none".to_string()),
                Fill::Gradient(gradient) => ("transparent".to_string(), css_gradient(&gradient)),
            };
            style(&target, "background-color", &color);
            style(&target, "background-image", &picture);
            // Over the border too, or it would start again there.
            style(&target, "background-origin", "border-box");
        });
    }
    let (above, below) = settings.corners;
    if above > 0.0 || below > 0.0 {
        style(&native, "border-radius", &format!("{above}px {above}px {below}px {below}px"));
        style(&native, "overflow", "hidden");
    }
    if let Some(time) = settings.animate_layout {
        let _ = native.set_attribute("data-glide", &time.to_string());
    }
    if settings.wrap {
        style(&native, "flex-wrap", "wrap");
    }
    if settings.shadow > 0.0 {
        let shadow = settings.shadow;
        style(&native, "box-shadow", &format!("0 {}px {}px rgb(0 0 0 / .2)", shadow / 2.0, shadow * 2.0));
    }
    if settings.borders != Edges::default() {
        let Edges { top, bottom, start, end } = settings.borders;
        style(&native, "border-style", "solid");
        style(&native, "border-block-width", &format!("{top}px {bottom}px"));
        style(&native, "border-inline-width", &format!("{start}px {end}px"));
        let target = native.clone();
        let color = settings.border_color.clone().unwrap_or(Prop::Static(Color::Separator));
        color.bind(move |color| style(&target, "border-color", &css_color(color)));
    }
    if let Some(on_click) = settings.on_click.clone() {
        let _ = native.class_list().add_1("uxide-tappable");
        // A tap belongs to the innermost tappable container, as on the phones.
        listen(&native, "click", {
            let on_click = on_click.clone();
            move |event| {
                event.stop_propagation();
                on_click();
            }
        });
        // The keys that press a button, when it is this one that has the focus.
        let _ = native.set_attribute("tabindex", "0");
        let own = native.clone();
        listen(&native, "keydown", move |event| {
            let key = property(&event, "key").as_string().unwrap_or_default();
            if (key == "Enter" || key == " ") && event.target().as_ref() == Some(own.as_ref()) {
                event.prevent_default();
                on_click();
            }
        });
    }
    if let Some(disabled) = settings.disabled {
        let target = native.clone();
        disabled.bind(move |disabled| {
            let _ = target.set_attribute("aria-disabled", &disabled.to_string());
        });
    }
    if let Some(held) = settings.on_long_press.clone() {
        listen_to_long_press(&native, held);
    }
    if let Some(dragged) = settings.on_drag.clone() {
        listen_to_drag(&native, dragged);
    }
    if let Some(pinched) = settings.on_pinch.clone() {
        listen_to_pinch(&native, pinched);
    }
    for child in settings.children {
        let _ = native.append_child(&build(child));
    }
    add_refresh(&native, settings.refresh);
    follow_scrolling(&native, settings.scrolling, |_| None);
    // A button is read as one thing, so it must not hide another one inside it.
    if settings.on_click.is_some() {
        let has_controls = native.query_selector("button, input, textarea, [role=button]").ok().flatten().is_some();
        let _ = native.set_attribute("role", if has_controls { "group" } else { "button" });
    }
    native
}

// ---------------------------------------------------------------------------
// Lists
// ---------------------------------------------------------------------------

/// Rows kept beyond the visible ones, so scrolling never shows a gap.
const SPARE_ROWS: usize = 8;
/// Used until a real row has been measured.
const ASSUMED_ROW_HEIGHT: f64 = 44.0;
/// Used until the list has a size on the page.
const ASSUMED_LIST_HEIGHT: f64 = 900.0;
/// Browsers give up on elements taller than a few million pixels, so a longer
/// list is squeezed into this height and scrolls proportionally.
const TALLEST_LIST: f64 = 8_000_000.0;

/// The reusable rows of a list.
struct RowPool {
    count: usize,
    row_height: f64,
    rows: Vec<(Signal<usize>, HtmlElement)>,
    /// Own the rows' effects and listeners.
    scopes: Vec<Scope>,
    /// The position of the first row, and how many rows are in use.
    first: usize,
    shown: usize,
    /// How far from the start of the list the first row is.
    start: f64,
    /// The row that is being moved, and where it would go.
    moving: Option<(usize, usize)>,
}

impl RowPool {
    /// Whether the list is too long to give every row its height.
    fn is_squeezed(&self) -> bool {
        self.count as f64 * self.row_height > TALLEST_LIST
    }

    /// How much scrolling a row takes that is not there to be measured.
    fn step(&self) -> f64 {
        self.row_height.min(TALLEST_LIST / self.count.max(1) as f64)
    }

    /// How high the rows are that are there; empty before the list is on the page.
    fn heights(&self) -> Vec<f64> {
        let shown = self.rows.iter().take(self.shown);
        let heights: Vec<_> = shown.map(|(_, element)| element.get_bounding_client_rect().height()).collect();
        if heights.iter().sum::<f64>() > 0.0 { heights } else { Vec::new() }
    }

    /// How far from the start of the list a row is, counted from those with
    /// known heights.
    fn place_of(&self, position: usize, heights: &[f64]) -> f64 {
        if self.is_squeezed() || heights.is_empty() {
            return position as f64 * self.step();
        }
        let end = self.first + heights.len();
        if position < self.first {
            // All of them share the room that is there.
            self.start * position as f64 / self.first as f64
        } else {
            let known: f64 = heights.iter().take(position - self.first).sum();
            self.start + known + position.saturating_sub(end) as f64 * self.step()
        }
    }

    /// The row that is so far from the start.
    fn row_at(&self, place: f64, heights: &[f64]) -> usize {
        if self.is_squeezed() || heights.is_empty() {
            return (place / self.step()) as usize;
        }
        if place < self.start {
            return (place / self.start * self.first as f64) as usize;
        }
        let mut left = place - self.start;
        for (offset, height) in heights.iter().enumerate() {
            if left < *height {
                return self.first + offset;
            }
            left -= height;
        }
        self.first + heights.len() + (left / self.step()) as usize
    }

    /// The item that is shown at a position.
    fn item_at(&self, position: usize) -> usize {
        self.moving.map_or(position, |(from, to)| moved_index(position, to, from))
    }

    /// The row at a position, if there is one now.
    fn row(&self, position: usize) -> Option<&HtmlElement> {
        let offset = position.checked_sub(self.first).filter(|offset| *offset < self.shown)?;
        self.rows.get(offset).map(|(_, element)| element)
    }

    /// The position of the row in which something happened.
    fn position_of(&self, event: &Event) -> Option<usize> {
        let target = event.target()?.dyn_into::<web_sys::Node>().ok()?;
        let inside = |(_, element): &(Signal<usize>, HtmlElement)| element.contains(Some(&target));
        self.rows.iter().take(self.shown).position(inside).map(|offset| self.first + offset)
    }
}

pub(crate) fn build_list(list: &List) -> HtmlElement {
    let native = element("div", "uxide-col uxide-fill uxide-scroll");
    // The rows are kept in place below; a browser would do it once more.
    style(&native, "overflow-anchor", "none");
    // Empty blocks above and below the rows stand in for the rows not shown.
    let above = element("div", "");
    let holder = element("div", "uxide-col");
    let below = element("div", "");
    for part in [&above, &holder, &below] {
        let _ = native.append_child(part);
    }

    let pool = Rc::new(RefCell::new(RowPool {
        count: 0,
        row_height: ASSUMED_ROW_HEIGHT,
        rows: Vec::new(),
        scopes: Vec::new(),
        first: 0,
        shown: 0,
        start: 0.0,
        moving: None,
    }));
    if let Some(points) = list.row_padding {
        style(&holder, "--uxide-row-space", &pixels(points));
    }
    match list.separators {
        None | Some(Separators::Usual) => {}
        Some(Separators::None) => style(&holder, "--uxide-line", "none"),
        Some(Separators::Inset(start)) => style(&holder, "--uxide-line-start", &pixels(start)),
    }
    let (row, on_select, on_swipe) = (list.row.clone(), list.on_select.clone(), list.on_swipe.clone());
    add_refresh(&native, &list.refresh);

    // Points the pooled rows at the items that are in view right now.
    let is_movable = list.on_move.is_some();
    let update: Rc<dyn Fn()> = {
        let (native, pool, above) = (native.clone(), pool.clone(), above.clone());
        Rc::new(move || {
            let mut pool = pool.borrow_mut();
            let count = pool.count;

            let heights = pool.heights();
            if !heights.is_empty() {
                pool.row_height = heights.iter().sum::<f64>() / heights.len() as f64;
            }
            let viewport = match f64::from(native.client_height()) {
                height if height > 0.0 => height,
                _ => ASSUMED_LIST_HEIGHT,
            };

            let scroll = f64::from(native.scroll_top()).max(0.0);
            let top = pool.row_at(scroll, &heights);

            // Build more rows only if the list got room for them, or has a place
            // where they are lower than elsewhere.
            let mut wanted = count.min((viewport / pool.row_height).ceil() as usize + SPARE_ROWS);
            loop {
                while pool.rows.len() < wanted {
                    let position = pool.rows.len();
                    let ((index, element), scope) = Scope::run(|| {
                        let index = signal(position);
                        let element = element("div", "uxide-list-row");
                        if is_movable {
                            let _ = element.set_attribute("tabindex", "0");
                            let _ = element.set_attribute("aria-keyshortcuts", "Alt+ArrowUp Alt+ArrowDown");
                        }
                        if let Some(row) = &row {
                            let content = build(&row(index));
                            let _ = element.append_child(&content);
                            if let Some((name, handler)) = &on_swipe {
                                let handler = handler.clone();
                                let swiped = Rc::new(move || handler(index.get_untracked()));
                                listen_to_swipe(&element, &content, name, swiped);
                            }
                        }
                        if let Some(on_select) = on_select.clone() {
                            let _ = element.class_list().add_1("uxide-tappable");
                            listen(&element, "click", move |_| on_select(index.get_untracked()));
                        }
                        (index, element)
                    });
                    let _ = holder.append_child(&element);
                    pool.rows.push((index, element));
                    pool.scopes.push(scope);
                }

                let shown = pool.rows.len().min(count);
                let first = top.saturating_sub(SPARE_ROWS / 2).min(count - shown);
                for (offset, (index, element)) in pool.rows.iter().enumerate() {
                    if offset < shown {
                        let item = pool.item_at(first + offset);
                        if index.get_untracked() != item {
                            index.set(item);
                        }
                        style(element, "display", "");
                        if is_movable {
                            // Its place stays free for the row that is moved.
                            let is_free = pool.moving.is_some_and(|(_, to)| to == first + offset);
                            style(element, "visibility", if is_free { "hidden" } else { "" });
                        }
                    } else {
                        style(element, "display", "none");
                    }
                }
                let high: Vec<f64> = {
                    let rows = pool.rows.iter().take(shown);
                    rows.map(|(_, element)| element.get_bounding_client_rect().height()).collect()
                };
                let is_exact = !heights.is_empty() && !pool.is_squeezed();
                let mut start = pool.place_of(first, &heights);
                // The rows that came in above are as high as they are, not as was
                // guessed: what the user looks at stays where it is.
                if is_exact && first < pool.first && pool.first - first < shown {
                    start = pool.start - high.iter().take(pool.first - first).sum::<f64>();
                }
                // The first row is at the start, and nothing is before it.
                let place = match first {
                    0 => 0.0,
                    _ if start <= 0.0 => first as f64 * pool.step(),
                    _ => start,
                };
                style(&above, "height", &pixels(place));
                style(&below, "height", &pixels((count - first - shown) as f64 * pool.step()));
                let scroll = scroll + place - start;
                if place != start {
                    native.set_scroll_top(scroll.round() as i32);
                }
                let high: f64 = high.iter().sum();
                let is_covered = high <= 0.0 || pool.is_squeezed() || place + high >= scroll + viewport;
                if is_covered || first + shown >= count {
                    (pool.first, pool.shown, pool.start) = (first, shown, place);
                    break;
                }
                wanted = count.min(wanted + SPARE_ROWS);
            }
        })
    };

    {
        let (pool, update) = (pool.clone(), update.clone());
        list.count.bind(move |count| {
            pool.borrow_mut().count = count;
            update();
        });
    }
    let (rows, look, view) = (pool.clone(), update.clone(), native.clone());
    follow_scrolling(&native, &list.scrolling, move |row| {
        let guess = || {
            let pool = rows.borrow();
            pool.place_of(row, &pool.heights())
        };
        // How far below the upper edge of the list the row is, if it is there.
        let off = || {
            let top = rows.borrow().row(row)?.get_bounding_client_rect().top();
            Some(top - view.get_bounding_client_rect().top())
        };
        if let Some(off) = off() {
            return Some(f64::from(view.scroll_top()) + off);
        }
        // Rows that were never shown may be higher than the others, so the way
        // is known only there: go, look, and go again until nothing moves.
        const TRIES: usize = 20;
        let mut goal = guess();
        for _ in 0..TRIES {
            view.set_scroll_top(goal.round() as i32);
            // The second look knows how high the rows are that the first one brought.
            look();
            look();
            goal = match off() {
                Some(off) if off.abs() < 1.0 => break,
                Some(off) => f64::from(view.scroll_top()) + off,
                None => guess(),
            };
        }
        Some(goal)
    });
    {
        let update = update.clone();
        listen(&native, "scroll", move |_| update());
    }
    if let Some(on_move) = list.on_move.clone() {
        let _ = native.class_list().add_1("uxide-held");
        RowMoving { native: native.clone(), above, pool, update: update.clone(), on_move, lift: Rc::default() }
            .listen();
    }
    // Once more when the list is on the page and has a real size.
    if let Some(window) = web_sys::window() {
        let later = Closure::once_into_js(move || update());
        let _ = window.set_timeout_with_callback(later.unchecked_ref());
    }
    native
}

/// A row of a list that follows a finger or the mouse. The list shows the others
/// in their new order meanwhile; the app learns of it at the end.
#[derive(Clone)]
struct RowMoving {
    native: HtmlElement,
    /// The block above the rows. Places in the list are counted from its start.
    above: HtmlElement,
    pool: Rc<RefCell<RowPool>>,
    update: Rc<dyn Fn()>,
    on_move: Rc<dyn Fn(usize, usize)>,
    lift: Rc<RefCell<Option<Lift>>>,
}

/// The picture of the row that is moved.
struct Lift {
    ghost: HtmlElement,
    height: f64,
    /// Where the pointer took it, from its upper edge.
    grab: f64,
    /// Where the pointer was at first and is now, on the screen.
    start: f64,
    now: f64,
}

/// How long a moved row and those around it glide, in milliseconds.
const ROW_GLIDE: u32 = 150;

impl RowMoving {
    fn listen(self) {
        const SLOP: f64 = 8.0;
        const HOLD_TIME: u32 = 400;
        /// What has an own use for a mouse that moves.
        const OWN_USE: &str = "input, textarea, select, .uxide-swipe";
        let native = self.native.clone();
        // Where it began, at which row, and whether with a finger.
        let press = Rc::new(Cell::new(None::<(Point, usize, bool)>));
        let touch = Rc::new(Cell::new(0_u32));
        {
            let (this, press, touch) = (self.clone(), press.clone(), touch.clone());
            listen(&native, "pointerdown", move |event| {
                touch.set(touch.get() + 1);
                press.set(None);
                let target = event.target().and_then(|target| target.dyn_into::<web_sys::Element>().ok());
                let has_own_use = target.is_some_and(|target| target.closest(OWN_USE).ok().flatten().is_some());
                let is_main = property(&event, "button").as_f64() == Some(0.0) && is_first_finger(&event);
                let position = this.pool.borrow().position_of(&event);
                let Some(position) = position.filter(|_| is_main && !has_own_use) else {
                    return;
                };
                let place = pointer(&event);
                press.set(Some((place, position, is_touch(&event))));
                if is_touch(&event) {
                    let (this, press, touch, mine) = (this.clone(), press.clone(), touch.clone(), touch.get());
                    crate::after(HOLD_TIME, move || {
                        if touch.get() == mine {
                            press.set(None);
                            this.lift(position, place.y);
                            keep_pointer(&this.native, &event);
                        }
                    });
                }
            });
        }
        {
            let (this, press, touch) = (self.clone(), press.clone(), touch.clone());
            listen(&native, "pointermove", move |event| {
                let now = pointer(&event);
                if let Some((from, position, is_finger)) = press.get()
                    && (now.x - from.x).hypot(now.y - from.y) > SLOP
                {
                    press.set(None);
                    touch.set(touch.get() + 1);
                    // A finger that has not rested scrolls.
                    if !is_finger {
                        this.lift(position, from.y);
                        keep_pointer(&this.native, &event);
                    }
                }
                this.follow(Some(now.y));
            });
        }
        for unwanted in ["touchmove", "contextmenu", "dragstart"] {
            let lift = self.lift.clone();
            listen(&native, unwanted, move |event| {
                if lift.borrow().is_some() || unwanted == "dragstart" {
                    event.prevent_default();
                }
            });
        }
        for end in ["pointerup", "pointercancel"] {
            let (this, press, touch) = (self.clone(), press.clone(), touch.clone());
            listen(&native, end, move |event| {
                touch.set(touch.get() + 1);
                press.set(None);
                this.land(event.type_() == "pointerup");
            });
        }
        listen(&native, "keydown", move |event| {
            let is_up = match property(&event, "key").as_string().as_deref() {
                Some("ArrowUp") => true,
                Some("ArrowDown") => false,
                _ => return,
            };
            let Some(from) = self.pool.borrow().position_of(&event) else {
                return;
            };
            if property(&event, "altKey").as_bool() != Some(true) || self.pool.borrow().moving.is_some() {
                return;
            }
            event.prevent_default();
            let to = if is_up { from.checked_sub(1) } else { Some(from + 1) };
            let Some(to) = to.filter(|to| *to < self.pool.borrow().count) else {
                return;
            };
            (self.on_move)(from, to);
            // The row at the new place shows the item now.
            let row = self.pool.borrow().row(to).cloned();
            if let Some(row) = row {
                let _ = row.focus();
            }
        });
    }

    fn lift(&self, position: usize, start: f64) {
        let row = {
            let pool = self.pool.borrow();
            pool.row(position).filter(|_| pool.moving.is_none()).cloned()
        };
        let Some((row, Ok(ghost))) = row.map(|row| {
            let ghost = row.clone_node_with_deep(true).map(|ghost| ghost.unchecked_into::<HtmlElement>());
            (row, ghost)
        }) else {
            return;
        };
        let area = row.get_bounding_client_rect();
        let _ = ghost.class_list().add_1("uxide-lifted");
        let _ = ghost.set_attribute("aria-hidden", "true");
        style(&ghost, "width", &pixels(area.width()));
        style(&ghost, "height", &pixels(area.height()));
        let _ = self.native.append_child(&ghost);
        // An element around the list may have moved the origin.
        let origin = ghost.get_bounding_client_rect();
        style(&ghost, "left", &pixels(area.left() - origin.left()));
        style(&ghost, "top", &pixels(area.top() - origin.top()));
        let lift = Lift { ghost, height: area.height(), grab: start - area.top(), start, now: start };
        self.lift.replace(Some(lift));
        self.pool.borrow_mut().moving = Some((position, position));
        (self.update)();
        self.clone().scroll_along();
    }

    /// Scrolls while the row is held at an edge of the list.
    fn scroll_along(self) {
        const EDGE: f64 = 40.0;
        const STEP: i32 = 8;
        let Some(now) = self.lift.borrow().as_ref().map(|lift| lift.now) else {
            return;
        };
        let area = self.native.get_bounding_client_rect();
        let step = match now {
            now if now < area.top() + EDGE => -STEP,
            now if now > area.bottom() - EDGE => STEP,
            _ => 0,
        };
        if step != 0 {
            self.native.set_scroll_top(self.native.scroll_top() + step);
            (self.update)();
            self.follow(None);
        }
        crate::after(16, move || self.scroll_along());
    }

    /// Moves the picture to the pointer and makes room for it in the list.
    fn follow(&self, now: Option<f64>) {
        let (height, top) = match &mut *self.lift.borrow_mut() {
            Some(lift) => {
                lift.now = now.unwrap_or(lift.now);
                style(&lift.ghost, "transform", &format!("translateY({}px)", lift.now - lift.start));
                (lift.height, lift.now - lift.grab)
            }
            None => return,
        };
        let origin = f64::from(self.above.offset_top());
        let top = top - self.native.get_bounding_client_rect().top() + f64::from(self.native.scroll_top());
        let limit = self.pool.borrow().shown;
        for _ in 0..limit {
            let pool = self.pool.borrow();
            let Some((from, to)) = pool.moving else {
                return;
            };
            let middle = |position| {
                let row = pool.row(position)?;
                Some(f64::from(row.offset_top()) - origin + f64::from(row.offset_height()) / 2.0)
            };
            let place = if pool.row(to).is_none() {
                // It was left behind while the list scrolled.
                to.clamp(pool.first, pool.first + pool.shown - 1)
            } else if middle(to + 1).is_some_and(|middle| top + height > middle) {
                to + 1
            } else if to > 0 && middle(to - 1).is_some_and(|middle| top < middle) {
                to - 1
            } else {
                return;
            };
            drop(pool);
            self.make_room(from, place);
        }
    }

    /// The other rows glide from where they were.
    fn make_room(&self, from: usize, to: usize) {
        let places = || -> Vec<(usize, HtmlElement, i32)> {
            let pool = self.pool.borrow();
            let positions = pool.first..pool.first + pool.shown;
            let rows = positions.filter_map(|position| Some((pool.item_at(position), pool.row(position)?.clone())));
            rows.map(|(item, row)| (item, row.clone(), row.offset_top())).collect()
        };
        let before = places();
        self.pool.borrow_mut().moving = Some((from, to));
        (self.update)();
        for (item, row, top) in places() {
            let old = before.iter().find(|(old, ..)| *old == item).map_or(top, |(.., top)| *top);
            if old != top && item != from {
                style(&row, "transition", "none");
                style(&row, "transform", &format!("translateY({}px)", old - top));
                // Asking for a size makes the browser apply it.
                let _ = row.offset_height();
                style(&row, "transition", &format!("transform {ROW_GLIDE}ms"));
                style(&row, "transform", "");
            }
        }
    }

    fn land(&self, is_kept: bool) {
        let (Some(lift), Some((from, to))) = (self.lift.take(), self.pool.borrow().moving) else {
            return;
        };
        skip_next_click(&self.native);
        let to = if is_kept { to } else { from };
        if !is_kept {
            self.make_room(from, from);
        }
        if let Some(place) = self.pool.borrow().row(to) {
            let way = place.get_bounding_client_rect().top() - (lift.start - lift.grab);
            style(&lift.ghost, "transition", &format!("transform {ROW_GLIDE}ms"));
            style(&lift.ghost, "transform", &format!("translateY({way}px)"));
        }
        let this = self.clone();
        crate::after(ROW_GLIDE, move || {
            lift.ghost.remove();
            crate::batch(|| {
                this.pool.borrow_mut().moving = None;
                (this.update)();
                if from != to {
                    (this.on_move)(from, to);
                }
            });
        });
    }
}

/// Applies a text field's keyboard, autofill and capitalization settings.
fn input_hints(field: &HtmlElement, input: &TextInput) {
    if let Some(size) = input.font_size {
        style(field, "font-size", &text_length(size, None));
    }
    if let Some(family) = &input.font {
        style(field, "font-family", &css_family(family));
    }
    if input.weight != crate::Weight::Regular {
        style(field, "font-weight", &input.weight.number().to_string());
    }
    if input.bare {
        let _ = field.class_list().add_1("uxide-bare");
    }
    let keyboard = match input.keyboard {
        Keyboard::Text => "",
        Keyboard::Number => "numeric",
        Keyboard::Decimal => "decimal",
        Keyboard::Email => "email",
        Keyboard::Phone => "tel",
        Keyboard::Url => "url",
    };
    if !keyboard.is_empty() {
        let _ = field.set_attribute("inputmode", keyboard);
    }
    let content = input.content.map(|content| match content {
        ContentType::Name => "name",
        ContentType::Email => "email",
        ContentType::Password => "current-password",
        ContentType::NewPassword => "new-password",
        ContentType::OneTimeCode => "one-time-code",
    });
    if let Some(content) = content {
        let _ = field.set_attribute("autocomplete", content);
    }
    // Emails, passwords and codes are never capitalized or "corrected".
    let literal = input.plain
        || matches!(input.keyboard, Keyboard::Email | Keyboard::Url)
        || content.is_some_and(|content| content != "name");
    if literal {
        let _ = field.set_attribute("autocapitalize", "off");
        let _ = field.set_attribute("autocorrect", "off");
        let _ = field.set_attribute("spellcheck", "false");
    }
    if let Some(key) = input.return_key {
        let key = match key {
            ReturnKey::Done => "done",
            ReturnKey::Go => "go",
            ReturnKey::Next => "next",
            ReturnKey::Search => "search",
            ReturnKey::Send => "send",
        };
        let _ = field.set_attribute("enterkeyhint", key);
    }
    let changed = Rc::new(input.focus_changed());
    for (event, has_it) in [("focus", true), ("blur", false)] {
        let changed = changed.clone();
        listen(field, event, move |_| changed(has_it));
    }
    if let Some(focus) = input.focus {
        let field = field.clone();
        focus.bind(move |take| {
            let (is_here, field) = (field.is_connected(), field.clone());
            let act = move || drop(if take { field.focus() } else { field.blur() });
            // At once where it can: Safari opens the keyboard only for a tap.
            if is_here { act() } else { Web.timeout(0, Box::new(act)) }
        });
    }
    if input.autofocus {
        let field = field.clone();
        Web.timeout(50, Box::new(move || drop(field.focus())));
    }
}

/// Loads an image with request headers and shows it in `image`.
fn fetch_image(image: &HtmlElement, source: &str, headers: &[(String, String)]) {
    let Ok(request) = XmlHttpRequest::new() else {
        return;
    };
    if request.open("GET", source).is_err() {
        return;
    }
    request.set_response_type(XmlHttpRequestResponseType::Blob);
    for (name, value) in headers {
        let _ = request.set_request_header(name, value);
    }
    // Another picture may be wanted by the time this one is here.
    let _ = image.set_attribute("data-source", source);
    let (image, answer, source) = (image.clone(), request.clone(), source.to_string());
    let loaded = Closure::once_into_js(move || {
        if image.get_attribute("data-source").as_ref() != Some(&source) {
            return;
        }
        if answer.status().is_ok_and(|status| status < 400)
            && let Ok(blob) = answer.response().and_then(|response| response.dyn_into::<web_sys::Blob>())
            && let Ok(address) = web_sys::Url::create_object_url_with_blob(&blob)
        {
            let _ = image.set_attribute("src", &address);
        } else {
            // Not a picture: the element reports an error.
            let _ = image.set_attribute("src", "data:,");
        }
    });
    request.set_onloadend(Some(loaded.unchecked_ref()));
    let _ = request.send();
}

/// Creates a custom element defined by the app's JavaScript and connects its
/// `value` property and `input` events to a signal.
fn custom_element(tag: &str, value: Option<Signal<f64>>) -> HtmlElement {
    let Ok(created) = document().create_element(tag) else {
        return missing(&format!("`{tag}` is not a valid element name"));
    };
    let created: HtmlElement = created.unchecked_into();
    if let Some(value) = value {
        let key = wasm_bindgen::JsValue::from_str("value");
        let (target, name) = (created.clone(), key.clone());
        effect(move || {
            let _ = js_sys::Reflect::set(&target, &name, &wasm_bindgen::JsValue::from_f64(value.get()));
        });
        let source = created.clone();
        listen(&created, "input", move |_| {
            let picked = js_sys::Reflect::get(&source, &key).ok();
            let picked = picked.and_then(|picked| picked.as_f64().or_else(|| picked.as_string()?.parse().ok()));
            if let Some(picked) = picked
                && value.get_untracked() != picked
            {
                value.set(picked);
            }
        });
    }
    created
}

/// A visible note in place of an element that cannot be shown here.
fn missing(message: &str) -> HtmlElement {
    let note = element("div", "uxide-text uxide-missing");
    note.set_text_content(Some(message));
    note
}

/// Creates the DOM element for one element and, recursively, its children.
fn build(node: &Node) -> HtmlElement {
    let _inside = crate::inspect::enter(node);
    let element = build_element(node);
    if let Some(frame) = node.frame() {
        apply_frame(&element, frame);
    }
    element
}

fn build_element(node: &Node) -> HtmlElement {
    match node {
        Node::View(view) => container_of!("uxide-col", view),
        Node::Row(row) => container_of!("uxide-row", row),
        Node::ScrollView(view) => container_of!("uxide-col uxide-fill uxide-scroll", view),
        Node::Layers(layers) => {
            let native = container_of!("uxide-layers", layers);
            // What a column does with its children means nothing here.
            style(&native, "align-items", "stretch");
            style(&native, "justify-content", "stretch");
            native
        }
        Node::Keyed(element) => late::keyed(element),
        Node::Fragment(children) => {
            let region = element("div", "uxide-region");
            for child in children {
                let _ = region.append_child(&build(child));
            }
            region
        }
        Node::Dynamic(dynamic) => {
            // `display: contents`: the children take part in the parent's layout.
            let region = element("div", "uxide-region");
            let (target, dynamic) = (region.clone(), dynamic.clone());
            // Owns the effects of the current children, so they stop with them.
            let children_scope = RefCell::new(None);
            effect(move || {
                let Some((nodes, state)) = dynamic.render() else {
                    return;
                };
                let places = Places::before(&target);
                children_scope.replace(None);
                while let Some(old) = target.first_element_child() {
                    take_away(&old);
                }
                let ((), scope) = Scope::run(|| {
                    for node in &nodes {
                        let _ = target.append_child(&build(node));
                    }
                });
                children_scope.replace(Some((scope, state)));
                if let Some(places) = places {
                    places.glide();
                }
            });
            region
        }
        Node::Text(text) if text.spans.is_some() => late::spans(text),
        Node::Text(text) => {
            let native = text_view(text);
            let target = native.clone();
            text.content.bind(move |content| {
                target.set_text_content(Some(&content));
                text_length_changed(&target, &content);
            });
            native
        }
        Node::Button(element) => late::button(element),
        Node::TextInput(element) => late::text_input(element),
        Node::Switch(element) => late::switch_(element),
        Node::Spinner(element) => late::spinner(element),
        Node::Icon(element) => late::icon(element),
        Node::Canvas(element) => late::canvas(element),
        Node::Image(element) => late::image(element),
        Node::List(element) => late::list(element),
        Node::Native(element) => late::native(element),
        Node::Tabs(_) => missing("`Tabs` must be the root element of the app"),
        Node::Tab(_) => missing("`Tab` belongs directly inside `Tabs`"),
        Node::Stack(inner) => late::stack(inner),
    }
}
