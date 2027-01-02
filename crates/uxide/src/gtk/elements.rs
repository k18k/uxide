//! One function for each element that makes its widget.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{accessible, gdk, glib, pango};

use super::boxes::{Arrangement, BoxView, Item};
use super::motion::{follow_look, tween};
use super::paint::{self, DrawView, ground, pango_size, pango_weight, rgba, styled};
use super::{ELEMENTS, soon};
use crate::canvas::{Point, Size};
use crate::gradient::Fill;
use crate::handles::ScrollTo;
use crate::late;
use crate::layout::{Flow, Wish};
use crate::platform::guard;
use crate::reactive::{Scope, effect, on_cleanup, signal};
use crate::theme::theme;
use crate::view::{
    Align, Color, Drag, Edges, Frame, Keyboard, KeyedRows, Native, Node, Pinch, Prop, Refresh, Scrolling,
};
use crate::window::text_scale;

macro_rules! flow {
    ($element:expr, $horizontal:expr, $wrap:expr) => {
        Flow {
            horizontal: $horizontal,
            wrap: $wrap,
            gap: $element.gap,
            padding: $element.padding.edges(),
            align: $element.align,
            justify: $element.justify,
        }
    };
}

macro_rules! surface_of {
    ($element:expr, $arrangement:expr) => {
        surface(
            $arrangement,
            Surface {
                background: &$element.background,
                corners: $element.corners(),
                borders: $element.border_edges(),
                border_color: &$element.border_color,
                shadow: $element.shadow,
                animate: $element.frame.animate,
                animate_layout: $element.animate_layout,
                on_click: &$element.on_click,
                disabled: &$element.disabled,
                on_long_press: &$element.on_long_press,
                on_drag: &$element.on_drag,
                on_pinch: &$element.on_pinch,
            },
        )
    };
}

macro_rules! container {
    ($element:expr, $arrangement:expr) => {{
        let native = surface_of!($element, $arrangement);
        fill_with(&native, &$element.children);
        native.upcast()
    }};
}

impl Native {
    /// Sets what this element is on Linux: a function that makes its GTK widget. It runs once, when
    /// the element is placed on the screen. What it connects to signals with `effect` ends with the
    /// element. `#[component(gtk)]` calls it.
    #[doc(hidden)]
    pub fn widget<W: IsA<gtk4::Widget>>(mut self, build: impl FnOnce() -> W + 'static) -> Self {
        let build = Cell::new(Some(build));
        self.gtk = Some(Rc::new(move || {
            let build = build.take().expect("an element is placed once");
            build().upcast()
        }));
        self
    }
}

// ---------------------------------------------------------------------------
// The tree
// ---------------------------------------------------------------------------

/// Creates the widget for one element and, recursively, its children.
pub(super) fn build(node: &Node) -> Rc<Item> {
    let _inside = crate::inspect::enter(node);
    let widget = build_element(node);
    let mut wish = Wish {
        keeps_height: matches!(node, Node::Text(_) | Node::Switch(_) | Node::Spinner(_)),
        keeps_width: matches!(node, Node::Switch(_)),
        ..Wish::default()
    };
    if let Some(frame) = node.frame() {
        let now = |size: &Option<Prop<f64>>| size.as_ref().map(Prop::current);
        wish = Wish {
            width: now(&frame.width),
            height: now(&frame.height),
            min_width: now(&frame.min_width),
            max_width: now(&frame.max_width),
            grow: frame.grow,
            ..wish
        };
    }
    if let Node::Icon(icon) = node {
        wish.width = wish.width.or(Some(icon.size));
        wish.height = wish.height.or(Some(icon.size));
    }
    let fills = match node {
        Node::List(_) | Node::ScrollView(_) | Node::Stack(_) | Node::Tabs(_) | Node::Canvas(_) => true,
        // One without a size of its own.
        Node::Native(_) => widget.measure(gtk4::Orientation::Vertical, -1).1 <= 0,
        _ => false,
    };
    let item = Item::new(widget, wish, fills, node.frame());
    if let Some(frame) = node.frame() {
        apply_frame(&item, frame);
    }
    item
}

/// Applies what every visible element has.
fn apply_frame(item: &Rc<Item>, frame: &Frame) {
    if let Some(element) = frame.element_ref {
        let id = element.id();
        ELEMENTS.with_borrow_mut(|all| all.insert(id, item.widget.downgrade()));
        on_cleanup(move || {
            let _ = ELEMENTS.try_with(|all| all.borrow_mut().remove(&id));
        });
    }
    type Set = fn(&mut Wish, f64);
    let sizes: [(&Option<Prop<f64>>, Set); 4] = [
        (&frame.width, |wish, size| wish.width = Some(size)),
        (&frame.height, |wish, size| wish.height = Some(size)),
        (&frame.min_width, |wish, size| wish.min_width = Some(size)),
        (&frame.max_width, |wish, size| wish.max_width = Some(size)),
    ];
    for (size, set) in sizes {
        if let Some(size) = size.as_ref().filter(|size| size.is_dynamic()) {
            let item = item.clone();
            size.bind(move |size| {
                let mut wish = item.wish.get();
                set(&mut wish, size);
                if item.wish.replace(wish) != wish {
                    item.asks_again();
                }
            });
        }
    }
    if let Some(label) = &frame.label {
        let target = spoken(&item.widget);
        // What a screen reader says of a button without words, the pointer shows when it rests there.
        let is_button = target.accessible_role() == gtk4::AccessibleRole::Button;
        label.bind(move |label| {
            target.update_property(&[accessible::Property::Label(&label)]);
            if is_button {
                target.set_tooltip_text(Some(&label));
            }
        });
    }
    if let Some(selected) = &frame.selected {
        let target = item.widget.clone();
        selected.bind(move |selected| {
            // A button cannot be selected, but it can be the one that is pressed in.
            target.update_state(&[if target.accessible_role() == gtk4::AccessibleRole::Button {
                accessible::State::Pressed(if selected {
                    gtk4::AccessibleTristate::True
                } else {
                    gtk4::AccessibleTristate::False
                })
            } else {
                accessible::State::Selected(Some(selected))
            }]);
        });
    }
    follow_look(item, frame);
}

/// The widget that has the name for a screen reader: the field inside of an element that is made
/// of several.
fn spoken(widget: &gtk4::Widget) -> gtk4::Widget {
    let mut child = widget.first_child();
    while let Some(inner) = child {
        if inner.is::<gtk4::TextView>() {
            return inner;
        }
        let deeper = spoken(&inner);
        if deeper.is::<gtk4::TextView>() {
            return deeper;
        }
        child = inner.next_sibling();
    }
    widget.clone()
}

fn build_element(node: &Node) -> gtk4::Widget {
    match node {
        Node::View(view) => container!(view, Arrangement::Flow(flow!(view, false, false))),
        Node::Row(row) => container!(row, Arrangement::Flow(flow!(row, true, row.wrap))),
        Node::Layers(layers) => container!(layers, Arrangement::Layers(layers.padding.edges())),
        Node::ScrollView(view) => {
            let content = BoxView::new(Arrangement::Flow(flow!(view, false, false)));
            content.glide_for(view.animate_layout);
            fill_with(&content, &view.children);
            let scroll = scroller(&content, &view.scrolling);
            let outer = surface_of!(view, Arrangement::Layers(Edges::default()));
            outer.insert(Item::new(scroll.clone().upcast(), Wish::default(), true, None), None);
            on_refresh(&outer, &scroll, &view.refresh);
            outer.upcast()
        }
        Node::Fragment(children) => {
            let region = BoxView::new(Arrangement::Region);
            fill_with(&region, children);
            region.upcast()
        }
        Node::Dynamic(dynamic) => {
            let region = BoxView::new(Arrangement::Region);
            let (target, dynamic) = (region.clone(), dynamic.clone());
            // Owns the effects of the current children, so they stop with them.
            let children_scope = RefCell::new(None);
            effect(move || {
                let Some((nodes, state)) = dynamic.render() else {
                    return;
                };
                target.items().iter().for_each(|item| target.take_away(item));
                children_scope.replace(None);
                let ((), scope) = Scope::run(|| fill_with(&target, &nodes));
                children_scope.replace(Some((scope, state)));
                target.queue_resize();
            });
            region.upcast()
        }
        Node::Keyed(element) => late::keyed(element),
        Node::Text(text) => build_text(text),
        Node::Button(element) => late::button(element),
        Node::TextInput(element) => late::text_input(element),
        Node::Switch(element) => late::switch_(element),
        Node::Spinner(element) => late::spinner(element),
        Node::Icon(element) => late::icon(element),
        Node::Canvas(element) => late::canvas(element),
        Node::Image(element) => late::image(element),
        Node::List(element) => late::list(element),
        Node::Native(element) => late::native(element),
        Node::Tabs(element) => late::tabs(element),
        Node::Stack(element) => late::stack(element),
        Node::Tab(_) => missing("`Tab` belongs directly inside `Tabs`"),
    }
}

pub(super) fn fill_with(container: &BoxView, children: &[Node]) {
    children.iter().for_each(|child| container.insert(build(child), None));
}

/// Builds the rows of a `for` with a key.
pub(crate) fn build_keyed(keyed: &crate::view::Keyed) -> gtk4::Widget {
    let region = BoxView::new(Arrangement::Region);
    let (target, keyed) = (region.clone(), keyed.clone());
    let mut shown = KeyedRows::default();
    effect(move || {
        keyed.update(
            &mut shown,
            build,
            |row| target.take_away(row),
            |row, position| target.insert(row.clone(), Some(position)),
        );
        target.queue_resize();
    });
    region.upcast()
}

// ---------------------------------------------------------------------------
// Containers
// ---------------------------------------------------------------------------

/// What a container element asks for besides its children.
struct Surface<'a> {
    background: &'a Option<Prop<Fill>>,
    corners: (f64, f64),
    borders: Edges,
    border_color: &'a Option<Prop<Color>>,
    shadow: f64,
    animate: Option<f64>,
    animate_layout: Option<f64>,
    on_click: &'a Option<Rc<dyn Fn()>>,
    disabled: &'a Option<Prop<bool>>,
    on_long_press: &'a Option<Rc<dyn Fn()>>,
    on_drag: &'a Option<Rc<dyn Fn(Drag)>>,
    on_pinch: &'a Option<Rc<dyn Fn(Pinch)>>,
}

fn surface(arrangement: Arrangement, settings: Surface) -> BoxView {
    let role = if settings.on_click.is_some() { gtk4::AccessibleRole::Button } else { gtk4::AccessibleRole::Generic };
    let native = BoxView::with_role(arrangement, role);
    native.glide_for(settings.animate_layout);
    native.repaint(|paint| {
        paint.corners = settings.corners;
        paint.borders = settings.borders;
        paint.shadow = settings.shadow;
    });
    if let Some(background) = settings.background.clone() {
        let (target, animate) = (native.clone(), settings.animate);
        let turns = Rc::new(Cell::new(0_u64));
        effect(move || {
            let (after, own) = (ground(&background.current(), 1.0), turns.get() + 1);
            turns.set(own);
            let before = target.paint(|paint| paint.ground.clone());
            // Only from one color to another there is something in between.
            let (Some(paint::Ground::Color(from)), paint::Ground::Color(to), Some(_)) = (before, &after, animate)
            else {
                return target.repaint(|paint| paint.ground = Some(after));
            };
            let (to, target, turns) = (*to, target.clone(), turns.clone());
            tween(target.clone().upcast_ref(), animate, move |part| {
                let between = |from: f32, to: f32| from + (to - from) * part as f32;
                if turns.get() == own {
                    let color = gdk::RGBA::new(
                        between(from.red(), to.red()),
                        between(from.green(), to.green()),
                        between(from.blue(), to.blue()),
                        between(from.alpha(), to.alpha()),
                    );
                    target.repaint(|paint| paint.ground = Some(paint::Ground::Color(color)));
                }
            });
        });
    }
    if settings.borders != Edges::default() {
        let color = settings.border_color.clone().unwrap_or(Prop::Static(Color::Separator));
        let target = native.clone();
        effect(move || {
            let color = rgba(color.current());
            target.repaint(|paint| paint.border_color = Some(color));
        });
    }
    if let Some(on_click) = settings.on_click.clone() {
        clickable(&native, on_click);
    }
    if let Some(disabled) = settings.disabled {
        let (target, is_button) = (native.clone(), settings.on_click.is_some());
        disabled.bind(move |disabled| {
            target.update_state(&[accessible::State::Disabled(disabled)]);
            target.set_focusable(is_button && !disabled);
            target.set_cursor_from_name((is_button && !disabled).then_some("pointer"));
        });
    }
    if let Some(held) = settings.on_long_press.clone() {
        native.feel();
        let press = gtk4::GestureLongPress::new();
        let own = held.clone();
        press.connect_pressed(move |press, _, _| {
            press.set_state(gtk4::EventSequenceState::Claimed);
            guard(|| own());
        });
        native.add_controller(press);
        let right = gtk4::GestureClick::builder().button(gdk::BUTTON_SECONDARY).build();
        right.connect_pressed(move |click, _, _, _| {
            click.set_state(gtk4::EventSequenceState::Claimed);
            guard(|| held());
        });
        native.add_controller(right);
    }
    if let Some(dragged) = settings.on_drag.clone() {
        draggable(&native, dragged);
    }
    if let Some(pinched) = settings.on_pinch.clone() {
        pinchable(&native, pinched);
    }
    native
}

/// Makes a container a button, for the pointer and for the keyboard.
fn clickable(native: &BoxView, on_click: Rc<dyn Fn()>) {
    native.feel();
    native.set_focusable(true);
    native.set_cursor_from_name(Some("pointer"));
    let click = gtk4::GestureClick::new();
    let target = native.downgrade();
    let press = move |pressed| {
        if let Some(target) = target.upgrade() {
            target.press(pressed && target.is_focusable());
        }
    };
    let (down, up, stopped) = (press.clone(), press.clone(), press.clone());
    click.connect_pressed(move |_, _, _, _| down(true));
    let run = on_click.clone();
    click.connect_released(move |click, _, x, y| {
        up(false);
        let inside = click.widget().is_some_and(|own| {
            // One that is disabled cannot have the focus.
            own.is_focusable()
                && (0.0..f64::from(own.width())).contains(&x)
                && (0.0..f64::from(own.height())).contains(&y)
        });
        if inside {
            // A tap belongs to the innermost element that wants it.
            click.set_state(gtk4::EventSequenceState::Claimed);
            guard(|| run());
        }
    });
    click.connect_cancel(move |_, _| stopped(false));
    native.add_controller(click);
    let keys = gtk4::EventControllerKey::new();
    let target = native.downgrade();
    keys.connect_key_pressed(move |_, key, _, _| {
        // Not for a field inside of it.
        let has_focus = target.upgrade().is_some_and(|target| target.has_focus() && target.is_focusable());
        if has_focus && matches!(key, gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::space) {
            guard(|| on_click());
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    native.add_controller(keys);
}

fn draggable(native: &BoxView, dragged: Rc<dyn Fn(Drag)>) {
    native.feel();
    let drag = gtk4::GestureDrag::new();
    let run = dragged.clone();
    // The container may follow the pointer, and with it the place that GTK counts from.
    let start = Rc::new(Cell::new((0.0, 0.0)));
    let begins = start.clone();
    drag.connect_drag_begin(move |drag, x, y| begins.set(in_window(drag, x, y)));
    let way = move |drag: &gtk4::GestureDrag, x: f64, y: f64| {
        let Some((from_x, from_y)) = drag.start_point() else { return (x, y) };
        let (now, start) = (in_window(drag, from_x + x, from_y + y), start.get());
        (now.0 - start.0, now.1 - start.1)
    };
    let way = Rc::new(way);
    let moved = way.clone();
    drag.connect_drag_update(move |drag, x, y| {
        let (x, y) = moved(drag, x, y);
        /// Less than this is a click.
        const SLOP: f64 = 6.0;
        let is_drag = drag.current_event().is_some() && x.hypot(y) > SLOP;
        if is_drag {
            drag.set_state(gtk4::EventSequenceState::Claimed);
        }
        if drag.current_sequence().is_some_and(|own| drag.sequence_state(&own) == gtk4::EventSequenceState::Claimed)
            || is_drag
        {
            guard(|| run(Drag { x, y, done: false }));
        }
    });
    drag.connect_drag_end(move |drag, x, y| {
        let (x, y) = way(drag, x, y);
        if (x, y) != (0.0, 0.0) {
            guard(|| dragged(Drag { x, y, done: true }));
        }
    });
    native.add_controller(drag);
}

/// A point of a gesture's widget as one of the window.
fn in_window(gesture: &impl IsA<gtk4::EventController>, x: f64, y: f64) -> (f64, f64) {
    let point = gtk4::graphene::Point::new(x as f32, y as f32);
    let widget = gesture.as_ref().widget();
    let place = widget.and_then(|widget| widget.compute_point(&widget.root()?, &point));
    place.map_or((x, y), |place| (place.x().into(), place.y().into()))
}

fn pinchable(native: &BoxView, pinched: Rc<dyn Fn(Pinch)>) {
    native.feel();
    let zoom = gtk4::GestureZoom::new();
    let (run, end) = (pinched.clone(), pinched.clone());
    zoom.connect_scale_changed(move |_, scale| guard(|| run(Pinch { scale, done: false })));
    zoom.connect_end(move |zoom, _| guard(|| end(Pinch { scale: zoom.scale_delta(), done: true })));
    native.add_controller(zoom);
    // The wheel of a mouse with Ctrl, as in a browser. It ends when the wheel rests.
    let wheel = gtk4::EventControllerScroll::new(gtk4::EventControllerScrollFlags::VERTICAL);
    let (scale, turn) = (Rc::new(Cell::new(1.0)), Rc::new(Cell::new(0_u64)));
    wheel.connect_scroll(move |wheel, _, by| {
        if !wheel.current_event_state().contains(gdk::ModifierType::CONTROL_MASK) {
            return glib::Propagation::Proceed;
        }
        scale.set(scale.get() * (1.0 - by * 0.1).max(0.1));
        turn.set(turn.get() + 1);
        guard(|| pinched(Pinch { scale: scale.get(), done: false }));
        let (scale, turn, own, pinched) = (scale.clone(), turn.clone(), turn.get(), pinched.clone());
        glib::timeout_add_local_once(std::time::Duration::from_millis(200), move || {
            if turn.get() == own {
                let end = scale.replace(1.0);
                guard(|| pinched(Pinch { scale: end, done: true }));
            }
        });
        glib::Propagation::Stop
    });
    native.add_controller(wheel);
}

// ---------------------------------------------------------------------------
// Scrolling
// ---------------------------------------------------------------------------

/// Puts content into something that scrolls up and down.
pub(super) fn scroller(content: &BoxView, scrolling: &Scrolling) -> gtk4::ScrolledWindow {
    let port = gtk4::Viewport::new(None::<&gtk4::Adjustment>, None::<&gtk4::Adjustment>);
    // Otherwise it would squeeze the content, which says that it can do with nothing.
    port.set_vscroll_policy(gtk4::ScrollablePolicy::Natural);
    port.set_scroll_to_focus(true);
    port.set_child(Some(content));
    let scroll = scrolled(&port);
    follow_scrolling(&scroll, scrolling, |_| {});
    scroll
}

/// Something that scrolls up and down, without a frame of its own.
pub(super) fn scrolled(child: &impl IsA<gtk4::Widget>) -> gtk4::ScrolledWindow {
    gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .child(child)
        .build()
}

/// The container inside of something that scrolls.
pub(super) fn content_of(scroll: &gtk4::ScrolledWindow) -> Option<BoxView> {
    scroll.child()?.downcast::<gtk4::Viewport>().ok()?.child().and_downcast()
}

/// Connects a handle, and keeps the end in view.
pub(super) fn follow_scrolling(scroll: &gtk4::ScrolledWindow, scrolling: &Scrolling, to_row: impl Fn(usize) + 'static) {
    let place = scroll.vadjustment();
    let end = |place: &gtk4::Adjustment| (place.upper() - place.page_size()).max(place.lower());
    if scrolling.stick_to_end {
        let is_at_end = Rc::new(Cell::new(true));
        let now = is_at_end.clone();
        // Before the content changes, so this is what the user has chosen.
        let last = Cell::new((0.0, 0.0));
        place.connect_value_changed(move |place| {
            if last.replace((place.upper(), place.page_size())) == (place.upper(), place.page_size()) {
                now.set(place.value() >= end(place) - 1.0);
            }
        });
        place.connect_changed(move |place| {
            if is_at_end.get() {
                let place = place.clone();
                soon(move || place.set_value(end(&place)));
            }
        });
    }
    if let Some(handle) = scrolling.handle {
        handle.bind(move |wanted| {
            let place = place.clone();
            let to_row = &to_row;
            match wanted {
                ScrollTo::Row(row) => to_row(row),
                // Once what has changed now is on the screen.
                ScrollTo::Start => soon(move || place.set_value(place.lower())),
                ScrollTo::Offset(points) => soon(move || place.set_value(points.clamp(0.0, end(&place)))),
                ScrollTo::End => {
                    place.set_value(end(&place));
                    glib::timeout_add_local_once(std::time::Duration::from_millis(50), move || {
                        place.set_value(end(&place));
                    });
                }
            }
        });
    }
}

/// Loads again when something is pulled over its top, on a touchpad or a screen that can be
/// touched. A wheel stands at the top meanwhile.
pub(super) fn on_refresh(outer: &BoxView, scroll: &gtk4::ScrolledWindow, refresh: &Refresh) {
    if refresh.handler.is_none() {
        return;
    }
    let wheel = gtk4::Spinner::builder().halign(gtk4::Align::Center).valign(gtk4::Align::Start).build();
    wheel.set_margin_top(12);
    wheel.set_visible(false);
    wheel.set_can_target(false);
    outer.insert(Item::new(wheel.clone().upcast(), Wish { height: Some(44.0), ..Wish::default() }, false, None), None);
    let own = wheel.clone();
    let pulled = refresh.connect(move || {
        own.set_spinning(false);
        own.set_visible(false);
    });
    let Some(pulled) = pulled else { return };
    scroll.connect_edge_overshot(move |_, edge| {
        if edge == gtk4::PositionType::Top && !wheel.is_visible() {
            wheel.set_visible(true);
            wheel.set_spinning(true);
            guard(&pulled);
        }
    });
}

// ---------------------------------------------------------------------------
// Texts and buttons
// ---------------------------------------------------------------------------

/// A text that goes on in another line where it does not fit.
pub(super) fn label(content: &str) -> gtk4::Label {
    let native = gtk4::Label::new(Some(content));
    native.set_wrap(true);
    native.set_wrap_mode(pango::WrapMode::WordChar);
    native.set_xalign(0.0);
    native
}

/// Pango limits the lines of each paragraph, not of the whole text. With other signs for the ends of
/// its lines the text is one paragraph.
fn one_paragraph(text: String, max_lines: u32) -> String {
    if max_lines > 0 && text.contains('\n') { text.replace("\r\n", "\n").replace('\n', "\u{2028}") } else { text }
}

fn build_text(text: &crate::Text) -> gtk4::Widget {
    let native = label("");
    let (across, lines) = match text.align {
        Align::Start | Align::Stretch => (0.0, gtk4::Justification::Left),
        Align::Center => (0.5, gtk4::Justification::Center),
        Align::End => (1.0, gtk4::Justification::Right),
    };
    native.set_xalign(across);
    native.set_justify(lines);
    if text.max_lines > 0 {
        native.set_lines(text.max_lines as i32);
        native.set_ellipsize(pango::EllipsizeMode::End);
    }
    native.set_selectable(text.selectable);
    if text.selectable {
        // The first of a window gets the focus, and with it GTK marks all of its text.
        native.connect_map(|native| {
            let native = native.clone();
            soon(move || native.select_region(0, 0));
        });
    }
    // A tap on a text is one on the container around it.
    native.set_can_target(text.selectable);
    let color = text.color.clone().unwrap_or(Prop::Static(Color::Text));
    let spans = text.spans.clone();
    let (size, weight, line_height) = (text.font_size, text.weight, text.line_height);
    let (own_font, max_scale, max_lines) = (text.font.clone(), text.max_scale, text.max_lines);
    let is_selectable = text.selectable;
    if let Some(spans) = text.spans.clone() {
        native.connect_activate_link(move |_, address| {
            let mut all = spans.current().into_iter().enumerate();
            let tapped = all.find(|(number, span)| span.on_click.is_some() && address_of(*number, span) == address);
            if let Some(on_click) = tapped.and_then(|(_, span)| span.on_click) {
                guard(|| on_click());
            }
            glib::Propagation::Stop
        });
    }
    let target = native.clone();
    effect(move || {
        let look = pango::AttrList::new();
        let scale = max_scale.map_or(1.0, |max| (max / text_scale()).min(1.0));
        let usual = || f64::from(target.pango_context().font_description().map_or(0, |font| font.size()));
        if size.is_some() || scale < 1.0 {
            let size = size.map_or_else(usual, |size| pango_size(size).into());
            look.insert(pango::AttrSize::new((size * scale).round() as i32));
        }
        look.insert(pango::AttrInt::new_weight(pango_weight(weight)));
        if let Some(line_height) = line_height {
            // Unlike a size this one is in pixels, so it has to be told how large texts are.
            let height = line_height * scale * text_scale();
            look.insert(pango::AttrInt::new_line_height_absolute((height * f64::from(pango::SCALE)).round() as i32));
        }
        if let Some(family) = own_font.as_deref().or(theme().font_family()) {
            look.insert(pango::AttrString::new_family(family));
        }
        color_text(&look, rgba(color.current()), 0..u32::MAX);
        if let Some(spans) = &spans {
            let mut spans = spans.current();
            for span in &mut spans {
                span.text = one_paragraph(std::mem::take(&mut span.text), max_lines);
            }
            let has_links = spans.iter().any(|span| span.on_click.is_some());
            target.set_can_target(is_selectable || has_links);
            if has_links {
                target.set_markup(&spans.iter().enumerate().map(with_link).collect::<String>());
            } else {
                target.set_text(&spans.iter().map(|span| span.text.as_str()).collect::<String>());
            }
            let mut start = 0;
            for span in &spans {
                let end = start + span.text.len() as u32;
                look_of_span(&look, span, scale, start..end);
                start = end;
            }
        }
        target.set_attributes(Some(&look));
    });
    if text.spans.is_none() {
        let target = native.clone();
        text.content.bind(move |content| target.set_text(&one_paragraph(content, max_lines)));
    }
    native.upcast()
}

/// What GTK calls a part that can be tapped. It offers to copy that, so an address stays one.
fn address_of(number: usize, span: &crate::Span) -> String {
    span.address.clone().unwrap_or_else(|| format!("uxide-part:{number}"))
}

/// A part in the language of Pango, in which it can be a link.
fn with_link((number, span): (usize, &crate::Span)) -> String {
    let words = glib::markup_escape_text(&span.text);
    if span.on_click.is_none() {
        return words.into();
    }
    format!("<a href=\"{}\">{words}</a>", glib::markup_escape_text(&address_of(number, span)))
}

/// Adds something to the look of a part of the text, counted in bytes.
fn look_at(look: &pango::AttrList, part: &std::ops::Range<u32>, attribute: impl Into<pango::Attribute>) {
    let mut attribute = attribute.into();
    attribute.set_start_index(part.start);
    attribute.set_end_index(part.end);
    // Over what was said about the whole text.
    look.change(attribute);
}

fn color_text(look: &pango::AttrList, color: gdk::RGBA, part: std::ops::Range<u32>) {
    let share = |value: f32| (value * 65535.0).round() as u16;
    let (red, green, blue) = (share(color.red()), share(color.green()), share(color.blue()));
    look_at(look, &part, pango::AttrColor::new_foreground(red, green, blue));
    // 0 would mean that nothing is said about it.
    look_at(look, &part, pango::AttrInt::new_foreground_alpha(share(color.alpha()).max(1)));
}

fn look_of_span(look: &pango::AttrList, span: &crate::Span, scale: f64, part: std::ops::Range<u32>) {
    if let Some(color) = span.color {
        color_text(look, rgba(color), part.clone());
    }
    if let Some(color) = span.background.map(rgba) {
        let share = |value: f32| (value * 65535.0).round() as u16;
        let (red, green, blue) = (share(color.red()), share(color.green()), share(color.blue()));
        look_at(look, &part, pango::AttrColor::new_background(red, green, blue));
        look_at(look, &part, pango::AttrInt::new_background_alpha(share(color.alpha()).max(1)));
    }
    if let Some(weight) = span.weight {
        look_at(look, &part, pango::AttrInt::new_weight(pango_weight(weight)));
    }
    if span.italic {
        look_at(look, &part, pango::AttrInt::new_style(pango::Style::Italic));
    }
    // GTK draws a line below a link, unless somebody says otherwise.
    if span.underline || span.on_click.is_some() {
        let line = if span.underline { pango::Underline::Single } else { pango::Underline::None };
        look_at(look, &part, pango::AttrInt::new_underline(line));
    }
    if span.strike {
        look_at(look, &part, pango::AttrInt::new_strikethrough(true));
    }
    if let Some(family) = &span.font {
        look_at(look, &part, pango::AttrString::new_family(family));
    }
    if let Some(size) = span.font_size {
        look_at(look, &part, pango::AttrSize::new((f64::from(pango_size(size)) * scale).round() as i32));
    }
}

/// Builds a `Button`.
pub(crate) fn build_button(button: &crate::Button) -> gtk4::Widget {
    let native = gtk4::Button::new();
    let target = native.clone();
    button.label.bind(move |label| target.set_label(&label));
    let target = native.clone();
    button.disabled.bind(move |disabled| target.set_sensitive(!disabled));
    if let Some(on_click) = button.on_click.clone() {
        native.connect_clicked(move |_| guard(|| on_click()));
    }
    native.upcast()
}

/// Builds a `Switch`.
pub(crate) fn build_switch(switch: &crate::Switch) -> gtk4::Widget {
    let native = gtk4::Switch::builder().halign(gtk4::Align::Start).valign(gtk4::Align::Center).build();
    if let Some(value) = switch.value {
        let target = native.clone();
        effect(move || target.set_active(value.get()));
        native.connect_active_notify(move |native| {
            if value.is_alive() && value.get_untracked() != native.is_active() {
                guard(|| value.set(native.is_active()));
            }
        });
    }
    native.upcast()
}

/// Builds a `Spinner`.
pub(crate) fn build_spinner(_: &crate::Spinner) -> gtk4::Widget {
    let native = gtk4::Spinner::new();
    native.set_size_request(24, 24);
    native.start();
    native.upcast()
}

/// Builds an `Icon`.
pub(crate) fn build_icon(icon: &crate::Icon) -> gtk4::Widget {
    paint::icon(&icon.path, icon.size, icon.stroke, icon.color.clone().unwrap_or(Prop::Static(Color::Text))).upcast()
}

/// Builds a `Canvas`.
pub(crate) fn build_canvas(canvas: &crate::Canvas) -> gtk4::Widget {
    let native = DrawView::new(0.0);
    let size = signal(Size::default());
    native.on_resize(move |width, height| {
        soon(move || {
            let now = Size { width: width.into(), height: height.into() };
            if size.is_alive() && size.get_untracked() != now {
                size.set(now);
            }
        });
    });
    if let Some(on_hold) = canvas.on_hold.clone() {
        let hold = gtk4::GestureDrag::new();
        let (begin, update, end) = (on_hold.clone(), on_hold.clone(), on_hold);
        let start = Rc::new(Cell::new(Point::default()));
        let own = start.clone();
        hold.connect_drag_begin(move |_, x, y| {
            own.set(Point { x, y });
            guard(|| begin(Some(Point { x, y })));
        });
        hold.connect_drag_update(move |_, x, y| {
            let Point { x: from_x, y: from_y } = start.get();
            guard(|| update(Some(Point { x: from_x + x, y: from_y + y })));
        });
        hold.connect_end(move |_, _| guard(|| end(None)));
        native.add_controller(hold);
    } else {
        native.set_can_target(false);
    }
    let target = native.clone();
    let shapes = Rc::new(RefCell::new(Vec::new()));
    let own = shapes.clone();
    canvas.bind(size, move |shapes| {
        // Reads the theme too, so the canvas is drawn again with new colors.
        let _ = text_scale();
        own.replace(paint::prepare(shapes));
        target.queue_draw();
    });
    native.show(move |snapshot, view| paint::draw_shapes(snapshot, view, &shapes.borrow()));
    native.upcast()
}

/// Builds an `Image`.
pub(crate) fn build_image(image: &crate::Image) -> gtk4::Widget {
    let native = BoxView::with_role(Arrangement::Picture, gtk4::AccessibleRole::Img);
    native.set_can_target(false);
    if !image.alt.is_empty() {
        native.update_property(&[accessible::Property::Label(&image.alt)]);
    }
    native.repaint(|paint| {
        paint.corners = (image.corner_radius, image.corner_radius);
        paint.cuts = true;
    });
    let (target, color) = (native.clone(), image.placeholder.unwrap_or(Color::Surface));
    effect(move || {
        let color = rgba(color);
        target.repaint(|paint| paint.ground = Some(paint::Ground::Color(color)));
    });
    super::pictures::follow(&native, image);
    native.upcast()
}

/// Builds a `Native` element.
pub(crate) fn build_native(native: &Native) -> gtk4::Widget {
    match &native.gtk {
        Some(build) => build(),
        None => missing(&format!("`{}` has no Linux implementation", native.name)),
    }
}

/// Builds a `TextInput`.
pub(crate) fn build_text_input(input: &crate::TextInput) -> gtk4::Widget {
    if input.multiline { text_area(input) } else { text_field(input) }
}

/// The purpose of a field, for keyboards on a screen, and what they should help with.
fn purpose(input: &crate::TextInput) -> (gtk4::InputPurpose, gtk4::InputHints) {
    let purpose = match input.keyboard {
        _ if input.secure => gtk4::InputPurpose::Password,
        Keyboard::Text => gtk4::InputPurpose::FreeForm,
        Keyboard::Number => gtk4::InputPurpose::Digits,
        Keyboard::Decimal => gtk4::InputPurpose::Number,
        Keyboard::Email => gtk4::InputPurpose::Email,
        Keyboard::Phone => gtk4::InputPurpose::Phone,
        Keyboard::Url => gtk4::InputPurpose::Url,
    };
    let is_plain = input.plain || input.secure || input.keyboard != Keyboard::Text;
    (purpose, if is_plain { gtk4::InputHints::NO_SPELLCHECK } else { gtk4::InputHints::UPPERCASE_SENTENCES })
}

/// How the text in a field looks. Reads the theme.
fn field_font(input: &crate::TextInput) -> impl Fn() -> String + 'static {
    let (size, weight, own) = (input.font_size, input.weight, input.font.clone());
    move || {
        let mut rules = format!("font-weight: {};", weight.number());
        if let Some(size) = size {
            rules += &format!(" font-size: {}pt;", size * 0.75);
        }
        if let Some(family) = own.as_deref().or(theme().font_family()) {
            rules += &format!(" font-family: \"{family}\";");
        }
        rules
    }
}

/// Connects what every field has: the focus, both ways.
fn follow_focus(native: &gtk4::Widget, input: &crate::TextInput) {
    let changed = Rc::new(input.focus_changed());
    let focus = gtk4::EventControllerFocus::new();
    let own = changed.clone();
    focus.connect_enter(move |_| guard(|| own(true)));
    focus.connect_leave(move |_| guard(|| changed(false)));
    native.add_controller(focus);
    if let Some(focus) = input.focus {
        let target = native.clone();
        focus.bind(move |take| {
            let target = target.clone();
            // A field that is made now is not in the window yet.
            soon(move || {
                if take {
                    target.grab_focus();
                } else if let Some(window) = target.root().and_downcast::<gtk4::Window>() {
                    gtk4::prelude::GtkWindowExt::set_focus(&window, None::<&gtk4::Widget>);
                }
            });
        });
    }
    if input.autofocus {
        native.connect_map(|native| {
            let native = native.clone();
            soon(move || {
                native.grab_focus();
            });
        });
    }
}

fn text_field(input: &crate::TextInput) -> gtk4::Widget {
    let native = gtk4::Entry::new();
    native.set_placeholder_text(Some(&input.placeholder));
    native.set_visibility(!input.secure);
    native.set_has_frame(!input.bare);
    let (purpose, hints) = purpose(input);
    native.set_input_purpose(purpose);
    native.set_input_hints(hints);
    let bare = if input.bare {
        " background: none; border: none; box-shadow: none; outline: none; padding: 0; min-height: 0;"
    } else {
        ""
    };
    let (target, font) = (native.clone(), field_font(input));
    effect(move || styled(&target, &format!("{}{bare}", font())));
    if let Some(value) = input.value {
        let target = native.clone();
        effect(move || {
            let value = value.get();
            if target.text() != value {
                target.set_text(&value);
                target.set_position(-1);
            }
        });
        native.connect_changed(move |native| {
            let typed = native.text().to_string();
            if value.is_alive() && value.get_untracked() != typed {
                guard(|| value.set(typed));
            }
        });
    }
    if let Some(on_submit) = input.on_submit.clone() {
        native.connect_activate(move |_| guard(|| on_submit()));
    }
    follow_focus(native.upcast_ref(), input);
    native.upcast()
}

fn text_area(input: &crate::TextInput) -> gtk4::Widget {
    let native = gtk4::TextView::builder().wrap_mode(gtk4::WrapMode::WordChar).accepts_tab(false).build();
    let (purpose, hints) = purpose(input);
    native.set_input_purpose(purpose);
    native.set_input_hints(hints);
    let space = if input.bare { 0 } else { 9 };
    native.set_top_margin(space);
    native.set_bottom_margin(space);
    native.set_left_margin(space);
    native.set_right_margin(space);
    let padding = Edges { top: space.into(), bottom: space.into(), start: space.into(), end: space.into() };
    let outer = BoxView::new(Arrangement::Layers(Edges::default()));
    let hint = label(&input.placeholder);
    hint.set_can_target(false);
    hint.set_opacity(0.55);
    hint.set_valign(gtk4::Align::Start);
    let hint_box = BoxView::new(Arrangement::Flow(Flow { padding, ..Flow::column() }));
    hint_box.insert(Item::new(hint.clone().upcast(), Wish::default(), false, None), None);
    native.update_property(&[accessible::Property::Placeholder(&input.placeholder)]);
    // With a height from outside the text scrolls in it, and GTK keeps the cursor in view.
    let scrolls = input.frame.grow > 0.0 || input.frame.height.is_some();
    let inner = if scrolls { scrolled(&native).upcast() } else { native.clone().upcast() };
    outer.insert(Item::new(inner, Wish::default(), scrolls, None), None);
    outer.insert(Item::new(hint_box.upcast(), Wish::default(), false, None), None);
    if !input.bare {
        outer.repaint(|paint| {
            paint.corners = (6.0, 6.0);
            paint.borders = Edges { top: 1.0, bottom: 1.0, start: 1.0, end: 1.0 };
        });
        let target = outer.clone();
        effect(move || {
            let (color, ground) = (rgba(Color::Separator), rgba(Color::Background));
            target.repaint(|paint| {
                paint.border_color = Some(color);
                paint.ground = Some(paint::Ground::Color(ground));
            });
        });
    }
    let (target, font, shown_hint) = (native.clone(), field_font(input), hint.clone());
    effect(move || {
        let font = font();
        styled(&target, &format!("{font} background: none;"));
        styled(&shown_hint, &font);
    });
    let buffer = native.buffer();
    let content = |buffer: &gtk4::TextBuffer| buffer.text(&buffer.start_iter(), &buffer.end_iter(), true);
    let shown_hint = hint.clone();
    buffer.connect_changed(move |buffer| shown_hint.set_visible(buffer.char_count() == 0));
    if let Some(value) = input.value {
        let target = buffer.clone();
        effect(move || {
            let value = value.get();
            if content(&target) != value {
                target.set_text(&value);
            }
        });
        buffer.connect_changed(move |buffer| {
            let typed = content(buffer).to_string();
            if value.is_alive() && value.get_untracked() != typed {
                guard(|| value.set(typed));
            }
        });
    }
    if let Some(on_submit) = input.on_submit.clone() {
        let keys = gtk4::EventControllerKey::new();
        keys.connect_key_pressed(move |_, key, _, held| {
            // Return alone begins a new line.
            let is_return = matches!(key, gdk::Key::Return | gdk::Key::KP_Enter);
            if is_return && held.contains(gdk::ModifierType::CONTROL_MASK) {
                guard(|| on_submit());
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        native.add_controller(keys);
    }
    follow_focus(native.upcast_ref(), input);
    outer.upcast()
}

/// A visible note in place of an element that cannot be shown here.
pub(super) fn missing(message: &str) -> gtk4::Widget {
    let native = label(message);
    native.add_css_class("error");
    native.upcast()
}
