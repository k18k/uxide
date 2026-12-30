//! Menus that open on a view. They hold the closures of the app and nothing in between.

use std::rc::Rc;

use windows_core::EventRevoker;

use super::bindings::{
    Button, ButtonBase, Control, FlyoutBase, FlyoutShowOptions, FrameworkElement, MenuFlyout, MenuFlyoutItem,
    MenuFlyoutItemBase, Point, ToggleMenuFlyoutItem, UIElement, VirtualKey,
};
use super::{Here, base, did, look, soon, touch};
use crate::platform::guard;
use crate::view::Color;

use windows_core::Interface;

/// One line of a menu.
#[derive(Clone)]
pub(crate) struct Entry {
    pub title: String,
    pub destructive: bool,
    pub disabled: bool,
    pub checked: bool,
    pub run: Rc<dyn Fn()>,
}

type Entries = Rc<dyn Fn() -> Vec<Entry>>;

/// Lets a menu open on a view, with a click or with the right button. The returned function takes
/// it away.
pub(crate) fn attach(view: &UIElement, on_tap: bool, entries: Entries) -> Box<dyn FnOnce()> {
    let opens = || {
        let own = Here::new((did(view.downgrade()), entries.clone()));
        move |at: Option<Point>| {
            guard(|| {
                if let Some(view) = own.0.upgrade() {
                    open(&view, at, &own.1);
                }
            });
        }
    };
    let mut heard: Vec<EventRevoker> = Vec::new();
    if let (Ok(button), true) = (view.cast::<Button>(), on_tap) {
        let open = opens();
        heard.push(did(base::<ButtonBase>(&button).Click(move |_, _| open(None))));
        return Box::new(move || drop(heard));
    }
    touch::feel(view);
    if !on_tap {
        // The right button, a finger that stays, the menu key, and Shift with F10.
        let (open, own) = (opens(), Here::new(did(view.downgrade())));
        heard.push(did(view.ContextRequested(move |_, asked| {
            let (Some(asked), Some(view)) = (asked.as_ref(), own.upgrade()) else { return };
            did(asked.SetHandled(true));
            let mut at = Point::default();
            // A key asks for it without a place.
            let has_place = did(asked.TryGetPosition(&view, &mut at));
            open(has_place.then_some(at));
        })));
        return Box::new(move || drop(heard));
    }
    did(view.SetIsTabStop(true));
    did(view.SetUseSystemFocusVisuals(true));
    let open = opens();
    heard.push(did(view.Tapped(move |_, tap| {
        if let Some(tap) = tap.as_ref().filter(|tap| !did(tap.Handled())) {
            did(tap.SetHandled(true));
            open(None);
        }
    })));
    let open = opens();
    heard.push(did(view.KeyDown(move |_, key| {
        if let Some(key) = key.as_ref().filter(|key| !did(key.Handled()))
            && matches!(did(key.Key()), VirtualKey::Enter | VirtualKey::Space)
        {
            did(key.SetHandled(true));
            open(None);
        }
    })));
    Box::new(move || drop(heard))
}

/// Opens it below a view, or at a place in it.
fn open(view: &UIElement, at: Option<Point>, entries: &Entries) {
    let all = entries();
    if all.is_empty() {
        return;
    }
    let menu = did(MenuFlyout::new());
    for entry in all {
        let line: MenuFlyoutItem = if entry.checked {
            let line = did(ToggleMenuFlyoutItem::new());
            did(line.SetIsChecked(true));
            base(&line)
        } else {
            did(MenuFlyoutItem::new())
        };
        did(line.SetText(&entry.title));
        let control: Control = base(&line);
        did(control.SetIsEnabled(!entry.disabled));
        if entry.destructive && !entry.disabled {
            did(control.SetForeground(&crate::reactive::untrack(|| look::brush(Color::Danger))));
        }
        let run = Here::new(entry.run);
        // It is heard for as long as the menu is there.
        did(line.Click(move |_, _| {
            let run = run.clone();
            soon(move || run());
        }))
        .into_token();
        did(did(menu.Items()).Append(&base::<MenuFlyoutItemBase>(&line)));
    }
    let menu: FlyoutBase = base(&menu);
    match at {
        Some(at) => {
            let how = did(FlyoutShowOptions::new());
            did(how.SetPosition(Some(at)));
            did(menu.ShowAtWithOptions(view, &how));
        }
        None => did(menu.ShowAt(&base::<FrameworkElement>(view))),
    }
}
