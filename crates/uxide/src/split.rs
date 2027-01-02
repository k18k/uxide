//! Two areas with a line between them that the user moves. Made of containers, so it is the same on
//! every platform.

use std::cell::Cell;
use std::rc::Rc;

use crate::context::handler;
use crate::module::ElementRef;
use crate::prop::IntoProp;
use crate::reactive::{Signal, signal};
use crate::view::{
    Align, Appear, Color, Drag, Frame, IntoView, Justify, Node, Prop, Row, View, frame_methods, frame_number,
    push_child,
};

/// Two areas beside each other, with a line between them that the user drags: a
/// list and what is chosen in it. The first child is the area with the `size`, and
/// the others are in the second one, which gets the rest.
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn Mail() -> impl IntoView {
///     let list_width = signal(280.0);
///     ux! {
///         Split {
///             size: list_width,
///             min: 200,
///             max: 480,
///             grow: 1,
///             View { Text { "All mail" } }
///             View { Text { "One message" } }
///         }
///     }
/// }
/// # let app = uxide::headless::Headless::mount(Mail);
/// # assert!(app.drag("Size", 40.0, 0.0));
/// # assert_eq!(app.texts(), ["All mail", "One message"]);
/// ```
///
/// It is for wide windows: on a phone show one area at a time, with [`wide()`](crate::wide).
pub struct Split {
    size: Option<Signal<f64>>,
    min: f64,
    max: f64,
    vertical: bool,
    children: Vec<Node>,
    frame: Frame,
}

impl Default for Split {
    #[track_caller]
    fn default() -> Self {
        Self::new()
    }
}

impl Split {
    /// An empty one. `ux!` calls this.
    #[track_caller]
    pub fn new() -> Self {
        Split { size: None, min: 120.0, max: f64::MAX, vertical: false, children: Vec::new(), frame: Frame::here() }
    }

    /// The width of the first area in points, both ways: what the user drags it to is
    /// in the signal. Keep that in [`storage`](crate::storage) if it should stay.
    pub fn size(mut self, size: Signal<f64>) -> Self {
        self.size = Some(size);
        self
    }

    /// The least that the first area gets, in points; 120 unless set.
    pub fn min(mut self, points: impl Into<f64>) -> Self {
        self.min = points.into();
        self
    }

    /// The most that the first area gets, in points.
    pub fn max(mut self, points: impl Into<f64>) -> Self {
        self.max = points.into();
        self
    }

    /// The first area above the second one. `size` is its height then.
    pub fn vertical(mut self, vertical: bool) -> Self {
        self.vertical = vertical;
        self
    }

    /// Adds an area. In `ux!`, write it inside the braces.
    pub fn child(mut self, child: impl IntoView) -> Self {
        push_child(&mut self.children, child.into_view());
        self
    }

    frame_methods!();
}

/// The space that catches the pointer; the line in the middle of it is thinner.
const HANDLE: f64 = 9.0;
/// The same for a finger, which covers what it aims at. There the line has a grip too.
const HANDLE_FOR_FINGERS: f64 = 24.0;

fn is_for_fingers() -> bool {
    #[cfg(all(target_arch = "wasm32", not(target_os = "wasi")))]
    return crate::web::is_for_fingers();
    #[cfg(not(all(target_arch = "wasm32", not(target_os = "wasi"))))]
    cfg!(any(target_os = "android", all(target_os = "ios", not(target_abi = "macabi"))))
}

impl IntoView for Split {
    fn into_view(self) -> Node {
        let Split { size, min, max, vertical, children, frame } = self;
        let size = size.unwrap_or_else(|| signal(280.0));
        let (least, most) = (min, max.max(min));
        let fits = move |size: f64| size.clamp(least, most);
        let mut children = children.into_iter();
        let first = View::new().child(Node::Fragment(children.next().into_iter().collect()));
        let second = children.fold(View::new().grow(1), View::child);

        // Where the area was when the drag began.
        let before = Rc::new(Cell::new(None));
        let dragged = handler("on_drag", move || {});
        let on_drag = move |drag: Drag| {
            dragged();
            let start = before.get().unwrap_or_else(|| fits(size.get_untracked()));
            let is_mirrored = !vertical && crate::right_to_left();
            let way = if vertical { drag.y } else { drag.x };
            size.set(fits(start + if is_mirrored { -way } else { way }));
            before.set((!drag.done).then_some(start));
        };
        let element = crate::element_ref();
        let for_fingers = is_for_fingers();
        let space = if for_fingers { HANDLE_FOR_FINGERS } else { HANDLE };
        let line = move || {
            let line = View::new().background(Color::Separator);
            if vertical { line.height(1) } else { line.width(1).grow(1) }
        };
        let grip = move || View::new().background(Color::SecondaryText).corner_radius(2);
        let handle = View::new().align(Align::Center).justify(Justify::Center).on_drag(on_drag).element_ref(element);
        let handle = handle.label(if vertical { "Height" } else { "Size" });
        show_where_it_moves(element, vertical);

        if vertical {
            let handle = handle.height(space).align(Align::Stretch);
            let handle = if for_fingers {
                let (line, other) = (line().grow(1), line().grow(1));
                handle.child(Row::new().align(Align::Center).child(line).child(grip().width(36).height(4)).child(other))
            } else {
                handle.child(line())
            };
            let mut all = View::new().child(first.height(move || fits(size.get()))).child(handle).child(second);
            all.frame = frame;
            return all.into_view();
        }
        // With a width of its own, or it would get a share like whatever else wants all the height.
        let mut handle = handle.width(space).child(line());
        if for_fingers {
            handle = handle.child(grip().width(4).height(36)).child(line());
        }
        let mut all = Row::new().align(Align::Stretch);
        all = all.child(first.width(move || fits(size.get()))).child(handle).child(second);
        all.frame = frame;
        all.into_view()
    }
}

/// The pointer says that the line can be moved.
fn show_where_it_moves(_handle: ElementRef, _vertical: bool) {
    #[cfg(uxide_gtk)]
    crate::platform::platform().timeout(
        0,
        Box::new(move || {
            use gtk4::prelude::WidgetExt;
            if let Some(widget) = crate::gtk::widget_of(_handle) {
                widget.set_cursor_from_name(Some(if _vertical { "row-resize" } else { "col-resize" }));
            }
        }),
    );
    #[cfg(all(target_arch = "wasm32", not(target_os = "wasi")))]
    crate::platform::platform().timeout(0, Box::new(move || crate::web::show_resizing(_handle, _vertical)));
    #[cfg(target_abi = "macabi")]
    crate::platform::platform().timeout(
        0,
        Box::new(move || {
            if let Some(view) = crate::ios::view_of(_handle) {
                crate::ios::mac::show_resizing(&view, _vertical);
            }
        }),
    );
}
