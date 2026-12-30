//! One function for each element that makes its view.

use super::bindings::{
    FontFamily, FontWeight, LineStackingStrategy, TextAlignment, TextBlock, TextTrimming, TextWrapping, UIElement,
};
use super::{Built, BuiltRoot, base, did, look, missing_here, say};
use crate::late;
use crate::reactive::effect;
use crate::theme::theme;
use crate::view::{Align, Color, Node, Prop};
use crate::window::text_scale;

/// The size of a text that names none. That of WinUI.
const USUAL: f64 = 14.0;

/// Creates the view for one element.
pub(super) fn build(node: &Node) -> UIElement {
    let _inside = crate::inspect::enter(node);
    match node {
        Node::Text(text) => build_text(text),
        Node::Button(button) => late::button(button),
        Node::TextInput(input) => late::text_input(input),
        Node::Switch(switch) => late::switch_(switch),
        Node::Spinner(spinner) => late::spinner(spinner),
        Node::Icon(icon) => late::icon(icon),
        Node::Canvas(canvas) => late::canvas(canvas),
        Node::Image(image) => late::image(image),
        Node::List(list) => late::list(list),
        Node::Native(native) => late::native(native),
        Node::Keyed(keyed) => late::keyed(keyed),
        Node::Tabs(tabs) => late::tabs(tabs),
        Node::Stack(stack) => late::stack(stack),
        // These need the layout first.
        Node::View(_)
        | Node::Row(_)
        | Node::ScrollView(_)
        | Node::Layers(_)
        | Node::Tab(_)
        | Node::Fragment(_)
        | Node::Dynamic(_) => missing(node.name()),
    }
}

/// Stands where an element will be that has no code for Windows yet.
fn missing(name: &str) -> UIElement {
    let message = missing_here(&format!("`{name}` is"));
    say(message.clone());
    build_text(&crate::Text { content: message.into(), ..Default::default() })
}

/// An app contains the code of an element only if it uses it, see `late.rs`: one that gets its code
/// leaves this list.
macro_rules! missing {
    ($($build:ident: $Element:ident => $Built:ty;)*) => {
        $(pub(crate) fn $build(_: &crate::view::$Element) -> $Built {
            missing(stringify!($Element))
        })*
    };
}

missing! {
    build_button: Button => Built;
    build_text_input: TextInput => Built;
    build_switch: Switch => Built;
    build_spinner: Spinner => Built;
    build_icon: Icon => Built;
    build_canvas: Canvas => Built;
    build_image: Image => Built;
    build_list: List => Built;
    build_native: Native => Built;
    build_keyed: Keyed => Built;
    build_tabs: Tabs => BuiltRoot;
    build_stack: Stack => BuiltRoot;
}

fn build_text(text: &crate::Text) -> UIElement {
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
    let target = native.clone();
    effect(move || {
        let scale = max_scale.map_or(1.0, |max| (max / text_scale()).min(1.0));
        did(target.SetFontSize(size * scale));
        if let Some(line_height) = line_height {
            did(target.SetLineStackingStrategy(LineStackingStrategy::BlockLineHeight));
            did(target.SetLineHeight(line_height * scale));
        }
    });
    let (target, own_font) = (native.clone(), text.font.clone());
    let usual_font = did(native.FontFamily());
    effect(move || {
        let theme = theme();
        let family = own_font.as_deref().or(theme.font_family());
        let font = family.map_or_else(|| usual_font.clone(), |family| did(FontFamily::CreateInstanceWithName(family)));
        did(target.SetFontFamily(&font));
    });
    let (target, color) = (native.clone(), text.color.clone().unwrap_or(Prop::Static(Color::Text)));
    effect(move || did(target.SetForeground(&look::brush(color.current()))));

    if text.spans.is_some() {
        say(missing_here("The looks of `spans` are"));
    }
    // With `spans` it has the texts of all of them.
    let target = native.clone();
    text.content.bind(move |content| did(target.SetText(&content)));
    base(&native)
}
