//! Elements as data.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::canvas::Mark;
use crate::patches::protocol::{
    Argument, Change, Container, Element, Holder, Hue, Input, Lines, Linked, List, Paint, Scalar, ScrollWish, Scrolls,
    Sides, Value,
};
use crate::view::{self, Color, KeyedRows, Node, Prop, Separators};
use crate::{ElementRef, Fill, Point, Scope, ScrollTo, Segment, Shape, Signal, Size, effect, signal};
use serde::Serialize;
use serde::de::DeserializeOwned;

use super::{Builder, follow_header, fresh, keep, link, listen, missing, own_of, tell};

const ROLES: [Color; 10] = [
    Color::Text,
    Color::SecondaryText,
    Color::Background,
    Color::Surface,
    Color::Accent,
    Color::OnAccent,
    Color::Warning,
    Color::Danger,
    Color::Success,
    Color::Separator,
];

pub fn hue(color: Color) -> Hue {
    match color {
        Color::Custom(name) => Hue::Custom(name.into()),
        Color::Rgb(red, green, blue) => Hue::Rgb(red, green, blue),
        role => Hue::Role(ROLES.iter().position(|own| *own == role).unwrap_or(0) as u8),
    }
}

pub fn color(hue: Hue) -> Color {
    match hue {
        // A color of the app keeps its name for as long as the app runs, and there are few.
        Hue::Custom(name) => Color::Custom(name.leak()),
        Hue::Rgb(red, green, blue) => Color::Rgb(red, green, blue),
        Hue::Role(role) => ROLES[usize::from(role).min(ROLES.len() - 1)],
    }
}

fn paint(color: Color) -> Scalar {
    let (color, alpha) = color.parts();
    Scalar::Paint(Paint { hue: hue(color), alpha })
}

fn fill(fill: Fill) -> Scalar {
    match fill {
        Fill::Color(color) => paint(color),
        Fill::Gradient(gradient) => {
            let ends = gradient.ends();
            let direction = DIRECTIONS.iter().position(|own| *own == ends).unwrap_or_else(|| missing("Gradient"));
            let stop = |(at, color, alpha): (f64, Color, f64)| (at, Paint { hue: hue(color), alpha });
            let stops = gradient.stops().into_iter().map(stop).collect();
            Scalar::Gradient(crate::patches::protocol::Gradient { direction: direction as u8, stops })
        }
    }
}

type Place = (f64, f64);

/// vertical, horizontal, diagonal, rising, radial
const DIRECTIONS: [Option<(Place, Place)>; 5] = [
    Some(((0.0, 0.0), (0.0, 1.0))),
    Some(((0.0, 0.0), (1.0, 0.0))),
    Some(((0.0, 0.0), (1.0, 1.0))),
    Some(((0.0, 1.0), (1.0, 0.0))),
    None,
];

fn plain(color: Color) -> Paint {
    let (color, alpha) = color.parts();
    Paint { hue: hue(color), alpha }
}

fn shape(shape: Shape) -> crate::patches::protocol::Shape {
    let mark = match shape.mark {
        Mark::Outline { segments, fill: inside, stroke, dash } => crate::patches::protocol::Mark::Outline {
            segments: segments
                .into_iter()
                .map(|segment| match segment {
                    Segment::MoveTo(x, y) => crate::patches::protocol::Segment::Move(x, y),
                    Segment::LineTo(x, y) => crate::patches::protocol::Segment::Line(x, y),
                    Segment::CurveTo(a, b, c, d, x, y) => crate::patches::protocol::Segment::Curve([a, b, c, d, x, y]),
                    Segment::Close => crate::patches::protocol::Segment::Close,
                })
                .collect(),
            fill: inside.map(|inside| Box::new(fill(inside))),
            stroke: stroke.map(|(width, color)| (width, plain(color))),
            dash,
        },
        Mark::Label { text, at, size, weight, font, color, align } => crate::patches::protocol::Mark::Label {
            text,
            at: (at.x, at.y),
            size,
            weight: weight as u8,
            font,
            color: plain(color),
            align: align as u8,
        },
    };
    crate::patches::protocol::Shape { mark, opacity: shape.opacity }
}

/// Never runs. It stops compiling when an element gets a property that is not here, which
/// would otherwise be lost on its way to the base without a word. Whoever adds one here
/// has to send it too. `Frame` has private fields, so it is not among them. `columns` of a
/// list are rows by now.
#[allow(dead_code, clippy::too_many_arguments)]
fn every_property(
    view::Text {
        content: _,
        font_size: _,
        weight: _,
        line_height: _,
        font: _,
        color: _,
        align: _,
        max_lines: _,
        max_scale: _,
        selectable: _,
        // Not sent: only windows show these looks, patches are for phones, and `content` has the
        // text. The day a phone shows them they need a place in the protocol. The same holds for
        // the `font` of a field, and its `max_lines`: a field without grows with its text.
        spans: _,
        frame: _,
    }: view::Text,
    view::Button { label: _, on_click: _, disabled: _, frame: _ }: view::Button,
    view::TextInput {
        value: _,
        placeholder: _,
        secure: _,
        keyboard: _,
        content: _,
        multiline: _,
        max_lines: _,
        autofocus: _,
        plain: _,
        bare: _,
        font_size: _,
        weight: _,
        font: _,
        on_submit: _,
        focus: _,
        on_focus: _,
        on_blur: _,
        return_key: _,
        frame: _,
    }: view::TextInput,
    view::Image { source: _, corner_radius: _, placeholder: _, headers: _, alt: _, on_load: _, on_error: _, frame: _ }: view::Image,
    view::Switch { value: _, checked: _, on_change: _, frame: _ }: view::Switch,
    view::Spinner { frame: _ }: view::Spinner,
    view::Icon { path: _, size: _, stroke: _, color: _, frame: _ }: view::Icon,
    view::Canvas { shapes: _, on_hold: _, frame: _ }: view::Canvas,
    view::List {
        count: _,
        row: _,
        on_select: _,
        on_swipe: _,
        on_move: _,
        separators: _,
        row_padding: _,
        columns: _,
        gap: _,
        refresh: _,
        scrolling: _,
        frame: _,
    }: view::List,
    view::View {
        padding: _,
        gap: _,
        background: _,
        corner_radius: _,
        border: _,
        borders: _,
        corner_radius_top: _,
        corner_radius_bottom: _,
        shadow: _,
        wrap: _,
        animate_layout: _,
        border_color: _,
        align: _,
        justify: _,
        on_click: _,
        on_long_press: _,
        on_drag: _,
        on_pinch: _,
        disabled: _,
        refresh: _,
        scrolling: _,
        children: _,
        frame: _,
    }: view::View,
    view::Refresh { handler: _, running: _ }: view::Refresh,
    view::Scrolling { handle: _, stick_to_end: _ }: view::Scrolling,
) {
}

/// A property. One that depends on signals gets an effect, which sends each new value.
fn value<T: Clone + 'static>(prop: &Prop<T>, scalar: fn(T) -> Scalar) -> Value {
    let compute = match prop {
        Prop::Static(value) => return Value::Fixed(scalar(value.clone())),
        Prop::Dynamic(compute) => compute.clone(),
    };
    let id = fresh();
    let first = Rc::new(RefCell::new(None));
    let (slot, is_known) = (first.clone(), Cell::new(false));
    effect(move || {
        let now = scalar(compute());
        if is_known.replace(true) {
            tell(Change::Set(id, now));
        } else {
            slot.replace(Some(now));
        }
    });
    let now = first.take().expect("an effect runs at once");
    Value::Live(id, now)
}

fn maybe<T: Clone + 'static>(prop: &Option<Prop<T>>, scalar: fn(T) -> Scalar) -> Option<Value> {
    prop.as_ref().map(|prop| value(prop, scalar))
}

/// A signal of the app that an element changes too.
fn shared<T: Serialize + DeserializeOwned + Clone + 'static>(own: Option<Signal<T>>) -> Linked<T> {
    let own = own?;
    let (id, now) = (fresh(), own.get_untracked());
    link(id, own, crate::patches::protocol::write(&now));
    Some((id, now))
}

fn handler(run: &Option<Rc<dyn Fn()>>) -> Option<u32> {
    let run = run.clone()?;
    Some(listen(move |_| run()))
}

fn index_handler(run: &Option<Rc<dyn Fn(usize)>>) -> Option<u32> {
    let run = run.clone()?;
    Some(listen(move |argument| {
        if let Argument::Index(index) = argument {
            run(index as usize);
        }
    }))
}

fn frame(frame: &view::Frame) -> crate::patches::protocol::Frame {
    let numbers = [
        &frame.width,
        &frame.height,
        &frame.min_width,
        &frame.max_width,
        &frame.opacity,
        &frame.offset_x,
        &frame.offset_y,
        &frame.scale,
        &frame.rotate,
        &frame.flip,
        &frame.spin,
        &frame.pulse,
    ];
    crate::patches::protocol::Frame {
        grow: frame.grow,
        numbers: numbers.map(|prop| maybe(prop, Scalar::Number)),
        label: maybe(&frame.label, Scalar::Text),
        selected: maybe(&frame.selected, Scalar::Bool),
        element: frame.element_ref.map(ElementRef::id),
        animate: frame.animate,
        appear: frame.appear.map(|appear| appear as u8),
        disappear: frame.disappear.map(|disappear| disappear as u8),
    }
}

fn sides(padding: &view::Padding) -> Sides {
    Sides(padding.all, [padding.x, padding.y, padding.top, padding.bottom, padding.start, padding.end])
}

fn scrolls(refresh: &view::Refresh, scrolling: &view::Scrolling) -> Scrolls {
    let handle = scrolling.handle.map(|handle| {
        let id = fresh();
        handle.bind(move |place| {
            let wish = match place {
                ScrollTo::Start => ScrollWish::Start,
                ScrollTo::End => ScrollWish::End,
                ScrollTo::Offset(points) => ScrollWish::Offset(points),
                ScrollTo::Row(row) => ScrollWish::Row(row as u64),
            };
            tell(Change::Scroll(id, wish));
        });
        id
    });
    Scrolls {
        refresh: handler(&refresh.handler),
        refreshing: maybe(&refresh.running, Scalar::Bool),
        handle,
        stick_to_end: scrolling.stick_to_end,
    }
}

/// The containers have the same fields, but are different types.
macro_rules! container {
    ($element:expr, $holder:expr) => {{
        let element = $element;
        let on_drag = element.on_drag.clone().map(|run| {
            listen(move |argument| {
                if let Argument::Drag { x, y, done } = argument {
                    run(view::Drag { x, y, done });
                }
            })
        });
        let on_pinch = element.on_pinch.clone().map(|run| {
            listen(move |argument| {
                if let Argument::Pinch { scale, done } = argument {
                    run(view::Pinch { scale, done });
                }
            })
        });
        Element::Container(Box::new(Container {
            holder: $holder,
            padding: sides(&element.padding),
            gap: element.gap,
            corner_radius: element.corner_radius,
            corner_radius_top: element.corner_radius_top,
            corner_radius_bottom: element.corner_radius_bottom,
            border: element.border,
            borders: sides(&element.borders),
            border_color: maybe(&element.border_color, paint),
            shadow: element.shadow,
            wrap: element.wrap,
            animate_layout: element.animate_layout,
            background: maybe(&element.background, fill),
            align: element.align as u8,
            justify: element.justify as u8,
            on_click: handler(&element.on_click),
            on_long_press: handler(&element.on_long_press),
            on_drag,
            on_pinch,
            disabled: maybe(&element.disabled, Scalar::Bool),
            scrolls: scrolls(&element.refresh, &element.scrolling),
            children: describe_all(&element.children),
            frame: frame(&element.frame),
        }))
    }};
}

pub fn describe_all(nodes: &[Node]) -> Vec<Element> {
    let mut elements = Vec::with_capacity(nodes.len());
    for node in nodes {
        match node {
            Node::Fragment(nodes) => elements.extend(describe_all(nodes)),
            node => elements.push(describe(node)),
        }
    }
    elements
}

fn describe(node: &Node) -> Element {
    match node {
        Node::View(view) => container!(view, Holder::View),
        Node::Row(row) => container!(row, Holder::Row),
        Node::ScrollView(view) => container!(view, Holder::ScrollView),
        Node::Layers(layers) => container!(layers, Holder::Layers),
        Node::Text(text) => Element::Text(Box::new(crate::patches::protocol::Text {
            content: value(&text.content, Scalar::Text),
            font_size: text.font_size,
            weight: text.weight as u8,
            line_height: text.line_height,
            font: text.font.clone(),
            color: maybe(&text.color, paint),
            align: text.align as u8,
            max_lines: text.max_lines,
            max_scale: text.max_scale,
            selectable: text.selectable,
            frame: frame(&text.frame),
        })),
        Node::Button(button) => Element::Button {
            label: value(&button.label, Scalar::Text),
            on_click: handler(&button.on_click),
            disabled: value(&button.disabled, Scalar::Bool),
            frame: frame(&button.frame),
        },
        Node::TextInput(input) => {
            let changed = input.focus_changed();
            let focus = input.focus.map(|focus| {
                let id = fresh();
                focus.bind(move |take| tell(Change::Focus(id, take)));
                id
            });
            Element::Input(Box::new(Input {
                value: shared(input.value),
                placeholder: input.placeholder.clone(),
                secure: input.secure,
                keyboard: input.keyboard as u8,
                content: input.content.map(|content| content as u8),
                multiline: input.multiline,
                autofocus: input.autofocus,
                plain: input.plain,
                bare: input.bare,
                font_size: input.font_size,
                weight: input.weight as u8,
                on_submit: handler(&input.on_submit),
                focus,
                focus_changed: listen(move |argument| changed(argument == Argument::Flag(true))),
                return_key: input.return_key.map(|key| key as u8),
                frame: frame(&input.frame),
            }))
        }
        Node::Image(image) => Element::Image {
            source: value(&image.source, Scalar::Text),
            corner_radius: image.corner_radius,
            placeholder: image.placeholder.map(paint),
            headers: image.headers.clone(),
            alt: image.alt.clone(),
            on_load: handler(&image.on_load),
            on_error: handler(&image.on_error),
            frame: frame(&image.frame),
        },
        Node::Switch(switch) => Element::Switch(shared(switch.value), frame(&switch.frame)),
        Node::Spinner(spinner) => Element::Spinner(frame(&spinner.frame)),
        Node::Icon(icon) => Element::Icon {
            path: icon.path.clone(),
            size: icon.size,
            stroke: icon.stroke,
            color: maybe(&icon.color, paint),
            frame: frame(&icon.frame),
        },
        Node::List(list) => {
            let row = list.row.clone().map(|build| {
                let id = fresh();
                keep(|state| &state.builders, id, Builder::Row(build));
                id
            });
            let on_move = list.on_move.clone().map(|run| {
                listen(move |argument| {
                    if let Argument::Move(from, to) = argument {
                        run(from as usize, to as usize);
                    }
                })
            });
            let on_swipe = list.on_swipe.clone().map(|(name, run)| (name, index_handler(&Some(run)).unwrap_or(0)));
            Element::List(Box::new(List {
                count: value(&list.count, |count| Scalar::Number(count as f64)),
                row,
                on_select: index_handler(&list.on_select),
                on_swipe,
                on_move,
                separators: list.separators.map(|separators| match separators {
                    Separators::None => Lines::None,
                    Separators::Usual => Lines::Usual,
                    Separators::Inset(points) => Lines::Inset(points),
                }),
                row_padding: list.row_padding,
                gap: list.gap,
                scrolls: scrolls(&list.refresh, &list.scrolling),
                frame: frame(&list.frame),
            }))
        }
        Node::Canvas(canvas) => {
            let (id, size) = (fresh(), signal(Size::default()));
            canvas.bind(size, move |shapes| {
                tell(Change::Set(id, Scalar::Shapes(shapes.into_iter().map(shape).collect())));
            });
            let on_hold = canvas.on_hold.clone().map(|run| {
                listen(move |argument| {
                    if let Argument::Hold(place) = argument {
                        run(place.map(Point::from));
                    }
                })
            });
            Element::Canvas {
                shapes: id,
                size: listen(move |argument| {
                    if let Argument::Size(width, height) = argument {
                        size.set(Size { width, height });
                    }
                }),
                on_hold,
                frame: frame(&canvas.frame),
            }
        }
        Node::Native(native) => {
            if let Some((name, given)) = own_of(&native.name) {
                return Element::Own(name, given);
            }
            let on_event = native.on_event.clone().map(|run| {
                listen(move |argument| {
                    if let Argument::Text(event) = argument {
                        run(&event);
                    }
                })
            });
            Element::Native(Box::new(crate::patches::protocol::Native {
                name: native.name.clone(),
                swift: native.swift.clone(),
                kotlin: native.kotlin.clone(),
                js: native.js.clone(),
                value: shared(native.value),
                data: maybe(&native.data, Scalar::Text),
                on_event,
                frame: frame(&native.frame),
            }))
        }
        Node::Dynamic(dynamic) => {
            let id = fresh();
            let first = Rc::new(RefCell::new(None));
            let (slot, dynamic, is_known) = (first.clone(), dynamic.clone(), Cell::new(false));
            let shown = RefCell::new(None);
            effect(move || {
                let Some((nodes, scope)) = dynamic.render() else { return };
                // As in the backends: the old children stop before the new ones are built.
                let old = shown.take();
                drop(old);
                let (elements, effects) = Scope::run(|| describe_all(&nodes));
                shown.replace(Some((effects, scope)));
                if is_known.replace(true) {
                    tell(Change::Children(id, elements));
                } else {
                    slot.replace(Some(elements));
                }
            });
            Element::Place(id, first.take().unwrap_or_default())
        }
        Node::Keyed(keyed) => {
            let id = fresh();
            let first = Rc::new(RefCell::new(None));
            let (slot, keyed, is_known) = (first.clone(), keyed.clone(), Cell::new(false));
            let shown = RefCell::new(KeyedRows::<u32>::default());
            effect(move || {
                let new = RefCell::new(Vec::new());
                let build = |node: &Node| {
                    let (id, element) = (fresh(), describe(node));
                    new.borrow_mut().push((id, element));
                    id
                };
                let mut rows = shown.take();
                keyed.update(&mut rows, build, |_| {}, |_, _| {});
                let mut new = new.into_inner();
                let mut take = |id: u32| {
                    let at = new.iter().position(|(own, _)| *own == id)?;
                    Some(new.swap_remove(at).1)
                };
                let all: Vec<_> = rows.iter().map(|id| (*id, take(*id))).collect();
                shown.replace(rows);
                if is_known.replace(true) {
                    tell(Change::Rows(id, all));
                } else {
                    slot.replace(Some(all));
                }
            });
            let rows = first.take().unwrap_or_default();
            Element::Rows(id, rows.into_iter().filter_map(|(id, element)| Some((id, element?))).collect())
        }
        // Tabs, stacks and routes stay in the native part of an app.
        Node::Tabs(tabs) => {
            let tabs_of = |child: &Node| if let Node::Tab(tab) = child { Some(describe_tab(tab)) } else { None };
            Element::Tabs(shared(tabs.selected), tabs.children.iter().filter_map(tabs_of).collect())
        }
        Node::Stack(stack) => describe_stack(stack),
        other => missing(other.name()),
    }
}

/// The number that a stack or a tab has got where it began.
fn place(number: Option<u64>) -> u32 {
    number.and_then(|number| number.try_into().ok()).unwrap_or_else(fresh)
}

fn describe_tab(tab: &view::Tab) -> crate::patches::protocol::Tab {
    crate::patches::protocol::Tab {
        place: place(tab.place.number()),
        title: tab.title.clone(),
        icon: tab.icon.clone(),
        badge: maybe(&tab.badge, Scalar::Text),
        children: describe_all(&tab.children),
    }
}

fn describe_stack(stack: &view::Stack) -> Element {
    let place = place(stack.place);
    let first = Rc::new(RefCell::new(None));
    let (slot, is_known) = (first.clone(), Cell::new(false));
    follow_header(stack.header, move |title, actions| {
        if is_known.replace(true) {
            tell(Change::Header(place, title, actions));
        } else {
            slot.replace(Some((title, actions)));
        }
    });
    let (title, actions) = first.take().expect("an effect runs at once");
    Element::Stack(Box::new(crate::patches::protocol::Stack {
        place,
        title,
        actions,
        hide_header: stack.hide_header,
        children: describe_all(&stack.children),
    }))
}
