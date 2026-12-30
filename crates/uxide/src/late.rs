//! Code of an element is in an app only if the app uses the element.
//!
//! A backend has one function that turns any [`Node`](crate::Node) into a view. If
//! that function called the code for every kind of element, the linker would have
//! to keep all of it. So each element brings its own code along when the app makes
//! the first one, and nothing else in the framework names that code.

use std::cell::Cell;

#[cfg(target_os = "android")]
use crate::android as backend;
#[cfg(all(uxide_desktop, target_os = "linux"))]
use crate::gtk as backend;
#[cfg(target_os = "ios")]
use crate::ios as backend;
#[cfg(target_arch = "wasm32")]
use crate::web as backend;
#[cfg(all(uxide_desktop, target_os = "windows"))]
use crate::windows as backend;

use backend::{Built, BuiltRoot};

/// An element that knows the code which builds it.
pub(crate) trait Late {
    fn learn();
}

macro_rules! late {
    ($($(#[$where:meta])? $name:ident: $Element:ty => $Built:ty, $build:ident;)*) => {
        #[derive(Clone, Copy)]
        struct Known {
            $($(#[$where])? $name: Option<fn(&$Element) -> $Built>),*
        }

        thread_local! {
            static KNOWN: Cell<Known> = const { Cell::new(Known { $($(#[$where])? $name: None),* }) };
        }

        $(
            $(#[$where])?
            impl Late for $Element {
                fn learn() {
                    KNOWN.set(Known { $name: Some(backend::$build), ..KNOWN.get() });
                }
            }

            $(#[$where])?
            pub(crate) fn $name(element: &$Element) -> $Built {
                KNOWN.get().$name.expect("an element is made by the code that knows how to build it")(element)
            }
        )*
    };
}

late! {
    button: crate::Button => Built, build_button;
    text_input: crate::TextInput => Built, build_text_input;
    switch_: crate::Switch => Built, build_switch;
    spinner: crate::Spinner => Built, build_spinner;
    icon: crate::Icon => Built, build_icon;
    canvas: crate::Canvas => Built, build_canvas;
    // A text with `spans`. The other two backends have no function of its own for it.
    #[cfg(any(target_os = "android", target_arch = "wasm32"))]
    spans: crate::Text => Built, build_spans;
    image: crate::Image => Built, build_image;
    list: crate::List => Built, build_list;
    native: crate::Native => Built, build_native;
    keyed: crate::view::Keyed => Built, build_keyed;
    tabs: crate::Tabs => BuiltRoot, build_tabs;
    stack: crate::Stack => BuiltRoot, build_stack;
}
