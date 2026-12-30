//! What the window shows, read back from WinUI, for `tests/windows.rs`. Not a part of the API.

use windows_core::Interface;

use super::bindings::{
    AutomationControlType, AutomationPeer, DependencyObject, FrameworkElement, FrameworkElementAutomationPeer,
    IInvokeProvider, ISelectionItemProvider, IToggleProvider, Panel, PatternInterface, Rect, SolidColorBrush,
    TextBlock, ToggleState, UIElement, Visibility, VisualTreeHelper,
};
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

/// A view and every view in it, from the outside to the inside.
fn inside(view: &DependencyObject) -> Vec<UIElement> {
    fn walk(view: &DependencyObject, all: &mut Vec<UIElement>) {
        all.extend(view.cast::<UIElement>());
        for at in 0..did(VisualTreeHelper::GetChildrenCount(view)) {
            walk(&did(VisualTreeHelper::GetChild(view, at)), all);
        }
    }
    let mut all = Vec::new();
    walk(view, &mut all);
    all
}

/// Every view in the window.
fn views() -> Vec<UIElement> {
    shown().map_or_else(Vec::new, |shown| inside(&base(&shown.root)))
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

/// Every view that WinUI shows over the window too, such as a menu.
fn views_and_popups() -> Vec<UIElement> {
    let mut all = views();
    if let Some(root) = shown().and_then(|shown| base::<UIElement>(&shown.root).XamlRoot().ok()) {
        for popup in did(VisualTreeHelper::GetOpenPopupsForXamlRoot(&root)) {
            if let Ok(child) = popup.Child() {
                all.extend(inside(&base(&child)));
            }
        }
    }
    all
}

/// Where a view is in the window: the left and the upper edge, the width and the height. Nothing
/// has no place, such as what is hidden.
fn place(view: &UIElement) -> Option<(f32, f32, f32, f32)> {
    let mut around = Some(base::<DependencyObject>(view));
    while let Some(view) = around {
        let is_hidden = view
            .cast::<UIElement>()
            .is_ok_and(|view| did(view.Visibility()) != Visibility::Visible || did(view.Opacity()) == 0.0);
        if is_hidden {
            return None;
        }
        around = VisualTreeHelper::GetParent(&view).ok();
    }
    let element = view.cast::<FrameworkElement>().ok()?;
    let (width, height) = (did(element.ActualWidth()) as f32, did(element.ActualHeight()) as f32);
    let to_window = view.TransformToVisual(None).ok()?;
    let bounds = to_window.TransformBounds(Rect { x: 0.0, y: 0.0, width, height }).ok()?;
    Some((bounds.x, bounds.y, bounds.width, bounds.height))
}

/// Where a text is in the window. The view with the text is as large as its place, which may be
/// larger than the letters.
pub fn area(text: &str) -> Option<(f32, f32, f32, f32)> {
    let texts = views_and_popups().into_iter().filter_map(|view| Some((view.cast::<TextBlock>().ok()?, view)));
    texts.filter(|(block, _)| did(block.Text()) == text).find_map(|(_, view)| place(&view))
}

/// All views of a class of WinUI that are shown, such as `TextBox`.
pub fn all<W: Interface>() -> Vec<W> {
    views_and_popups().iter().filter(|view| place(view).is_some()).filter_map(|view| view.cast().ok()).collect()
}

/// What a screen reader hears of the things in the window: the name, what it is, and a way to work
/// it.
pub fn heard() -> Vec<(String, AutomationControlType, AutomationPeer)> {
    let peers = views_and_popups().into_iter().filter(|view| place(view).is_some());
    let peers = peers.filter_map(|view| FrameworkElementAutomationPeer::CreatePeerForElement(&view).ok());
    peers.filter_map(|peer| Some((peer.GetName().ok()?, peer.GetAutomationControlType().ok()?, peer))).collect()
}

/// Works the first thing with this name that can be clicked, as a screen reader does.
pub fn click(name: &str) -> bool {
    heard().into_iter().filter(|(known, _, _)| known == name).any(|(_, _, peer)| {
        if !did(peer.IsEnabled()) {
            return false;
        }
        if let Ok(button) = peer.GetPattern(PatternInterface::Invoke).and_then(|it| it.cast::<IInvokeProvider>()) {
            did(button.Invoke());
        } else if let Ok(toggle) = peer.GetPattern(PatternInterface::Toggle).and_then(|it| it.cast::<IToggleProvider>())
        {
            did(toggle.Toggle());
        } else if let Ok(choice) =
            peer.GetPattern(PatternInterface::SelectionItem).and_then(|it| it.cast::<ISelectionItemProvider>())
        {
            did(choice.Select());
        } else {
            return false;
        }
        true
    })
}

/// Whether the thing with this name is the chosen one, or switched on.
pub fn is_on(name: &str) -> Option<bool> {
    let (_, _, peer) = heard().into_iter().find(|(known, _, _)| known == name)?;
    let toggle: IToggleProvider = peer.GetPattern(PatternInterface::Toggle).ok()?.cast().ok()?;
    Some(did(toggle.ToggleState()) == ToggleState::On)
}
