//! Elements as data.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use protocol::{
    Argument, Change, Container, Element, Holder, Hue, Input, Lines, Linked, List, Paint, Scalar, ScrollWish, Scrolls,
    Sides, Value,
};
use serde::Serialize;
use serde::de::DeserializeOwned;
use uxide::view::{self, Color, KeyedRows, Node, Prop, Separators};
use uxide::{Fill, Scope, ScrollTo, Signal, effect};

use crate::{Builder, fresh, keep, link, listen, missing, own_of, tell};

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

fn paint(color: Color) -> Scalar {
    let (color, alpha) = color.parts();
    Scalar::Paint(Paint { hue: hue(color), alpha })
}

fn fill(fill: Fill) -> Scalar {
    match fill {
        Fill::Color(color) => paint(color),
        Fill::Gradient(_) => missing("Gradient"),
    }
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
    link(id, own, protocol::write(&now));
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

fn frame(frame: &view::Frame) -> protocol::Frame {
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
    protocol::Frame {
        grow: frame.grow,
        numbers: numbers.map(|prop| maybe(prop, Scalar::Number)),
        label: maybe(&frame.label, Scalar::Text),
        selected: maybe(&frame.selected, Scalar::Bool),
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
        Node::Text(text) => Element::Text(Box::new(protocol::Text {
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
            Element::Native(Box::new(protocol::Native {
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
        other => missing(other.name()),
    }
}
