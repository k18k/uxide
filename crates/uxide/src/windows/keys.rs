//! The keys of the whole window, for the module `keys`.

use std::cell::Cell;

use windows_core::Interface;

use super::bindings::{FocusManager, MAPVK_VK_TO_CHAR, MapVirtualKeyW, PasswordBox, TextBox, UIElement, VirtualKey};
use super::{did, is_held};
use crate::platform::guard;

type OnKey = fn(&str, bool, bool, bool, bool) -> bool;

thread_local! {
    static ON_KEY: Cell<Option<OnKey>> = const { Cell::new(None) };
}

/// Hands keys to the module for them: the name, whether Ctrl, Shift and Alt are held, and whether
/// the cursor is in a field. It returns whether the key was used.
pub(crate) fn on_keys(run: OnKey) {
    ON_KEY.set(Some(run));
}

/// Listens to the keys of the whole window.
pub(super) fn follow(root: &UIElement) {
    // Before the focused view: a button would keep the return key for itself, and the module knows
    // what belongs to a field.
    did(root.PreviewKeyDown(|root, key| {
        guard(|| {
            let (Some(run), Some(key)) = (ON_KEY.get(), key.as_ref()) else { return };
            let Some(name) = name_of(did(key.Key())) else { return };
            let root = root.as_ref().and_then(|root| root.cast::<UIElement>().ok()?.XamlRoot().ok());
            let focused = root.and_then(|root| FocusManager::GetFocusedElementWithRoot(&root).ok());
            let in_field = focused.is_some_and(|it| it.cast::<TextBox>().is_ok() || it.cast::<PasswordBox>().is_ok());
            let (ctrl, shift, alt) =
                (is_held(VirtualKey::Control), is_held(VirtualKey::Shift), is_held(VirtualKey::Menu));
            if run(&name, ctrl, shift, alt, in_field) {
                did(key.SetHandled(true));
            }
        });
    }))
    .into_token();
}

/// The name of a key as browsers have it. Nothing for those that only change others.
fn name_of(key: VirtualKey) -> Option<String> {
    let name = match key {
        VirtualKey::Enter => "Enter",
        VirtualKey::Escape => "Escape",
        VirtualKey::Tab => "Tab",
        VirtualKey::Back => "Backspace",
        VirtualKey::Delete => "Delete",
        VirtualKey::Up => "Up",
        VirtualKey::Down => "Down",
        VirtualKey::Left => "Left",
        VirtualKey::Right => "Right",
        VirtualKey::PageUp => "PageUp",
        VirtualKey::PageDown => "PageDown",
        VirtualKey::Home => "Home",
        VirtualKey::End => "End",
        VirtualKey::Space => " ",
        _ => {
            /// F1 to F12.
            const FIRST: i32 = VirtualKey::F1.0;
            const LAST: i32 = VirtualKey::F12.0;
            if (FIRST..=LAST).contains(&key.0) {
                return Some(format!("F{}", key.0 - FIRST + 1));
            }
            // SAFETY: it takes numbers and only reads the keyboard layout.
            let letter = unsafe { MapVirtualKeyW(key.0 as u32, MAPVK_VK_TO_CHAR as u32) };
            // The highest bit is for keys that wait for the next letter.
            let letter = char::from_u32(letter & 0xFFFF).filter(|letter| !letter.is_control())?;
            return Some(letter.to_lowercase().to_string());
        }
    };
    Some(name.to_string())
}
