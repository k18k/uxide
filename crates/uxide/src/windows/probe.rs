//! What the window shows, read back from WinUI, for `tests/windows.rs`. Not a part of the API.

use windows_core::Interface;

use super::bindings::{DependencyObject, Panel, SolidColorBrush, TextBlock, UIElement, VisualTreeHelper};
use super::{base, dialogs, did, shown};

/// A text in the window, as its `TextBlock` has it.
#[derive(Debug, Clone, PartialEq)]
pub struct Text {
    /// The same for as long as it is the same view.
    pub view: usize,
    pub text: String,
    pub font_size: f64,
    pub weight: u16,
    pub max_lines: i32,
    pub font: String,
    /// Red, green and blue.
    pub color: (u8, u8, u8),
}

/// Every view in the window, from the outside to the inside.
fn views() -> Vec<UIElement> {
    fn walk(view: &DependencyObject, all: &mut Vec<UIElement>) {
        all.extend(view.cast::<UIElement>());
        for at in 0..did(VisualTreeHelper::GetChildrenCount(view)) {
            walk(&did(VisualTreeHelper::GetChild(view, at)), all);
        }
    }
    let mut all = Vec::new();
    if let Some(shown) = shown() {
        walk(&base(&shown.root), &mut all);
    }
    all
}

/// Every text in the window, also those in controls.
pub fn texts() -> Vec<Text> {
    let texts = views().into_iter().filter_map(|view| view.cast::<TextBlock>().ok());
    texts
        .map(|text| {
            let color = did(did(did(text.Foreground()).cast::<SolidColorBrush>()).Color());
            Text {
                view: text.as_raw() as usize,
                text: did(text.Text()),
                font_size: did(text.FontSize()),
                weight: did(text.FontWeight()).weight,
                max_lines: did(text.MaxLines()),
                font: did(did(text.FontFamily()).Source()),
                color: (color.r, color.g, color.b),
            }
        })
        .collect()
}

/// The background of the window: red, green and blue.
pub fn background() -> Option<(u8, u8, u8)> {
    let color = did(did(did(base::<Panel>(&shown()?.root).Background()).cast::<SolidColorBrush>()).Color());
    Some((color.r, color.g, color.b))
}

pub fn title() -> Option<String> {
    Some(did(shown()?.window.Title()))
}

/// The title and the message of the dialog in front.
pub fn dialog() -> Option<(String, String)> {
    dialogs::open_one()
}

/// Closes the dialog in front without choosing its action.
pub fn close_dialog() {
    dialogs::close_one();
}

/// Closes the window as its button does, so `before_close` is asked.
pub fn close() {
    if let Some(shown) = shown() {
        did(shown.window.Close());
    }
}

/// Makes the inside of the window as large as this.
pub fn resize(width: i32, height: i32) {
    if let Some(shown) = shown() {
        super::set_size(&shown.window, (width, height), (0, 0));
    }
}
