//! Menus of the system: under a button, and for a long press.
//!
//! ```
//! use uxide::prelude::*;
//!
//! #[component]
//! fn Song(name: &'static str) -> impl IntoView {
//!     let (liked, status) = (signal(false), signal(String::new()));
//!     let actions = move || {
//!         [
//!             MenuItem::new("Like", move || liked.update(|liked| *liked = !*liked)).checked(liked.get()),
//!             MenuItem::new("Delete", move || status.set(format!("{name} is gone"))).destructive(),
//!         ]
//!     };
//!     ux! {
//!         Row {
//!             context_menu: actions, // a long press, or the right button of a mouse
//!             Text { grow: 1, "{name}" }
//!             View { menu: actions, label: "More", Icon { path: icons::MORE } }
//!             Text { text: status }
//!         }
//!     }
//! }
//!
//! let app = uxide::headless::Headless::mount(|| ux! { Song { name: "Yesterday" } });
//! app.choose("Delete");
//! assert_eq!(app.texts(), ["Yesterday", "Yesterday is gone"]);
//! ```

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use serde_json::{Value, json};

use crate::context::handler;
use crate::module::{Cancel, ElementRef, NativeCall, element_ref};
use crate::platform::{guard, platform};
use crate::reactive::{effect, on_cleanup};
use crate::returns::{Here, here};
use crate::view::Frame;

/// An entry of a `menu` or a `context_menu`.
#[derive(Clone)]
pub struct MenuItem {
    title: String,
    run: Rc<dyn Fn()>,
    destructive: bool,
    disabled: bool,
    checked: bool,
}

impl MenuItem {
    /// `run` is called when the user chooses it.
    #[track_caller]
    pub fn new(title: impl Into<String>, run: impl Fn() + 'static) -> Self {
        let run = Rc::new(handler("menu", run));
        MenuItem { title: title.into(), run, destructive: false, disabled: false, checked: false }
    }

    /// Shows it in red: it deletes something.
    pub fn destructive(mut self) -> Self {
        self.destructive = true;
        self
    }

    /// Shows it, but it cannot be chosen now.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Puts a check mark beside it: this one is on.
    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }
}

type Build = Box<dyn Fn() -> Vec<MenuItem>>;

/// What a `menu` can be given: a list of items, or a closure that makes one and
/// can follow signals.
pub trait IntoMenu<M> {
    #[doc(hidden)]
    fn into_menu(self) -> Build;
}

/// Marks a list that stays as it is.
#[doc(hidden)]
pub struct Fixed;

impl IntoMenu<Fixed> for Vec<MenuItem> {
    fn into_menu(self) -> Build {
        Box::new(move || self.clone())
    }
}

impl<const N: usize> IntoMenu<Fixed> for [MenuItem; N] {
    fn into_menu(self) -> Build {
        self.to_vec().into_menu()
    }
}

impl<F: Fn() -> L + 'static, L: IntoIterator<Item = MenuItem>> IntoMenu<fn() -> L> for F {
    fn into_menu(self) -> Build {
        Box::new(move || self().into_iter().collect())
    }
}

/// A menu that belongs to an element.
struct Menu {
    /// The element may get its name after its menu.
    element: Rc<Cell<ElementRef>>,
    items: RefCell<Vec<MenuItem>>,
    here: Here,
    is_there: Cell<bool>,
    cancel: Cell<Option<Cancel>>,
}

impl Menu {
    fn choose(&self, position: usize) {
        let item = self.items.borrow().get(position).filter(|item| !item.disabled).cloned();
        if let Some(item) = item {
            guard(|| (item.run)());
        }
    }

    /// Gives it to the widget, which asks for the entries when it opens.
    #[cfg(all(uxide_desktop, target_os = "linux"))]
    fn attach(self: &Rc<Self>, on_tap: bool) {
        use crate::linux::menus::Entry;
        let Some(widget) = crate::linux::widget_of(self.element.get()) else { return };
        let menu = Rc::downgrade(self);
        let entries = move || {
            let Some(menu) = menu.upgrade() else { return Vec::new() };
            let entry = |(position, item): (usize, &MenuItem)| {
                let own = Rc::downgrade(&menu);
                Entry {
                    title: item.title.clone(),
                    destructive: item.destructive,
                    disabled: item.disabled,
                    checked: item.checked,
                    run: Rc::new(move || {
                        if let Some(menu) = own.upgrade() {
                            menu.choose(position);
                        }
                    }),
                }
            };
            menu.items.borrow().iter().enumerate().map(entry).collect()
        };
        self.cancel.set(Some(crate::linux::menus::attach(&widget, on_tap, Rc::new(entries))));
    }

    /// Hands it to the platform, in place of what that had before.
    fn show(self: &Rc<Self>, on_tap: bool) {
        if let Some(cancel) = self.cancel.take() {
            cancel();
        }
        let entry = |item: &MenuItem| {
            json!({
                "title": item.title, "destructive": item.destructive, "disabled": item.disabled, "checked": item.checked,
            })
        };
        let items: Vec<_> = self.items.borrow().iter().map(entry).collect();
        let menu = Rc::downgrade(self);
        let cancel = platform().native_call(NativeCall {
            module: "Menus",
            swift: "UxideMenus",
            kotlin: "dev.uxide.Menus",
            js: "UxideMenus",
            function: "attach",
            arguments: json!({ "view": self.element.get(), "tap": on_tap, "items": items }).to_string(),
            events: true,
            reply: Rc::new(move |answer| {
                let answer: Value = serde_json::from_str(answer).unwrap_or_default();
                if let (Some(menu), Some(position)) = (menu.upgrade(), answer["Ok"].as_u64()) {
                    menu.choose(position as usize);
                }
            }),
        });
        self.cancel.set(Some(cancel));
    }
}

thread_local! {
    /// For tests, which choose by the text.
    static MENUS: RefCell<Vec<Rc<Menu>>> = const { RefCell::new(Vec::new()) };
}

/// Gives an element a menu, which opens on a tap or on a long press.
pub(crate) fn attach(frame: &mut Frame, on_tap: bool, items: Build) {
    let element = *frame.element_ref.get_or_insert_with(element_ref);
    let element = frame.menu.get_or_insert_with(|| Rc::new(Cell::new(element))).clone();
    let menu = Rc::new(Menu {
        element,
        items: RefCell::default(),
        here: here(),
        is_there: Cell::new(true),
        cancel: Cell::new(None),
    });
    let own = menu.clone();
    #[cfg(all(uxide_desktop, target_os = "linux"))]
    {
        let own = menu.clone();
        // The widget is made after its properties are known.
        let show = move || {
            if own.is_there.get() {
                own.attach(on_tap);
            }
        };
        platform().timeout(0, Box::new(show));
    }
    effect(move || {
        own.items.replace(items());
        if cfg!(any(target_os = "ios", target_os = "android", target_arch = "wasm32")) {
            // The view is made after its properties are known.
            let own = own.clone();
            let show = move || {
                if own.is_there.get() {
                    own.show(on_tap);
                }
            };
            platform().timeout(0, Box::new(show));
        }
    });
    MENUS.with_borrow_mut(|menus| menus.push(menu.clone()));
    on_cleanup(move || {
        menu.is_there.set(false);
        if let Some(cancel) = menu.cancel.take() {
            cancel();
        }
        let _ = MENUS.try_with(|menus| menus.borrow_mut().retain(|other| !Rc::ptr_eq(other, &menu)));
    });
}

/// For `Headless`: what chooses the first item with this title in a menu that the
/// user can reach.
pub(crate) fn item(title: &str) -> Option<Rc<dyn Fn()>> {
    MENUS.with_borrow(|menus| {
        let mut shown = menus.iter().filter(|menu| menu.here.is_on_top());
        shown.find_map(|menu| {
            let items = menu.items.borrow();
            items.iter().find(|item| item.title == title && !item.disabled).map(|item| item.run.clone())
        })
    })
}

#[cfg(test)]
mod tests {
    use crate::headless::Headless;
    use crate::prelude::*;

    #[test]
    fn a_menu_follows_signals_and_leaves_with_its_element() {
        let (shown, busy, log) = (signal(true), signal(false), signal(0));
        let app = Headless::mount(move || {
            ux! {
                View {
                    if shown.get() {
                        Button {
                            menu: move || vec![MenuItem::new("Save", move || log.update(|n| *n += 1)).disabled(busy.get())],
                            "More"
                        }
                    }
                }
            }
        });
        assert!(app.choose("Save"));
        busy.set(true);
        assert!(!app.choose("Save"));
        busy.set(false);
        assert!(app.choose("Save"));
        shown.set(false);
        assert!(!app.choose("Save"));
        assert_eq!(log.get(), 2);
    }

    #[test]
    fn the_menu_of_a_covered_screen_cannot_be_reached() {
        let app = Headless::mount(|| {
            ux! {
                Stack { title: "Home", View { context_menu: [MenuItem::new("Copy", || {})], Text { "Text" } } }
            }
        });
        assert!(app.choose("Copy"));
        sheet(|| "Sheet");
        assert!(!app.choose("Copy"));
    }
}
