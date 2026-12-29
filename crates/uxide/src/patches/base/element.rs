//! Real elements, built from what a package describes.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::canvas::Mark;
use crate::patches::protocol::{
    Argument, Change, Container, Element, Event, Holder, Hue, Lines, Linked, Look, Paint, Scalar, Scrolls, Sides, Value,
};
use crate::view::{
    self, Align, Appear, Button, Canvas, Color, ContentType, Drag, Frame, Icon, Image, IntoView, Justify, Keyboard,
    Layers, List, Native, Node, Padding, Pinch, Prop, Refresh, ReturnKey, Row, ScrollView, Scrolling, Separators,
    Spinner, Stack, Switch, Tab, Tabs, Text, TextInput, View, Weight,
};
use crate::{Fill, Gradient, Point, Segment, Shape, Signal, Size, signal};
use serde::Serialize;
use serde::de::DeserializeOwned;

use super::{Base, Place};

const ALIGNS: [Align; 4] = [Align::Start, Align::Center, Align::End, Align::Stretch];
const JUSTIFIES: [Justify; 4] = [Justify::Start, Justify::Center, Justify::End, Justify::SpaceBetween];
pub(super) const WEIGHTS: [Weight; 4] = [Weight::Regular, Weight::Medium, Weight::Semibold, Weight::Bold];
const APPEARS: [Appear; 3] = [Appear::Fade, Appear::Rise, Appear::Grow];
const KEYBOARDS: [Keyboard; 6] =
    [Keyboard::Text, Keyboard::Number, Keyboard::Decimal, Keyboard::Email, Keyboard::Phone, Keyboard::Url];
const CONTENTS: [ContentType; 5] =
    [ContentType::Name, ContentType::Email, ContentType::Password, ContentType::NewPassword, ContentType::OneTimeCode];
const RETURN_KEYS: [ReturnKey; 5] =
    [ReturnKey::Done, ReturnKey::Go, ReturnKey::Next, ReturnKey::Search, ReturnKey::Send];
pub const ROLES: [Color; 10] = [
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

/// One of a list. A number outside of it cannot come from a package that fits.
fn one<T: Copy>(all: &[T], at: u8) -> T {
    all[usize::from(at).min(all.len() - 1)]
}

fn string(value: &Scalar) -> String {
    let Scalar::Text(text) = value else { return String::new() };
    text.clone()
}

fn boolean(value: &Scalar) -> bool {
    matches!(value, Scalar::Bool(true))
}

fn number(value: &Scalar) -> f64 {
    let Scalar::Number(number) = value else { return 0.0 };
    *number
}

pub fn color(hue: &Hue) -> Color {
    match hue {
        Hue::Role(role) => one(&ROLES, *role),
        Hue::Custom(own) => Color::Custom(name(own.clone())),
        Hue::Rgb(red, green, blue) => Color::Rgb(*red, *green, *blue),
    }
}

fn paint(value: &Scalar) -> Color {
    let Scalar::Paint(paint) = value else { return Color::Clear };
    plain(paint)
}

fn plain(Paint { hue, alpha }: &Paint) -> Color {
    color(hue).alpha(*alpha)
}

fn fill(value: &Scalar) -> Fill {
    let Scalar::Gradient(gradient) = value else { return paint(value).into() };
    let stops = gradient.stops.iter().map(|(at, paint)| (*at, plain(paint)));
    let gradient = match gradient.direction {
        0 => Gradient::vertical(stops),
        1 => Gradient::horizontal(stops),
        2 => Gradient::diagonal(stops),
        3 => Gradient::rising(stops),
        _ => Gradient::radial(stops),
    };
    gradient.into()
}

fn shape(shape: &crate::patches::protocol::Shape) -> Shape {
    let mark = match &shape.mark {
        crate::patches::protocol::Mark::Outline { segments, fill: inside, stroke, dash } => Mark::Outline {
            segments: segments
                .iter()
                .map(|segment| match *segment {
                    crate::patches::protocol::Segment::Move(x, y) => Segment::MoveTo(x, y),
                    crate::patches::protocol::Segment::Line(x, y) => Segment::LineTo(x, y),
                    crate::patches::protocol::Segment::Curve([a, b, c, d, x, y]) => Segment::CurveTo(a, b, c, d, x, y),
                    crate::patches::protocol::Segment::Close => Segment::Close,
                })
                .collect(),
            fill: inside.as_ref().map(|inside| fill(inside)),
            stroke: stroke.as_ref().map(|(width, color)| (*width, plain(color))),
            dash: *dash,
        },
        crate::patches::protocol::Mark::Label { text, at, size, weight, font, color, align } => Mark::Label {
            text: text.clone(),
            at: Point::from(*at),
            size: *size,
            weight: one(&WEIGHTS, *weight),
            font: font.clone(),
            color: plain(color),
            align: one(&ALIGNS, *align),
        },
    };
    Shape { mark, opacity: shape.opacity }
}

fn padding(Sides(all, [x, y, top, bottom, start, end]): &Sides) -> Padding {
    Padding { all: *all, x: *x, y: *y, top: *top, bottom: *bottom, start: *start, end: *end }
}

/// Names of modules, functions, icons and colors are `&'static str` in Uxide. There are
/// few of them, so each is kept once for as long as the app runs.
pub fn name(name: String) -> &'static str {
    thread_local! {
        static NAMES: RefCell<HashSet<&'static str>> = RefCell::default();
    }
    NAMES.with_borrow_mut(|names| match names.get(name.as_str()) {
        Some(known) => known,
        None => {
            let kept: &'static str = name.leak();
            names.insert(kept);
            kept
        }
    })
}

/// The theme as data, in the order that the package uses too.
pub fn look(theme: &crate::Theme) -> Look {
    let hex = |(red, green, blue): crate::Rgb| u32::from_be_bytes([0, red, green, blue]);
    let hue = |color: Color| match color {
        Color::Custom(name) => Hue::Custom(name.into()),
        Color::Rgb(red, green, blue) => Hue::Rgb(red, green, blue),
        role => Hue::Role(ROLES.iter().position(|own| *own == role).unwrap_or(0) as u8),
    };
    let tint = |(color, light, dark): (Color, crate::Rgb, crate::Rgb)| {
        let (light_alpha, dark_alpha) = theme.alphas_of(color);
        (hue(color), hex(light), hex(dark), light_alpha, dark_alpha)
    };
    let mut tints: Vec<_> = theme.all_colors().map(tint).collect();
    tints.sort_by_key(|(hue, ..)| format!("{hue:?}"));
    (tints, theme.font_family().map(str::to_string))
}

type Run = Option<Rc<dyn Fn()>>;

impl Base {
    fn run(&self, id: Option<u32>) -> Run {
        let (id, base) = (id?, self.clone());
        Some(Rc::new(move || base.send(Event::Call(id, Argument::Nothing))))
    }

    fn run_with<A: 'static>(&self, id: Option<u32>, argument: fn(A) -> Argument) -> Option<Rc<dyn Fn(A)>> {
        let (id, base) = (id?, self.clone());
        Some(Rc::new(move |given| base.send(Event::Call(id, argument(given)))))
    }

    /// One that can change becomes a signal, so the backend ties it to one native
    /// property as always.
    fn prop<T: Clone + 'static>(&self, value: &Value, read: fn(&Scalar) -> T) -> Prop<T> {
        let (id, now) = match value {
            Value::Fixed(value) => return Prop::Static(read(value)),
            Value::Live(id, now) => match self.since(*id) {
                Some(Change::Set(_, now)) => (*id, signal(now)),
                _ => (*id, signal(now.clone())),
            },
        };
        self.keep(|inner| &inner.values, id, now);
        Prop::Dynamic(Rc::new(move || now.with(read)))
    }

    fn maybe<T: Clone + 'static>(&self, value: &Option<Value>, read: fn(&Scalar) -> T) -> Option<Prop<T>> {
        value.as_ref().map(|value| self.prop(value, read))
    }

    /// The base's own signal for one of the package.
    fn shared<T: Serialize + DeserializeOwned + Clone + 'static>(&self, linked: &Linked<T>) -> Option<Signal<T>> {
        let (id, now) = linked.as_ref()?;
        let own = signal(now.clone());
        self.link(*id, own, crate::patches::protocol::write(now));
        Some(own)
    }

    fn frame(&self, own: &mut Frame, frame: &crate::patches::protocol::Frame) {
        let number = |value: &Option<Value>| self.maybe(value, number);
        let [width, height, min_width, max_width, opacity, offset_x, offset_y, scale, rotate, flip, spin, pulse] =
            &frame.numbers;
        own.grow = frame.grow;
        own.width = number(width);
        own.height = number(height);
        own.min_width = number(min_width);
        own.max_width = number(max_width);
        own.opacity = number(opacity);
        own.offset_x = number(offset_x);
        own.offset_y = number(offset_y);
        own.scale = number(scale);
        own.rotate = number(rotate);
        own.flip = number(flip);
        own.spin = number(spin);
        own.pulse = number(pulse);
        own.label = self.maybe(&frame.label, string);
        own.selected = self.maybe(&frame.selected, boolean);
        if let Some(id) = frame.element {
            own.element_ref = Some(self.named(id));
        }
        own.animate = frame.animate;
        own.appear = frame.appear.map(|appear| one(&APPEARS, appear));
        own.disappear = frame.disappear.map(|disappear| one(&APPEARS, disappear));
    }

    fn scrolls(&self, scrolls: &Scrolls) -> (Refresh, Scrolling) {
        let refresh = Refresh { handler: self.run(scrolls.refresh), running: self.maybe(&scrolls.refreshing, boolean) };
        let handle = scrolls.handle.map(|id| {
            let handle = crate::scroll_handle();
            self.keep(|inner| &inner.scrolls, id, handle);
            if let Some(wish) = self.since(id) {
                self.change(wish);
            }
            handle
        });
        (refresh, Scrolling { handle, stick_to_end: scrolls.stick_to_end })
    }

    /// The shapes for the size that the backend asks for. The package knows them, so it
    /// hears of each new size.
    fn canvas(&self, shapes: u32, size: u32, on_hold: Option<u32>, frame: &crate::patches::protocol::Frame) -> Node {
        // Nothing can be late here: the package draws when it hears of a size.
        let drawn = signal(Scalar::Shapes(Vec::new()));
        self.keep(|inner| &inner.values, shapes, drawn);
        let (base, last) = (self.clone(), Cell::new(Size::default()));
        let mut own = Canvas::new().shapes(move |now: Size| {
            if last.replace(now) != now {
                crate::untrack(|| base.send(Event::Call(size, Argument::Size(now.width, now.height))));
            }
            drawn.with(|drawn| match drawn {
                Scalar::Shapes(all) => all.iter().map(shape).collect(),
                _ => Vec::new(),
            })
        });
        own.on_hold = self.run_with(on_hold, |place: Option<Point>| Argument::Hold(place.map(|Point { x, y }| (x, y))));
        self.frame(&mut own.frame, frame);
        own.into_view()
    }

    pub(crate) fn element(&self, element: &Element) -> Node {
        match element {
            Element::Container(container) => self.container(container),
            Element::Text(text) => {
                let mut own = Text::new();
                own.content = self.prop(&text.content, string);
                own.font_size = text.font_size;
                own.weight = one(&WEIGHTS, text.weight);
                own.line_height = text.line_height;
                own.font = text.font.clone();
                own.color = self.maybe(&text.color, paint);
                own.align = one(&ALIGNS, text.align);
                own.max_lines = text.max_lines;
                own.max_scale = text.max_scale;
                own.selectable = text.selectable;
                self.frame(&mut own.frame, &text.frame);
                own.into_view()
            }
            Element::Button { label, on_click, disabled, frame } => {
                let mut own = Button::new();
                own.label = self.prop(label, string);
                own.on_click = self.run(*on_click);
                own.disabled = self.prop(disabled, boolean);
                self.frame(&mut own.frame, frame);
                own.into_view()
            }
            Element::Input(input) => self.input(input),
            Element::Image { source, corner_radius, placeholder, headers, alt, on_load, on_error, frame } => {
                let mut own = Image::new();
                own.source = self.prop(source, string);
                own.corner_radius = *corner_radius;
                own.placeholder = placeholder.as_ref().map(paint);
                own.headers = headers.clone();
                own.alt = alt.clone();
                own.on_load = self.run(*on_load);
                own.on_error = self.run(*on_error);
                self.frame(&mut own.frame, frame);
                own.into_view()
            }
            Element::Switch(value, frame) => {
                let mut own = Switch::new();
                own.value = self.shared(value);
                self.frame(&mut own.frame, frame);
                own.into_view()
            }
            Element::Spinner(frame) => {
                let mut own = Spinner::new();
                self.frame(&mut own.frame, frame);
                own.into_view()
            }
            Element::Icon { path, size, stroke, color, frame } => {
                let mut own = Icon::new();
                own.path = path.clone();
                own.size = *size;
                own.stroke = *stroke;
                own.color = self.maybe(color, paint);
                self.frame(&mut own.frame, frame);
                own.into_view()
            }
            Element::List(list) => self.list(list),
            Element::Native(native) if self.0.preview.is_some() && !is_of_uxide(native) => {
                super::own::not_here(&native.name)
            }
            Element::Native(native) => {
                let mut own = Native::new(native.name.clone());
                own.swift = native.swift.clone();
                own.kotlin = native.kotlin.clone();
                own.js = native.js.clone();
                own.value = self.shared(&native.value);
                own.data = self.maybe(&native.data, string);
                #[cfg(target_os = "android")]
                if native.kotlin.as_ref().is_some_and(|name| name.starts_with("dev.uxide.")) {
                    own.data = own.data.map(with_colors);
                }
                own.on_event = native.on_event.map(|id| {
                    let base = self.clone();
                    let run: view::OnEvent = Rc::new(move |event: &str| {
                        base.send(Event::Call(id, Argument::Text(event.into())));
                    });
                    run
                });
                self.frame(&mut own.frame, &native.frame);
                own.into_view()
            }
            Element::Canvas { shapes, size, on_hold, frame } => self.canvas(*shapes, *size, *on_hold, frame),
            Element::Tabs(selected, tabs) => {
                let mut own = Tabs::new();
                own.selected = self.shared(selected);
                own.children = tabs.iter().map(|tab| self.tab(tab)).collect();
                own.into_view()
            }
            Element::Stack(stack) => self.stack(stack),
            Element::Own(name, given) => super::own::build(self, name, given),
            Element::Place(id, elements) => {
                let place = match self.since(*id) {
                    Some(Change::Children(_, elements)) => Place::new(elements),
                    _ => Place::new(elements.clone()),
                };
                self.keep(|inner| &inner.places, *id, place.clone());
                self.children(place)
            }
            Element::Rows(id, rows) => {
                let mut known: HashMap<u32, Element> = rows.iter().cloned().collect();
                let mut order: Vec<u32> = rows.iter().map(|(id, _)| *id).collect();
                if let Some(Change::Rows(_, rows)) = self.since(*id) {
                    order = rows.iter().map(|(id, _)| *id).collect();
                    known.extend(rows.into_iter().filter_map(|(id, element)| Some((id, element?))));
                    known.retain(|id, _| order.contains(id));
                }
                let order = signal(order);
                let known = Rc::new(RefCell::new(known));
                self.keep(|inner| &inner.rows, *id, (order, known.clone()));
                let base = self.clone();
                let row = move |id: u32| {
                    let element = known.borrow().get(&id).cloned();
                    element.iter().map(|element| base.element(element)).collect()
                };
                Node::each_keyed(move || order.get(), |id| *id, row)
            }
        }
    }

    fn tab(&self, tab: &crate::patches::protocol::Tab) -> Node {
        // From here to `into_view` everything is in this tab.
        let mut own = Tab::new();
        self.stand(tab.place);
        own.title = tab.title.clone();
        own.icon = tab.icon.clone();
        own.badge = self.maybe(&tab.badge, string);
        own.children = tab.children.iter().map(|child| self.element(child)).collect();
        own.into_view()
    }

    fn stack(&self, stack: &crate::patches::protocol::Stack) -> Node {
        let (title, actions) = match self.since(stack.place) {
            Some(Change::Header(_, title, actions)) => (title, actions),
            _ => (stack.title.clone(), stack.actions.clone()),
        };
        let mut own = Stack::new().title(title.clone());
        self.stand(stack.place);
        let header = signal((title, actions));
        self.keep(|inner| &inner.titled, stack.place, header);
        self.title_bar(header);
        own.hide_header = stack.hide_header;
        own.children = stack.children.iter().map(|child| self.element(child)).collect();
        own.into_view()
    }

    fn input(&self, input: &crate::patches::protocol::Input) -> Node {
        let mut own = TextInput::new();
        own.value = self.shared(&input.value);
        own.placeholder = input.placeholder.clone();
        own.secure = input.secure;
        own.keyboard = one(&KEYBOARDS, input.keyboard);
        own.content = input.content.map(|content| one(&CONTENTS, content));
        own.multiline = input.multiline;
        own.autofocus = input.autofocus;
        own.plain = input.plain;
        own.bare = input.bare;
        own.font_size = input.font_size;
        own.weight = one(&WEIGHTS, input.weight);
        own.on_submit = self.run(input.on_submit);
        own.focus = input.focus.map(|id| {
            let handle = crate::focus_handle();
            self.keep(|inner| &inner.focuses, id, handle);
            if let Some(wish) = self.since(id) {
                self.change(wish);
            }
            handle
        });
        let changed = |has_it: bool| -> Run {
            let (id, base) = (input.focus_changed, self.clone());
            Some(Rc::new(move || base.send(Event::Call(id, Argument::Flag(has_it)))))
        };
        (own.on_focus, own.on_blur) = (changed(true), changed(false));
        own.return_key = input.return_key.map(|key| one(&RETURN_KEYS, key));
        self.frame(&mut own.frame, &input.frame);
        own.into_view()
    }

    fn list(&self, list: &crate::patches::protocol::List) -> Node {
        let mut own = List::new();
        own.count = self.prop(&list.count, |count| number(count) as usize);
        own.row = list.row.map(|builder| {
            let base = self.clone();
            let row: Rc<dyn Fn(Signal<usize>) -> Node> = Rc::new(move |index| base.row(builder, index));
            row
        });
        let index = |index: usize| Argument::Index(index as u64);
        own.on_select = self.run_with(list.on_select, index);
        own.on_swipe =
            list.on_swipe.as_ref().and_then(|(name, id)| Some((name.clone(), self.run_with(Some(*id), index)?)));
        own.on_move = list.on_move.map(|id| {
            let base = self.clone();
            let run: Rc<dyn Fn(usize, usize)> =
                Rc::new(move |from, to| base.send(Event::Call(id, Argument::Move(from as u64, to as u64))));
            run
        });
        own.separators = list.separators.as_ref().map(|lines| match lines {
            Lines::None => Separators::None,
            Lines::Usual => Separators::Usual,
            Lines::Inset(points) => Separators::Inset(*points),
        });
        own.row_padding = list.row_padding;
        own.gap = list.gap;
        (own.refresh, own.scrolling) = self.scrolls(&list.scrolls);
        self.frame(&mut own.frame, &list.frame);
        own.into_view()
    }

    fn container(&self, container: &Container) -> Node {
        /// The containers have the same fields, but are different types.
        macro_rules! fill {
            ($name:ident) => {{
                let mut own = $name::new();
                own.padding = padding(&container.padding);
                own.gap = container.gap;
                own.corner_radius = container.corner_radius;
                own.corner_radius_top = container.corner_radius_top;
                own.corner_radius_bottom = container.corner_radius_bottom;
                own.border = container.border;
                own.borders = padding(&container.borders);
                own.border_color = self.maybe(&container.border_color, paint);
                own.shadow = container.shadow;
                own.wrap = container.wrap;
                own.animate_layout = container.animate_layout;
                own.background = self.maybe(&container.background, fill);
                own.align = one(&ALIGNS, container.align);
                own.justify = one(&JUSTIFIES, container.justify);
                own.on_click = self.run(container.on_click);
                own.on_long_press = self.run(container.on_long_press);
                own.on_drag = self.run_with(container.on_drag, |Drag { x, y, done }| Argument::Drag { x, y, done });
                own.on_pinch =
                    self.run_with(container.on_pinch, |Pinch { scale, done }| Argument::Pinch { scale, done });
                own.disabled = self.maybe(&container.disabled, boolean);
                (own.refresh, own.scrolling) = self.scrolls(&container.scrolls);
                own.children = container.children.iter().map(|child| self.element(child)).collect();
                self.frame(&mut own.frame, &container.frame);
                // Not `into_view`: the package has dimmed a disabled one already.
                Node::$name(own)
            }};
        }
        match container.holder {
            Holder::View => fill!(View),
            Holder::Row => fill!(Row),
            Holder::ScrollView => fill!(ScrollView),
            Holder::Layers => fill!(Layers),
        }
    }
}

/// Whether every app can have this element. The code of others is only in their own app.
fn is_of_uxide(native: &crate::patches::protocol::Native) -> bool {
    let (name, own) =
        if cfg!(target_os = "android") { (&native.kotlin, "dev.uxide.") } else { (&native.swift, "Uxide") };
    name.as_ref().is_some_and(|name| name.starts_with(own))
}

/// The controls of Uxide want the colors of the theme from Rust on Android, which a package
/// does not know in this form.
#[cfg(target_os = "android")]
fn with_colors(data: Prop<String>) -> Prop<String> {
    Prop::Dynamic(Rc::new(move || {
        let colors = format!(r#""colors":{}"#, crate::controls::colors());
        data.current().replacen(r#""colors":null"#, &colors, 1)
    }))
}
