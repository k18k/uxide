//! Screens on top of each other: `Stack`, `Tabs`, sheets and covers.
//!
//! The window holds a base, the app, and above it layers that cover it: a sheet is a card over
//! what is behind it, and a cover takes the whole window. Only the highest one can be reached.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use gtk4::prelude::*;
use gtk4::{gdk, glib};

use super::boxes::{Arrangement, BoxView, Item};
use super::elements::{build, fill_with, label, scroller};
use super::paint::{self, Ground, rgba, styled};
use super::soon;
use crate::header::{Header, HeaderAction};
use crate::language::words;
use crate::late;
use crate::layout::{Flow, Wish};
use crate::platform::{BuildScreen, guard, platform};
use crate::reactive::{Scope, effect, on_cleanup};
use crate::view::{Color, Node, Prop, Scrolling};
use crate::window::wide;

/// How long a screen takes to come and to go, in milliseconds.
const TIME: u32 = 200;

struct Screen {
    widget: gtk4::Widget,
    /// The signals and effects of a pushed screen; the first one belongs to the app.
    scope: RefCell<Option<Scope>>,
}

/// The screens of one `Stack`.
struct Pile {
    pages: gtk4::Stack,
    back: gtk4::Button,
    /// The title and the buttons of each screen.
    bars: gtk4::Stack,
    screens: RefCell<Vec<Screen>>,
    bar_of: RefCell<Vec<gtk4::Widget>>,
}

struct Layer {
    id: u64,
    is_sheet: bool,
    over_cover: bool,
    held: Cell<bool>,
    widget: gtk4::Widget,
    scope: RefCell<Option<Scope>>,
}

thread_local! {
    /// The stacks that are built, in the order in which they were.
    static PILES: RefCell<Vec<Weak<Pile>>> = const { RefCell::new(Vec::new()) };
    static ROOT: RefCell<Option<gtk4::Overlay>> = const { RefCell::new(None) };
    /// Sheets and covers, the highest last.
    static LAYERS: RefCell<Vec<Rc<Layer>>> = const { RefCell::new(Vec::new()) };
}

// ---------------------------------------------------------------------------
// The window
// ---------------------------------------------------------------------------

/// Makes what holds the app and everything above it.
pub(super) fn begin(root: gtk4::Overlay) {
    let keys = gtk4::EventControllerKey::new();
    keys.connect_key_pressed(|_, key, _, held| {
        let back = key == gdk::Key::Left && held.contains(gdk::ModifierType::ALT_MASK) || key == gdk::Key::Back;
        let closed = key == gdk::Key::Escape && close_sheet();
        if closed || back && go_back() { glib::Propagation::Stop } else { glib::Propagation::Proceed }
    });
    root.add_controller(keys);
    // The button at the side of a mouse.
    let side = gtk4::GestureClick::builder().button(8).build();
    side.connect_pressed(|_, _, _, _| {
        go_back();
    });
    root.add_controller(side);
    ROOT.set(Some(root));
}

/// Lets go of all screens, while GTK is still there.
pub(super) fn end() {
    let layers = LAYERS.take();
    layers.iter().for_each(|layer| drop(layer.scope.take()));
    PILES.take();
    ROOT.take();
}

/// Takes sheets and covers away at once, before newer code builds the app again.
pub(super) fn close_all() {
    let layers = LAYERS.take();
    for layer in &layers {
        drop(layer.scope.take());
        if let Some(root) = layer.widget.parent().and_downcast::<gtk4::Overlay>() {
            root.remove_overlay(&layer.widget);
        }
    }
    PILES.take();
    reach_the_highest();
}

/// Closes the sheet on top, as a user does.
fn close_sheet() -> bool {
    let top = LAYERS.with_borrow(|layers| layers.last().filter(|layer| layer.is_sheet).cloned());
    let Some(top) = top.filter(|top| !top.held.get()) else { return false };
    guard(|| {
        crate::sheets::close_by_user(top.id);
    });
    true
}

fn go_back() -> bool {
    let Some(pile) = pile().filter(|pile| pile.screens.borrow().len() > 1) else { return close_sheet() };
    guard(|| pile.pop());
    true
}

/// Shows the app's root element. An `if` or `match` there chooses between whole layouts, such as
/// one for phones and one for computers.
pub(super) fn show_root(root: &BoxView, node: &Node) {
    root.insert(page_item(root_widget(node)), None);
    follow_ground(root);
}

/// Keeps the color behind a screen.
fn follow_ground(view: &BoxView) {
    let target = view.clone();
    effect(move || {
        let color = rgba(Color::Background);
        target.repaint(|paint| paint.ground = Some(Ground::Color(color)));
    });
}

/// An item that takes all the space there is.
fn page_item(widget: gtk4::Widget) -> Rc<Item> {
    Item::new(widget, Wish { grow: 1.0, ..Wish::default() }, true, None)
}

fn root_widget(node: &Node) -> gtk4::Widget {
    match node {
        Node::Tabs(tabs) => late::tabs(tabs),
        Node::Stack(stack) => late::stack(stack),
        Node::Fragment(children) if children.len() == 1 => root_widget(&children[0]),
        Node::Dynamic(dynamic) => {
            let holder = BoxView::new(Arrangement::Flow(Flow::column()));
            let (target, dynamic) = (holder.clone(), dynamic.clone());
            let children_scope = RefCell::new(None);
            effect(move || {
                let Some((nodes, state)) = dynamic.render() else {
                    return;
                };
                target.items().iter().for_each(|item| target.take_away(item));
                children_scope.replace(None);
                let (shown, scope) = Scope::run(|| match nodes.as_slice() {
                    [single] => root_widget(single),
                    many => screen(many),
                });
                children_scope.replace(Some((scope, state)));
                target.insert(page_item(shown), None);
            });
            holder.upcast()
        }
        other => screen(std::slice::from_ref(other)),
    }
}

/// A screen with these elements from the top to the bottom.
fn screen(nodes: &[Node]) -> gtk4::Widget {
    let native = BoxView::new(Arrangement::Flow(Flow::column()));
    fill_with(&native, nodes);
    native.upcast()
}

// ---------------------------------------------------------------------------
// Stacks
// ---------------------------------------------------------------------------

/// The widget around everything in the same layer as this one: a sheet, a cover, or the base.
fn is_inside(widget: &gtk4::Widget, layer: &gtk4::Widget) -> bool {
    widget == layer || widget.is_ancestor(layer)
}

/// Whether nothing around the widget hides it, such as another tab.
fn is_chosen(widget: &gtk4::Widget) -> bool {
    let mut now = Some(widget.clone());
    while let Some(view) = now {
        if !view.is_visible() || !view.is_child_visible() {
            return false;
        }
        now = view.parent();
    }
    true
}

/// The stack that the user is looking at.
fn pile() -> Option<Rc<Pile>> {
    let piles: Vec<_> = PILES.with_borrow_mut(|piles| {
        piles.retain(|pile| pile.strong_count() > 0);
        piles.iter().filter_map(Weak::upgrade).collect()
    });
    let layers = LAYERS.with_borrow(Clone::clone);
    let in_layer = |layer: &gtk4::Widget| {
        let here = |pile: &&Rc<Pile>| is_inside(pile.pages.upcast_ref(), layer) && is_chosen(pile.pages.upcast_ref());
        piles.iter().rev().find(here).cloned()
    };
    // In a sheet of a cover first, then in covers, in sheets and at last in the app.
    let rank = |layer: &Rc<Layer>| match (layer.is_sheet, layer.over_cover) {
        (true, true) => 0,
        (false, _) => 1,
        (true, false) => 2,
    };
    let mut order: Vec<_> = layers.iter().rev().cloned().collect();
    order.sort_by_key(rank);
    order.iter().find_map(|layer| in_layer(&layer.widget)).or_else(|| {
        let base = ROOT.with_borrow(|root| root.as_ref().and_then(gtk4::Overlay::child));
        base.and_then(|base| in_layer(&base))
    })
}

impl Pile {
    fn add(&self, widget: gtk4::Widget, header: Header, scope: Option<Scope>) {
        let bar = bar(header);
        self.pages.add_child(&widget);
        self.bars.add_child(&bar);
        self.screens.borrow_mut().push(Screen { widget, scope: RefCell::new(scope) });
        self.bar_of.borrow_mut().push(bar);
    }

    /// Shows the last screen, with a motion that says where it came from.
    fn show_last(&self, motion: gtk4::StackTransitionType) {
        let fade = match motion {
            gtk4::StackTransitionType::None => motion,
            _ => gtk4::StackTransitionType::Crossfade,
        };
        if let (Some(screen), Some(bar)) = (self.screens.borrow().last(), self.bar_of.borrow().last()) {
            self.pages.set_visible_child_full_of(&screen.widget, motion);
            self.bars.set_visible_child_full_of(bar, fade);
        }
        let depth = self.screens.borrow().len();
        self.back.set_visible(depth > 1);
    }

    fn pop(&self) {
        let depth = self.screens.borrow().len();
        if depth > 1 {
            self.cut(depth - 1);
        }
    }

    /// Leaves the screens from this one on.
    fn cut(&self, from: usize) {
        if self.screens.borrow().len() <= from {
            return;
        }
        let gone = self.screens.borrow_mut().split_off(from);
        let bars = self.bar_of.borrow_mut().split_off(from);
        self.show_last(gtk4::StackTransitionType::SlideRight);
        self.forget(gone, bars);
    }

    /// Ends screens now, and takes their widgets away once nobody sees them any more.
    fn forget(&self, screens: Vec<Screen>, bars: Vec<gtk4::Widget>) {
        for screen in &screens {
            screen.widget.set_can_target(false);
            drop(screen.scope.take());
        }
        let (pages, all_bars) = (self.pages.downgrade(), self.bars.downgrade());
        let later = std::time::Duration::from_millis(u64::from(TIME) + 50);
        glib::timeout_add_local_once(later, move || {
            if let Some(pages) = pages.upgrade() {
                screens.iter().for_each(|screen| pages.remove(&screen.widget));
            }
            if let Some(all) = all_bars.upgrade() {
                bars.iter().for_each(|bar| all.remove(bar));
            }
        });
    }
}

/// Changes the child of a stack with a motion for this one time.
trait Moves {
    fn set_visible_child_full_of(&self, child: &gtk4::Widget, motion: gtk4::StackTransitionType);
}

impl Moves for gtk4::Stack {
    fn set_visible_child_full_of(&self, child: &gtk4::Widget, motion: gtk4::StackTransitionType) {
        self.set_transition_type(motion);
        self.set_visible_child(child);
    }
}

/// The title and the buttons of one screen.
fn bar(header: Header) -> gtk4::Widget {
    let native = gtk4::CenterBox::new();
    let title = gtk4::Label::builder().ellipsize(gtk4::pango::EllipsizeMode::End).single_line_mode(true).build();
    title.add_css_class("title");
    native.set_center_widget(Some(&title));
    effect(move || title.set_text(&header.title()));
    let (first, last) = (row(), row());
    native.set_start_widget(Some(&first));
    native.set_end_widget(Some(&last));
    effect(move || {
        for place in [&first, &last] {
            while let Some(old) = place.first_child() {
                place.remove(&old);
            }
        }
        for action in header.actions() {
            let place = if action.leading { &first } else { &last };
            place.append(&bar_button(&action));
        }
    });
    native.upcast()
}

fn row() -> gtk4::Box {
    gtk4::Box::new(gtk4::Orientation::Horizontal, 4)
}

fn bar_button(action: &HeaderAction) -> gtk4::Button {
    let native = gtk4::Button::new();
    native.add_css_class("flat");
    let color = if action.destructive { Color::Danger } else { Color::Accent };
    match action.icon {
        Some(icon) => {
            native.set_child(Some(&paint::icon(icon, 20.0, 2.0, Prop::Static(color))));
            native.set_tooltip_text(Some(&action.label));
            native.update_property(&[gtk4::accessible::Property::Label(&action.label)]);
        }
        None => {
            native.set_label(&action.label);
            if action.destructive {
                native.add_css_class("destructive-action");
            }
        }
    }
    let run = action.on_click.clone();
    native.connect_clicked(move |_| guard(|| run()));
    native
}

/// Builds a `Stack`.
pub(crate) fn build_stack(stack: &crate::Stack) -> gtk4::Widget {
    let pages = gtk4::Stack::builder().transition_duration(TIME).hexpand(true).vexpand(true).build();
    let bars = gtk4::Stack::builder().transition_duration(TIME).hexpand(true).build();
    let back = gtk4::Button::from_icon_name("go-previous-symbolic");
    back.add_css_class("flat");
    back.set_visible(false);
    let name = words().back;
    back.set_tooltip_text(Some(&name));
    back.update_property(&[gtk4::accessible::Property::Label(&name)]);
    let head = row();
    head.set_margin_top(6);
    head.set_margin_bottom(6);
    head.set_margin_start(6);
    head.set_margin_end(6);
    head.append(&back);
    head.append(&bars);
    head.set_visible(!stack.hide_header);
    let native = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    native.append(&head);
    native.append(&pages);
    let pile = Rc::new(Pile { pages, bars, back, screens: RefCell::default(), bar_of: RefCell::default() });
    let own = Rc::downgrade(&pile);
    pile.back.connect_clicked(move |_| {
        if let Some(pile) = own.upgrade() {
            guard(|| pile.pop());
        }
    });
    pile.add(screen(&stack.children), stack.header, None);
    pile.show_last(gtk4::StackTransitionType::None);
    PILES.with_borrow_mut(|piles| piles.push(Rc::downgrade(&pile)));
    // The stack lives as long as the part of the app that built it.
    on_cleanup(move || {
        let screens = pile.screens.take();
        screens.iter().for_each(|screen| drop(screen.scope.take()));
        drop(pile);
    });
    native.upcast()
}

/// Builds a screen that owns its signals and effects.
fn titled(title: String, build: BuildScreen) -> (gtk4::Widget, Header, Scope) {
    let ((widget, header), scope) = Scope::run(|| {
        let (header, node) = Header::build(title, build);
        let native = BoxView::new(Arrangement::Flow(Flow::column()));
        native.insert(super::elements::build(&node), None);
        // The one below must not be seen while this one comes in.
        follow_ground(&native);
        (native.upcast(), header)
    });
    (widget, header, scope)
}

fn needs_stack(what: &str) {
    platform()
        .show_error(&format!("`{what}` needs a `Stack`: wrap the screen (or the tab's content) in `Stack {{ ... }}`."));
}

pub(super) fn push(title: String, build: BuildScreen) {
    let Some(pile) = pile() else { return needs_stack("push") };
    let (widget, header, scope) = titled(title, build);
    pile.add_in(widget, header, scope);
    pile.show_last(gtk4::StackTransitionType::SlideLeft);
}

impl Pile {
    /// Adds a screen whose bar ends with it too.
    fn add_in(&self, widget: gtk4::Widget, header: Header, scope: Scope) {
        let ((), bar_scope) = Scope::run(|| self.add(widget, header, None));
        if let Some(screen) = self.screens.borrow().last() {
            // The bar goes first: it reads signals of the screen.
            let both = Scope::run(|| {
                let (bar, own) = (Cell::new(Some(bar_scope)), Cell::new(Some(scope)));
                on_cleanup(move || {
                    drop(bar.take());
                    drop(own.take());
                });
            });
            screen.scope.replace(Some(both.1));
        }
    }
}

pub(super) fn pop() {
    if let Some(pile) = pile() {
        pile.pop();
    }
}

pub(super) fn pop_to_root() {
    if let Some(pile) = pile() {
        pile.cut(1);
    }
}

pub(super) fn replace(title: String, build: BuildScreen) {
    let Some(pile) = pile() else { return needs_stack("replace") };
    let (widget, header, scope) = titled(title, build);
    let (old, bars) = (pile.screens.take(), pile.bar_of.take());
    pile.add_in(widget, header, scope);
    pile.show_last(gtk4::StackTransitionType::None);
    pile.forget(old, bars);
}

// ---------------------------------------------------------------------------
// Tabs
// ---------------------------------------------------------------------------

/// Builds the `Tabs` of the app: a list at the side where there is room for it, and otherwise a
/// row below the screen.
pub(crate) fn build_tabs(tabs: &crate::Tabs) -> gtk4::Widget {
    let pages = gtk4::Stack::builder().hexpand(true).vexpand(true).build();
    let bar = gtk4::Box::new(gtk4::Orientation::Horizontal, 2);
    bar.set_accessible_role_of_tabs();
    let mut buttons = Vec::new();
    for child in &tabs.children {
        let Node::Tab(tab) = child else {
            continue;
        };
        let content = match tab.children.as_slice() {
            [Node::Stack(stack)] => late::stack(stack),
            children => screen(children),
        };
        pages.add_child(&content);
        buttons.push((tab_button(tab), content));
    }
    let native = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    for (button, _) in &buttons {
        bar.append(button);
    }
    let line = gtk4::Separator::new(gtk4::Orientation::Vertical);
    native.append(&bar);
    native.append(&line);
    native.append(&pages);
    if let Some(selected) = tabs.selected {
        for (position, (button, _)) in buttons.iter().enumerate() {
            button.connect_clicked(move |button| {
                // The button of the tab on screen stays pressed in.
                button.set_active(selected.is_alive() && selected.get_untracked() == position);
                if selected.is_alive() && selected.get_untracked() != position {
                    guard(|| selected.set(position));
                }
            });
        }
        let (all, pages) = (buttons.clone(), pages.clone());
        effect(move || {
            let now = selected.get().min(all.len().saturating_sub(1));
            for (position, (button, content)) in all.iter().enumerate() {
                button.set_active(position == now);
                if position == now {
                    pages.set_visible_child(content);
                }
            }
        });
    }
    let outer = native.clone();
    effect(move || {
        let is_wide = wide();
        let (around, inside) = if is_wide {
            (gtk4::Orientation::Horizontal, gtk4::Orientation::Vertical)
        } else {
            (gtk4::Orientation::Vertical, gtk4::Orientation::Horizontal)
        };
        outer.set_orientation(around);
        bar.set_orientation(inside);
        bar.set_homogeneous(!is_wide);
        line.set_orientation(inside);
        styled(&bar, if is_wide { "padding: 8px; min-width: 180px;" } else { "padding: 4px;" });
        for (button, _) in &buttons {
            if let Some(content) = button.child().and_downcast::<gtk4::Box>() {
                content.set_orientation(around);
                content.set_halign(if is_wide { gtk4::Align::Start } else { gtk4::Align::Center });
            }
        }
        // At the side it stands before the screen, and otherwise below it.
        if is_wide {
            outer.reorder_child_after(&bar, None::<&gtk4::Widget>);
            outer.reorder_child_after(&line, Some(&bar));
        } else {
            outer.reorder_child_after(&line, Some(&pages));
            outer.reorder_child_after(&bar, Some(&line));
        }
    });
    native.upcast()
}

trait TabBar {
    fn set_accessible_role_of_tabs(&self);
}

impl TabBar for gtk4::Box {
    fn set_accessible_role_of_tabs(&self) {
        // The role of a box cannot change once it is there, so the bar has a name instead.
        self.add_css_class("uxide-tabs");
    }
}

fn tab_button(tab: &crate::Tab) -> gtk4::ToggleButton {
    let content = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
    if !tab.icon.is_empty() {
        content.append(&paint::icon(&tab.icon, 22.0, 2.0, Prop::Static(Color::Accent)));
    }
    let title = gtk4::Label::new(Some(&tab.title));
    title.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    content.append(&title);
    let native = gtk4::ToggleButton::builder().child(&content).build();
    native.add_css_class("flat");
    native.update_property(&[gtk4::accessible::Property::Label(&tab.title)]);
    if let Some(badge) = &tab.badge {
        let note = gtk4::Label::new(None);
        content.append(&note);
        let (own, target, title) = (note.clone(), native.clone(), tab.title.clone());
        effect(move || {
            let (ground, ink) = (rgba(Color::Danger), rgba(Color::OnAccent));
            styled(
                &own,
                &format!("background: {ground}; color: {ink}; border-radius: 9px; padding: 0 6px; font-size: 0.8em;"),
            );
        });
        badge.bind(move |badge| {
            note.set_visible(!badge.is_empty());
            note.set_text(&badge);
            let name = if badge.is_empty() { title.clone() } else { format!("{title}, {badge}") };
            target.update_property(&[gtk4::accessible::Property::Label(&name)]);
        });
    }
    native
}

// ---------------------------------------------------------------------------
// Sheets and covers
// ---------------------------------------------------------------------------

/// Lets only the highest layer be reached, by the pointer, the keyboard and a screen reader.
fn reach_the_highest() {
    let Some(root) = ROOT.with_borrow(Clone::clone) else { return };
    let mut all: Vec<gtk4::Widget> = root.child().into_iter().collect();
    LAYERS.with_borrow(|layers| all.extend(layers.iter().map(|layer| layer.widget.clone())));
    let last = all.len().saturating_sub(1);
    for (position, widget) in all.iter().enumerate() {
        widget.set_can_target(position == last);
        widget.set_can_focus(position == last);
        widget.update_state(&[gtk4::accessible::State::Hidden(position != last)]);
    }
    if let Some(top) = all.last().cloned() {
        soon(move || {
            top.child_focus(gtk4::DirectionType::TabForward);
        });
    }
}

fn add_layer(layer: Layer) {
    let Some(root) = ROOT.with_borrow(Clone::clone) else { return };
    let layer = Rc::new(layer);
    // A sheet of the app goes under a cover that is there.
    let position = LAYERS.with_borrow(|layers| {
        let is_under = layer.is_sheet && !layer.over_cover;
        layers.iter().position(|other| is_under && (!other.is_sheet || other.over_cover)).unwrap_or(layers.len())
    });
    root.add_overlay(&layer.widget);
    if let Some(above) = LAYERS.with_borrow(|layers| layers.get(position).map(|above| above.widget.clone())) {
        layer.widget.insert_before(&root, Some(&above));
    }
    LAYERS.with_borrow_mut(|layers| layers.insert(position, layer));
    reach_the_highest();
}

fn remove_layer(id: u64, is_sheet: bool) {
    let gone = LAYERS.with_borrow_mut(|layers| {
        let position = layers.iter().position(|layer| layer.id == id && layer.is_sheet == is_sheet)?;
        Some(layers.remove(position))
    });
    let Some(gone) = gone else { return };
    gone.widget.set_can_target(false);
    gone.widget.set_can_focus(false);
    drop(gone.scope.take());
    reach_the_highest();
    let widget = gone.widget.clone();
    let take_away = move || {
        if let Some(root) = widget.parent().and_downcast::<gtk4::Overlay>() {
            root.remove_overlay(&widget);
        }
    };
    let fading = gone.widget.clone();
    super::motion::tween(&gone.widget, is_sheet.then_some(f64::from(TIME)), move |part| {
        fading.set_opacity(1.0 - part);
        if part >= 1.0 {
            take_away.clone()();
        }
    });
}

pub(super) fn sheet(id: u64, over_cover: bool, build_screen: BuildScreen) {
    let (widget, scope) = Scope::run(|| {
        let content = BoxView::new(Arrangement::Flow(Flow::column()));
        content.insert(build(&build_screen()), None);
        let card = BoxView::new(Arrangement::Flow(Flow::column()));
        // Content that scrolls by itself takes the height that there is.
        let item = if content.fills() {
            page_item(content.upcast())
        } else {
            let scroll = scroller(&content, &Scrolling::default());
            scroll.set_propagate_natural_height(true);
            Item::new(scroll.upcast(), Wish::default(), false, None)
        };
        card.insert(item, None);
        card.repaint(|paint| {
            paint.corners = (14.0, 14.0);
            paint.shadow = 24.0;
        });
        follow_ground(&card);
        // A click on the card is not one beside it.
        card.feel();
        card.set_cursor_from_name(Some("default"));
        Shade::around(id, card).upcast::<gtk4::Widget>()
    });
    add_layer(Layer {
        id,
        is_sheet: true,
        over_cover,
        held: Cell::new(false),
        widget: widget.clone(),
        scope: RefCell::new(Some(scope)),
    });
    let fading = widget.clone();
    super::motion::tween(&widget, Some(f64::from(TIME)), move |part| fading.set_opacity(part));
}

/// What lies between a sheet and the screen under it.
struct Shade;

impl Shade {
    fn around(id: u64, card: BoxView) -> BoxView {
        /// The widest a sheet gets, in points, and the space it leaves around it.
        const WIDEST: f64 = 560.0;
        const SPACE: f64 = 24.0;
        let padding = crate::view::Edges { top: SPACE, bottom: SPACE, start: SPACE, end: SPACE };
        let shade = BoxView::new(Arrangement::Flow(Flow {
            padding,
            align: crate::view::Align::Center,
            justify: crate::view::Justify::Center,
            ..Flow::column()
        }));
        shade.repaint(|paint| paint.ground = Some(Ground::Color(gdk::RGBA::new(0.0, 0.0, 0.0, 0.35))));
        let wish = Wish { min_width: Some(320.0), max_width: Some(WIDEST), ..Wish::default() };
        let (own, shown) = (card.downgrade(), Item::new(card.upcast(), wish, false, None));
        // As wide as there is room for, up to the limit, and never higher than the window.
        let (item, last) = (shown.clone(), Cell::new((0, 0)));
        shade.add_tick_callback(move |shade, _| {
            let size = (shade.width(), shade.height());
            if last.replace(size) != size
                && let Some(card) = own.upgrade()
            {
                let width = (f64::from(size.0) - 2.0 * SPACE).clamp(0.0, WIDEST);
                let most = (f64::from(size.1) - 2.0 * SPACE).max(0.0);
                let fits = card.extent(crate::layout::Space::Exactly(width)).height <= most && !card.fills();
                let height = if fits { None } else { Some(most) };
                item.wish.set(Wish { width: Some(width), height, ..item.wish.get() });
                item.asks_again();
            }
            glib::ControlFlow::Continue
        });
        shade.insert(shown, None);
        shade.feel();
        let beside = gtk4::GestureClick::new();
        beside.connect_released(move |click, _, x, y| {
            let on = click.widget().and_then(|shade| shade.pick(x, y, gtk4::PickFlags::DEFAULT));
            if on.is_some() && on == click.widget() {
                guard(|| {
                    crate::sheets::close_by_user(id);
                });
            }
        });
        shade.add_controller(beside);
        shade
    }
}

pub(super) fn hold_sheet(id: u64, held: bool) {
    LAYERS.with_borrow(|layers| {
        if let Some(layer) = layers.iter().find(|layer| layer.is_sheet && layer.id == id) {
            layer.held.set(held);
        }
    });
}

pub(super) fn dismiss_sheet(id: u64) {
    remove_layer(id, true);
}

pub(super) fn cover(id: u64, build_screen: BuildScreen) {
    let (widget, scope) = Scope::run(|| {
        let native = BoxView::new(Arrangement::Flow(Flow::column()));
        native.insert(page_item(root_widget(&build_screen())), None);
        follow_ground(&native);
        // Nothing gets through to what is behind it.
        native.feel();
        native.upcast::<gtk4::Widget>()
    });
    let scope = RefCell::new(Some(scope));
    add_layer(Layer { id, is_sheet: false, over_cover: false, held: Cell::new(true), widget, scope });
}

pub(super) fn uncover(id: u64) {
    remove_layer(id, false);
}

/// A dialog of the app: a small window over it, with one or two buttons.
pub(super) fn ask(
    parent: &gtk4::ApplicationWindow,
    title: &str,
    message: &str,
    action: (&str, bool),
    cancel: Option<&str>,
    done: impl FnOnce(bool) + 'static,
) {
    ask_with(parent, title, message, None, action, cancel, done);
}

/// Like [`ask`], with something to choose above the buttons.
pub(super) fn ask_with(
    parent: &gtk4::ApplicationWindow,
    title: &str,
    message: &str,
    choice: Option<&gtk4::Widget>,
    action: (&str, bool),
    cancel: Option<&str>,
    done: impl FnOnce(bool) + 'static,
) {
    let content = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
    for side in [gtk4::Box::set_margin_top, gtk4::Box::set_margin_bottom, gtk4::Box::set_margin_start] {
        side(&content, 24);
    }
    content.set_margin_end(24);
    if !title.is_empty() {
        let head = label(title);
        head.add_css_class("title");
        styled(&head, "font-weight: 700; font-size: 1.2em;");
        content.append(&head);
    }
    if !message.is_empty() {
        let text = label(message);
        text.set_selectable(true);
        text.set_can_focus(false);
        content.append(&text);
    }
    if let Some(choice) = choice {
        content.append(choice);
    }
    let buttons = gtk4::Box::builder().spacing(8).homogeneous(true).margin_top(8).build();
    content.append(&buttons);
    let window = gtk4::Window::builder()
        .title(title)
        .transient_for(parent)
        .modal(true)
        .destroy_with_parent(true)
        .resizable(false)
        .child(&content)
        .build();
    window.set_default_size(380, -1);
    window.connect_is_active_notify(|_| soon(super::look_at_state));
    let done = Rc::new(Cell::new(Some(done)));
    let close = {
        let (window, done) = (window.downgrade(), done.clone());
        move |confirmed: bool| {
            let done = done.take();
            if let Some(window) = window.upgrade() {
                window.close();
            }
            if let Some(done) = done {
                guard(|| done(confirmed));
            }
        }
    };
    // Also when the window is closed in another way.
    window.connect_close_request(move |_| {
        if let Some(done) = done.take() {
            soon(move || done(false));
        }
        glib::Propagation::Proceed
    });
    if let Some(cancel) = cancel {
        let button = gtk4::Button::with_label(cancel);
        let close = close.clone();
        button.connect_clicked(move |_| close(false));
        buttons.append(&button);
    }
    let button = gtk4::Button::with_label(action.0);
    button.add_css_class(if action.1 { "destructive-action" } else { "suggested-action" });
    let confirm = close.clone();
    button.connect_clicked(move |_| confirm(true));
    buttons.append(&button);
    let keys = gtk4::EventControllerKey::new();
    keys.connect_key_pressed(move |_, key, _, _| {
        if key == gdk::Key::Escape {
            close(false);
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    window.add_controller(keys);
    // What destroys something is not what the return key does.
    let first = buttons.first_child().filter(|_| action.1);
    window.set_focus_visible(true);
    window.present();
    first.unwrap_or_else(|| button.upcast()).grab_focus();
}
