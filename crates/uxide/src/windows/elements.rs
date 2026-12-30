//! One function for each element that makes its view.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use windows_core::Interface;

use super::bindings::{
    AutomationProperties, Button, ButtonBase, ContentControl, Control, Deferral, FocusState, FontFamily, FontStyle,
    FontWeight, FrameworkElement, HorizontalAlignment, Inline, InputScope, InputScopeName, InputScopeNameValue,
    LineStackingStrategy, PasswordBox, ProgressRing, RefreshContainer, Run, ScrollBarVisibility, ScrollMode,
    ScrollViewer, TextAlignment, TextBlock, TextBox, TextDecorations, TextElement, TextHighlighter, TextRange,
    TextTrimming, TextWrapping, Thickness, ToggleButton, ToggleSwitch, ToolTipService, UIElement, VerticalAlignment,
    VirtualKey,
};
use super::boxes::{Arrangement, BoxView, Built, Item, Region, view};
use super::motion::follow_look;
use super::{ELEMENTS, Here, base, did, keep, look, on_loaded, say, soon, text_of, touch};
use crate::handles::ScrollTo;
use crate::late;
use crate::layout::{Flow, Wish};
use crate::platform::guard;
use crate::reactive::{Scope, effect, on_cleanup};
use crate::theme::theme;
use crate::view::{Align, Color, Edges, Frame, Keyboard, KeyedRows, Native, Node, Prop, Refresh, Scrolling};
use crate::window::text_scale;

/// The size of a text that names none. That of WinUI.
const USUAL: f64 = 14.0;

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
        touch::surface(
            $arrangement,
            touch::Surface {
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
        native.into()
    }};
}

/// A container with the look and the behaviour of a `View`, without its children.
pub(super) fn surface_of_view(view: &crate::View, arrangement: Arrangement) -> BoxView {
    surface_of!(view, arrangement)
}

/// Makes the view of a custom element on Windows.
pub type NativeView = Rc<dyn Fn() -> windows_core::IInspectable>;

impl Native {
    /// Sets what this element is on Windows: a function that makes its view, a `UIElement` of WinUI. It
    /// runs once, when the element is placed on the screen. What it connects to signals with `effect`
    /// ends with the element. `#[component(windows)]` calls it.
    #[doc(hidden)]
    pub fn widget<V: Interface>(mut self, build: impl FnOnce() -> V + 'static) -> Self {
        let build = Cell::new(Some(build));
        self.windows = Some(Rc::new(move || {
            let build = build.take().expect("an element is placed once");
            base(&build())
        }));
        self
    }
}

// ---------------------------------------------------------------------------
// The tree
// ---------------------------------------------------------------------------

/// Creates the view for one element and, recursively, its children.
pub(super) fn build(node: &Node) -> Rc<Item> {
    let _inside = crate::inspect::enter(node);
    let built = build_element(node);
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
    let fills = matches!(node, Node::List(_) | Node::ScrollView(_) | Node::Stack(_) | Node::Tabs(_) | Node::Canvas(_));
    let item = Item::new(built, wish, fills, node.frame());
    if let Some(frame) = node.frame() {
        apply_frame(&item, frame);
    }
    item
}

/// Applies what every visible element has.
fn apply_frame(item: &Rc<Item>, frame: &Frame) {
    let Some(native) = item.view() else { return };
    if let Some(element) = frame.element_ref {
        let id = element.id();
        ELEMENTS.with_borrow_mut(|all| all.insert(id, native.clone()));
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
        let target = native.clone();
        // What a screen reader says of a button without words, the pointer shows when it rests there.
        let is_button = target.cast::<Button>().is_ok() || touch::is_button(&target);
        label.bind(move |label| {
            did(AutomationProperties::SetName(&target, &label));
            if is_button {
                did(ToolTipService::SetToolTip(&target, &text_of(&label)));
            }
        });
    }
    if let Some(selected) = &frame.selected {
        let target = item.clone();
        selected.bind(move |selected| match &target.built {
            Built::Box(view) => view.0.selected.set(Some(selected)),
            // Only a `Button`, see `build_button`.
            built => {
                if let Built::View(view) = built
                    && let Ok(button) = view.cast::<ToggleButton>()
                {
                    did(button.SetIsChecked(Some(selected)));
                }
            }
        });
    }
    follow_look(item, frame);
}

fn build_element(node: &Node) -> Built {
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
            outer.insert(Item::plain(Built::Scroll(refreshable(&scroll, &view.refresh), content), true));
            outer.into()
        }
        Node::Fragment(children) => {
            let region = Rc::new(Region::default());
            children.iter().for_each(|child| region.insert(build(child), None));
            region.into()
        }
        Node::Dynamic(dynamic) => {
            let region = Rc::new(Region::default());
            let (target, dynamic) = (region.clone(), dynamic.clone());
            // Owns the effects of the current children, so they stop with them.
            let children_scope = RefCell::new(None);
            effect(move || {
                let Some((nodes, state)) = dynamic.render() else {
                    return;
                };
                target.items().iter().for_each(|item| target.take_away(item));
                children_scope.replace(None);
                let ((), scope) = Scope::run(|| nodes.iter().for_each(|node| target.insert(build(node), None)));
                children_scope.replace(Some((scope, state)));
                target.show();
            });
            region.into()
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
    container.insert_all(children.iter().map(build).collect());
}

/// Builds the rows of a `for` with a key.
pub(crate) fn build_keyed(keyed: &crate::view::Keyed) -> Built {
    let region = Rc::new(Region::default());
    let (target, keyed) = (region.clone(), keyed.clone());
    let mut shown = KeyedRows::default();
    effect(move || {
        keyed.update(
            &mut shown,
            build,
            |row| target.take_away(row),
            |row, position| target.insert(row.clone(), Some(position)),
        );
        target.show();
    });
    region.into()
}

/// A visible note in place of an element that cannot be shown here.
pub(super) fn missing(message: &str) -> Built {
    say(message.to_string());
    let text = crate::Text {
        content: message.to_string().into(),
        color: Some(Prop::Static(Color::Danger)),
        ..Default::default()
    };
    build_text(&text)
}

/// Builds a `Native` element.
pub(crate) fn build_native(native: &Native) -> Built {
    match &native.windows {
        Some(build) => match build().cast::<UIElement>() {
            Ok(native) => Built::View(native),
            Err(_) => missing(&format!("`{}` made something that is no `UIElement`", native.name)),
        },
        None => missing(&format!("`{}` has no Windows implementation", native.name)),
    }
}

// ---------------------------------------------------------------------------
// Scrolling
// ---------------------------------------------------------------------------

/// Puts content into something that scrolls up and down.
pub(super) fn scroller(content: &BoxView, scrolling: &Scrolling) -> ScrollViewer {
    let scroll = scrolled(&content.element());
    follow_scrolling(&scroll, &base(content.panel()), scrolling, |_| {});
    scroll
}

/// Something that scrolls up and down.
pub(super) fn scrolled(child: &UIElement) -> ScrollViewer {
    let scroll = did(ScrollViewer::new());
    did(scroll.SetHorizontalScrollMode(ScrollMode::Disabled));
    did(scroll.SetHorizontalScrollBarVisibility(ScrollBarVisibility::Disabled));
    did(scroll.SetVerticalScrollMode(ScrollMode::Auto));
    did(scroll.SetVerticalScrollBarVisibility(ScrollBarVisibility::Auto));
    did(base::<ContentControl>(&scroll).SetContent(child));
    scroll
}

/// Goes to a place, now or with a movement.
pub(super) fn scroll_to(scroll: &ScrollViewer, place: f64) {
    let _ = did(scroll.ChangeViewWithOptionalAnimation(None, Some(place.max(0.0)), None, true));
}

/// Connects a handle, and keeps the end in view.
pub(super) fn follow_scrolling(
    scroll: &ScrollViewer,
    content: &FrameworkElement,
    scrolling: &Scrolling,
    to_row: impl Fn(usize) + 'static,
) {
    if scrolling.stick_to_end {
        let is_at_end = Rc::new(Cell::new(true));
        let (now, own) = (is_at_end.clone(), did(scroll.downgrade()));
        // While the content grows the place stays, so only a movement tells what the user has chosen.
        let last = Cell::new((0.0, 0.0));
        let handler = Here::new(move || {
            let Some(scroll) = own.upgrade() else { return };
            let (size, end) = (did(scroll.ExtentHeight()), did(scroll.ScrollableHeight()));
            let same = (size, did(scroll.ViewportHeight()));
            if last.replace(same) == same {
                now.set(did(scroll.VerticalOffset()) >= end - 1.0);
            }
        });
        keep(did(scroll.ViewChanged(move |_, _| guard(&*handler))));
        let own = did(scroll.downgrade());
        let to_end = Here::new(move || {
            if let (true, Some(scroll)) = (is_at_end.get(), own.upgrade()) {
                soon(move || scroll_to(&scroll, did(scroll.ScrollableHeight())));
            }
        });
        let to_end = Rc::new(to_end);
        for view in [content, &base::<FrameworkElement>(scroll)] {
            let to_end = Here::new(to_end.clone());
            keep(did(view.SizeChanged(move |_, _| guard(&***to_end))));
        }
    }
    if let Some(handle) = scrolling.handle {
        let scroll = scroll.clone();
        handle.bind(move |wanted| {
            let scroll = scroll.clone();
            // Once what has changed now is on the screen.
            match wanted {
                ScrollTo::Row(row) => to_row(row),
                ScrollTo::Start => soon(move || scroll_to(&scroll, 0.0)),
                ScrollTo::Offset(points) => soon(move || scroll_to(&scroll, points)),
                ScrollTo::End => soon(move || {
                    did(base::<UIElement>(&scroll).UpdateLayout());
                    scroll_to(&scroll, did(scroll.ScrollableHeight()));
                }),
            }
        });
    }
}

/// Puts something that scrolls into the control that loads again when a finger pulls it.
pub(super) fn refreshable(scroll: &ScrollViewer, refresh: &Refresh) -> UIElement {
    let waiting: Rc<RefCell<Option<Deferral>>> = Rc::default();
    let own = waiting.clone();
    let pulled = refresh.connect(move || {
        if let Some(waiting) = own.take() {
            did(waiting.Complete());
        }
    });
    let Some(pulled) = pulled else { return base(scroll) };
    let native = did(RefreshContainer::new());
    did(base::<ContentControl>(&native).SetContent(scroll));
    let own = Here::new((waiting, pulled));
    keep(did(native.RefreshRequested(move |_, asked| {
        guard(|| {
            let Some(asked) = asked.as_ref() else { return };
            own.0.replace(Some(did(asked.GetDeferral())));
            own.1();
        });
    })));
    base(&native)
}

// ---------------------------------------------------------------------------
// Texts
// ---------------------------------------------------------------------------

fn font_family(family: &str, weight: u16, italic: bool) -> FontFamily {
    did(FontFamily::CreateInstanceWithName(&super::pictures::font(family, weight, italic)))
}

fn build_text(text: &crate::Text) -> Built {
    let native = did(TextBlock::new());
    did(native.SetTextWrapping(TextWrapping::Wrap));
    // `Start` is on the right in a language that is written from there.
    did(native.SetTextAlignment(match text.align {
        Align::Start | Align::Stretch => TextAlignment::Start,
        Align::Center => TextAlignment::Center,
        Align::End => TextAlignment::End,
    }));
    if text.max_lines > 0 {
        did(native.SetMaxLines(i32::try_from(text.max_lines).unwrap_or(i32::MAX)));
        did(native.SetTextTrimming(TextTrimming::CharacterEllipsis));
    }
    did(native.SetIsTextSelectionEnabled(text.selectable));
    did(native.SetFontWeight(FontWeight { weight: text.weight.number() }));

    // The system makes every text larger that people want larger, up to the most that this one allows.
    let (size, line_height, max_scale) = (text.font_size.unwrap_or(USUAL), text.line_height, text.max_scale);
    let scale = move || max_scale.map_or(1.0, |max| (max / text_scale()).min(1.0));
    let target = native.clone();
    effect(move || {
        did(target.SetFontSize(size * scale()));
        if let Some(line_height) = line_height {
            did(target.SetLineStackingStrategy(LineStackingStrategy::BlockLineHeight));
            did(target.SetLineHeight(line_height * scale()));
        }
    });
    let weight = text.weight.number();
    let (target, own_font) = (native.clone(), text.font.clone());
    let usual_font = did(native.FontFamily());
    effect(move || {
        let theme = theme();
        let family = own_font.as_deref().or(theme.font_family());
        let font = family.map_or_else(|| usual_font.clone(), |family| font_family(family, weight, false));
        did(target.SetFontFamily(&font));
    });
    let (target, color) = (native.clone(), text.color.clone().unwrap_or(Prop::Static(Color::Text)));
    effect(move || did(target.SetForeground(&look::brush(color.current()))));

    let target = native.clone();
    match text.spans.clone() {
        Some(spans) => {
            let own_font = text.font.clone();
            effect(move || show_spans(&target, &spans.current(), scale(), own_font.as_deref(), weight));
        }
        None => text.content.bind(move |content| did(target.SetText(&content))),
    }
    view(&native)
}

/// Shows a text of parts that look different, with the font and the weight of the whole. Reads the
/// theme.
fn show_spans(target: &TextBlock, spans: &[crate::Span], scale: f64, font: Option<&str>, weight: u16) {
    let theme = theme();
    let parts = did(target.Inlines());
    let marks = did(target.TextHighlighters());
    did(parts.Clear());
    did(marks.Clear());
    let mut start = 0;
    for span in spans {
        let run = did(Run::new());
        did(run.SetText(&span.text));
        let part: TextElement = base(&run);
        if let Some(color) = span.color {
            did(part.SetForeground(&look::brush(color)));
        }
        if let Some(weight) = span.weight {
            did(part.SetFontWeight(FontWeight { weight: weight.number() }));
        }
        if span.italic {
            did(part.SetFontStyle(FontStyle::Italic));
        }
        // Another weight can be in another file, so it is not enough to say the weight.
        if let Some(family) = span.font.as_deref().or(font).or(theme.font_family()) {
            let weight = span.weight.map_or(weight, |weight| weight.number());
            did(part.SetFontFamily(&font_family(family, weight, span.italic)));
        }
        if let Some(size) = span.font_size {
            did(part.SetFontSize(size * scale));
        }
        let mut lines = TextDecorations::None;
        if span.underline {
            lines |= TextDecorations::Underline;
        }
        if span.strike {
            lines |= TextDecorations::Strikethrough;
        }
        did(part.SetTextDecorations(lines));
        did(parts.Append(&base::<Inline>(&run)));
        // WinUI counts letters as Windows does, in UTF-16.
        let length = span.text.encode_utf16().count() as i32;
        if let Some(color) = span.background {
            let mark = did(TextHighlighter::new());
            did(mark.SetBackground(&look::brush(color)));
            did(mark.SetForeground(&look::brush(span.color.unwrap_or(Color::Text))));
            did(did(mark.Ranges()).Append(TextRange { start_index: start, length }));
            did(marks.Append(&mark));
        }
        start += length;
    }
}

// ---------------------------------------------------------------------------
// Controls
// ---------------------------------------------------------------------------

/// Fills the place that a control gets, which WinUI would leave empty beside it.
pub(crate) fn stretch(native: &impl Interface) {
    let native: FrameworkElement = base(native);
    did(native.SetHorizontalAlignment(HorizontalAlignment::Stretch));
    did(native.SetVerticalAlignment(VerticalAlignment::Stretch));
}

/// The font of the theme in a control. The size and the weight are those of WinUI unless given.
fn follow_font(control: &Control, size: Option<f64>, weight: Option<u16>, own: Option<String>) {
    if let Some(size) = size {
        did(control.SetFontSize(size));
    }
    if let Some(weight) = weight {
        did(control.SetFontWeight(FontWeight { weight }));
    }
    let (target, usual) = (control.clone(), did(control.FontFamily()));
    effect(move || {
        let theme = theme();
        let family = own.as_deref().or(theme.font_family());
        let weight = did(target.FontWeight()).weight;
        did(target.SetFontFamily(&family.map_or_else(|| usual.clone(), |family| font_family(family, weight, false))));
    });
}

/// Builds a `Button`.
pub(crate) fn build_button(button: &crate::Button) -> Built {
    // Windows has a button for what can be the chosen one, and that is what a screen reader says.
    let native: ButtonBase = if button.frame.selected.is_some() {
        let native = did(ToggleButton::new());
        let (own, selected) = (Here::new(did(native.downgrade())), Here::new(button.frame.selected.clone()));
        // It changes with every click, but here the app decides.
        keep(did(base::<ButtonBase>(&native).Click(move |_, _| {
            if let (Some(own), Some(selected)) = (own.upgrade(), &*selected) {
                did(own.SetIsChecked(Some(selected.current())));
            }
        })));
        base(&native)
    } else {
        base(&did(Button::new()))
    };
    stretch(&native);
    let control: Control = base(&native);
    follow_font(&control, None, None, None);
    let target: ContentControl = base(&native);
    button.label.bind(move |label| did(target.SetContent(&text_of(&label))));
    button.disabled.bind(move |disabled| did(control.SetIsEnabled(!disabled)));
    if let Some(on_click) = button.on_click.clone() {
        let on_click = Here::new(on_click);
        keep(did(native.Click(move |_, _| guard(&**on_click))));
    }
    view(&native)
}

/// Builds a `Switch`.
pub(crate) fn build_switch(switch: &crate::Switch) -> Built {
    let native = did(ToggleSwitch::new());
    // Without the words "On" and "Off", and the space for them.
    did(native.SetOnContent(&text_of("")));
    did(native.SetOffContent(&text_of("")));
    let sized: FrameworkElement = base(&native);
    did(sized.SetMinWidth(0.0));
    /// Between the switch and the word, which stays without one.
    const GAP: f64 = 12.0;
    did(sized.SetMargin(Thickness { left: 0.0, top: 0.0, right: -GAP, bottom: 0.0 }));
    // The frame around what has the focus, which would be around the gap too.
    let frame = did(sized.FocusVisualMargin());
    did(sized.SetFocusVisualMargin(Thickness { right: GAP + frame.right.min(-6.0), ..frame }));
    look::color_switch(&base(&native));
    if let Some(value) = switch.value {
        let target = native.clone();
        effect(move || {
            let value = value.get();
            if did(target.IsOn()) != value {
                did(target.SetIsOn(value));
            }
        });
        let own = Here::new(did(native.downgrade()));
        keep(did(native.Toggled(move |_, _| {
            guard(|| {
                let Some(native) = own.upgrade() else { return };
                let is_on = did(native.IsOn());
                if value.is_alive() && value.get_untracked() != is_on {
                    value.set(is_on);
                    // With `checked` the value may stay what it was.
                    if value.is_alive() && value.get_untracked() != is_on {
                        did(native.SetIsOn(value.get_untracked()));
                    }
                }
            });
        })));
    }
    view(&native)
}

/// Builds a `Spinner`.
pub(crate) fn build_spinner(_: &crate::Spinner) -> Built {
    let native = did(ProgressRing::new());
    let sized: FrameworkElement = base(&native);
    did(sized.SetMinWidth(0.0));
    did(sized.SetMinHeight(0.0));
    did(sized.SetWidth(24.0));
    did(sized.SetHeight(24.0));
    let target: Control = base(&native);
    effect(move || did(target.SetForeground(&look::brush(Color::Accent))));
    did(native.SetIsActive(true));
    view(&native)
}

/// Builds a `TextInput`.
pub(crate) fn build_text_input(input: &crate::TextInput) -> Built {
    if input.secure { password_field(input) } else { text_field(input) }
}

/// What a keyboard on the screen shows.
fn scope(input: &crate::TextInput) -> InputScope {
    let scope = did(InputScope::new());
    let name = did(InputScopeName::new());
    did(name.SetNameValue(match input.keyboard {
        Keyboard::Text => InputScopeNameValue::Default,
        Keyboard::Number => InputScopeNameValue::Digits,
        Keyboard::Decimal => InputScopeNameValue::Number,
        Keyboard::Email => InputScopeNameValue::EmailSmtpAddress,
        Keyboard::Phone => InputScopeNameValue::TelephoneNumber,
        Keyboard::Url => InputScopeNameValue::Url,
    }));
    did(did(scope.Names()).Append(&name));
    scope
}

/// What every field has: its look, the focus both ways, and Enter.
fn follow_field(native: &UIElement, input: &crate::TextInput) {
    let control: Control = base(native);
    follow_font(&control, input.font_size, Some(input.weight.number()), input.font.clone());
    let sized: FrameworkElement = base(native);
    did(sized.SetMinWidth(0.0));
    look::color_field(&sized, input.bare);
    if input.bare {
        did(sized.SetMinHeight(0.0));
        did(control.SetPadding(Thickness::default()));
        did(control.SetBorderThickness(Thickness::default()));
        did(control.SetBackground(&look::nothing()));
    }
    let changed = Rc::new(input.focus_changed());
    let (has, lost) = (Here::new(changed.clone()), Here::new(changed));
    keep(did(native.GotFocus(move |_, _| guard(|| has(true)))));
    keep(did(native.LostFocus(move |_, _| guard(|| lost(false)))));
    if let Some(focus) = input.focus {
        let target = native.clone();
        focus.bind(move |take| {
            let target = target.clone();
            // A field that is made now is not in the window yet.
            soon(move || {
                if take {
                    did(target.Focus(FocusState::Programmatic));
                } else {
                    super::screens::leave_focus();
                }
            });
        });
    }
    if input.autofocus {
        let (target, is_new) = (did(native.downgrade()), Cell::new(true));
        on_loaded(&sized, move || {
            if let Some(target) = target.upgrade().filter(|_| is_new.replace(false)) {
                did(target.Focus(FocusState::Programmatic));
            }
        });
    }
    if let Some(on_submit) = input.on_submit.clone() {
        let (on_submit, is_area) = (Here::new(on_submit), input.multiline);
        // Before the field, which would begin a new line.
        keep(did(native.PreviewKeyDown(move |_, key| {
            guard(|| {
                let Some(key) = key.as_ref() else { return };
                // Return alone begins a new line in a field that has several.
                if did(key.Key()) == VirtualKey::Enter && (!is_area || super::is_held(VirtualKey::Control)) {
                    did(key.SetHandled(true));
                    on_submit();
                }
            });
        })));
    }
}

/// WinUI ends a line with "\r", and everybody else with "\n".
fn lines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

fn text_field(input: &crate::TextInput) -> Built {
    let native = did(TextBox::new());
    stretch(&native);
    did(native.SetPlaceholderText(&input.placeholder));
    did(native.SetInputScope(&scope(input)));
    did(native.SetIsSpellCheckEnabled(!input.plain && input.keyboard == Keyboard::Text));
    if input.multiline {
        did(native.SetAcceptsReturn(true));
        did(native.SetTextWrapping(TextWrapping::Wrap));
    }
    if let Some(value) = input.value {
        let target = native.clone();
        effect(move || {
            let value = value.get();
            if lines(&did(target.Text())) != value {
                did(target.SetText(&value));
                did(target.SetSelectionStart(value.encode_utf16().count() as i32));
            }
        });
        let own = Here::new(did(native.downgrade()));
        keep(did(native.TextChanged(move |_, _| {
            guard(|| {
                let Some(native) = own.upgrade() else { return };
                let typed = lines(&did(native.Text()));
                if value.is_alive() && value.get_untracked() != typed {
                    value.set(typed);
                }
            });
        })));
    }
    follow_field(&base(&native), input);
    Built::Field(base(&native))
}

fn password_field(input: &crate::TextInput) -> Built {
    let native = did(PasswordBox::new());
    stretch(&native);
    did(native.SetPlaceholderText(&input.placeholder));
    if let Some(value) = input.value {
        let target = native.clone();
        effect(move || {
            let value = value.get();
            if did(target.Password()) != value {
                did(target.SetPassword(&value));
            }
        });
        let own = Here::new(did(native.downgrade()));
        keep(did(native.PasswordChanged(move |_, _| {
            guard(|| {
                let Some(native) = own.upgrade() else { return };
                let typed = did(native.Password());
                if value.is_alive() && value.get_untracked() != typed {
                    value.set(typed);
                }
            });
        })));
    }
    follow_field(&base(&native), input);
    Built::Field(base(&native))
}
