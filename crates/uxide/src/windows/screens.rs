//! Screens on top of each other: `Stack`, `Tabs`, sheets and covers.
//!
//! The window holds a base, the app, and above it layers that cover it: a sheet is a card over
//! what is behind it, and a cover takes the whole window. Only the highest one can be reached.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use windows_core::Interface;

use super::bindings::{
    AccessibilityView, AutomationProperties, DependencyObject, FocusManager, FocusState, KeyboardNavigationMode,
    UIElement, VirtualKey, Visibility, VisualTreeHelper,
};
use super::boxes::{Arrangement, BoxView, Built, Item};
use super::elements::{build, fill_with, scroller};
use super::motion::{Look, tween};
use super::{Here, base, did, is_held, keep, look, shown, soon};
use crate::header::{Header, HeaderAction};
use crate::language::words;
use crate::late;
use crate::layout::{Flow, Wish};
use crate::platform::{BuildScreen, guard, platform};
use crate::reactive::{Scope, effect, on_cleanup};
use crate::view::{Align, Color, Edges, IntoView, Node, Prop, Scrolling, Weight};
use crate::window::wide;
use crate::{Icon, Row, Text, View, icons};

/// How long a screen takes to come and to go, in milliseconds.
const TIME: f64 = 200.0;

struct Screen {
    page: Rc<Item>,
    bar: Rc<Item>,
    /// The signals and effects of the bar and of a pushed screen; the first one belongs to the app.
    scopes: RefCell<Vec<Scope>>,
}

/// The screens of one `Stack`.
struct Pile {
    pages: BoxView,
    /// The title and the buttons of each screen.
    bars: BoxView,
    screens: RefCell<Vec<Rc<Screen>>>,
}

struct Layer {
    id: u64,
    is_sheet: bool,
    over_cover: bool,
    held: Cell<bool>,
    item: Rc<Item>,
    scope: RefCell<Option<Scope>>,
}

thread_local! {
    /// The stacks that are built, in the order in which they were.
    static PILES: RefCell<Vec<Weak<Pile>>> = const { RefCell::new(Vec::new()) };
    /// What holds everything in the window.
    static ROOT: RefCell<Option<BoxView>> = const { RefCell::new(None) };
    static BASE: RefCell<Option<Rc<Item>>> = const { RefCell::new(None) };
    /// Sheets and covers, the highest last.
    static LAYERS: RefCell<Vec<Rc<Layer>>> = const { RefCell::new(Vec::new()) };
}

// ---------------------------------------------------------------------------
// The window
// ---------------------------------------------------------------------------

/// Makes what holds the app and everything above it.
pub(super) fn begin() -> BoxView {
    let root = BoxView::layers();
    root.feel();
    let view = root.element();
    did(view.KeyDown(|_, key| {
        guard(|| {
            let Some(key) = key.as_ref().filter(|key| !did(key.Handled())) else { return };
            let done = match did(key.Key()) {
                VirtualKey::Escape => close_sheet(),
                VirtualKey::GoBack => go_back(),
                VirtualKey::Left if is_held(VirtualKey::Menu) => go_back(),
                _ => false,
            };
            if done {
                did(key.SetHandled(true));
            }
        });
    }))
    .into_token();
    did(view.PointerPressed(|_, event| {
        guard(|| {
            let Some(event) = event.as_ref() else { return };
            // The button at the side of a mouse.
            if did(did(did(event.GetCurrentPoint(None::<&UIElement>)).Properties()).IsXButton1Pressed()) {
                go_back();
            }
        });
    }))
    .into_token();
    ROOT.set(Some(root.clone()));
    root
}

/// Lets go of all screens, while WinUI is still there.
pub(super) fn end() {
    let layers = LAYERS.take();
    layers.iter().for_each(|layer| drop(layer.scope.take()));
    drop((PILES.take(), BASE.take(), ROOT.take()));
}

/// Closes the sheet on top, as a user does.
fn close_sheet() -> bool {
    let top = LAYERS.with_borrow(|layers| layers.last().filter(|layer| layer.is_sheet).cloned());
    let Some(top) = top.filter(|top| !top.held.get()) else { return false };
    crate::sheets::close_by_user(top.id);
    true
}

pub(super) fn go_back() -> bool {
    let Some(pile) = pile().filter(|pile| pile.screens.borrow().len() > 1) else { return close_sheet() };
    pile.pop();
    true
}

/// Takes the focus from a field.
pub(super) fn leave_focus() {
    if let Some(root) = ROOT.with_borrow(Clone::clone) {
        // Something has to have it.
        let view = root.element();
        did(view.SetIsTabStop(true));
        let _ = view.Focus(FocusState::Programmatic);
        did(view.SetIsTabStop(false));
    }
}

/// Shows the app's root element. An `if` or `match` there chooses between whole layouts, such as
/// one for phones and one for computers.
pub(super) fn show_root(root: &BoxView, node: &Node) {
    let item = page_item(root_view(node));
    BASE.set(Some(item.clone()));
    root.insert(item);
}

/// Keeps the color behind a screen.
fn follow_ground(view: &BoxView) {
    let target = view.clone();
    effect(move || target.set_ground(&look::brush(Color::Background)));
}

/// An item that takes all the space there is.
fn page_item(built: impl Into<Built>) -> Rc<Item> {
    Item::new(built.into(), Wish { grow: 1.0, ..Wish::default() }, true, None)
}

fn root_view(node: &Node) -> Built {
    match node {
        Node::Tabs(tabs) => late::tabs(tabs),
        Node::Stack(stack) => late::stack(stack),
        Node::Fragment(children) if children.len() == 1 => root_view(&children[0]),
        Node::Dynamic(dynamic) => {
            let holder = BoxView::column();
            let (target, dynamic) = (holder.clone(), dynamic.clone());
            let children_scope = RefCell::new(None);
            let last: RefCell<Option<Rc<Item>>> = RefCell::default();
            effect(move || {
                let Some((nodes, state)) = dynamic.render() else {
                    return;
                };
                last.take().iter().for_each(|item| target.take_away(item));
                children_scope.replace(None);
                let (item, scope) = Scope::run(|| {
                    page_item(match nodes.as_slice() {
                        [single] => root_view(single),
                        many => screen(many).into(),
                    })
                });
                children_scope.replace(Some((scope, state)));
                last.replace(Some(item.clone()));
                target.insert(item);
            });
            holder.into()
        }
        other => screen(std::slice::from_ref(other)).into(),
    }
}

/// A screen with these elements from the top to the bottom.
fn screen(nodes: &[Node]) -> BoxView {
    let native = BoxView::column();
    fill_with(&native, nodes);
    native
}

// ---------------------------------------------------------------------------
// Stacks
// ---------------------------------------------------------------------------

/// What is around a view, from the inside to the outside.
fn around(view: &UIElement) -> impl Iterator<Item = UIElement> {
    std::iter::successors(Some(view.clone()), |view| {
        let next = VisualTreeHelper::GetParent(&base::<DependencyObject>(view)).ok()?;
        next.cast().ok()
    })
}

/// The stack that the user is looking at.
fn pile() -> Option<Rc<Pile>> {
    let piles: Vec<_> = PILES.with_borrow_mut(|piles| {
        piles.retain(|pile| pile.strong_count() > 0);
        piles.iter().filter_map(Weak::upgrade).collect()
    });
    let in_layer = |layer: &UIElement| {
        // Nothing around it hides it, such as another tab.
        let here = |pile: &&Rc<Pile>| {
            let views: Vec<_> = around(&pile.pages.element()).collect();
            views.contains(layer) && views.iter().all(|view| did(view.Visibility()) == Visibility::Visible)
        };
        piles.iter().rev().find(here).cloned()
    };
    // In a sheet of a cover first, then in covers, in sheets and at last in the app.
    let rank = |layer: &Rc<Layer>| match (layer.is_sheet, layer.over_cover) {
        (true, true) => 0,
        (false, _) => 1,
        (true, false) => 2,
    };
    let mut order: Vec<_> = LAYERS.with_borrow(|layers| layers.iter().rev().cloned().collect());
    order.sort_by_key(rank);
    order.iter().find_map(|layer| in_layer(&layer.item.view()?)).or_else(|| {
        let base = BASE.with_borrow(|base| base.as_ref().and_then(|base| base.view()));
        // Before the window is there nothing is around anything.
        base.and_then(|base| in_layer(&base)).or_else(|| piles.last().filter(|_| order.is_empty()).cloned())
    })
}

impl Pile {
    /// Puts a screen on top. `way` is from where it comes: 1 for the end, 0 for nowhere.
    fn add(&self, page: BoxView, header: Header, scope: Option<Scope>, way: f64) {
        let is_first = self.screens.borrow().is_empty();
        let (bar, bar_scope) = Scope::run(|| bar(header, !is_first));
        // The bar goes first: it reads signals of the screen.
        let scopes = RefCell::new(std::iter::once(bar_scope).chain(scope).collect());
        let screen = Rc::new(Screen { page: page_item(page), bar: Item::plain(bar, false), scopes });
        let below = self.screens.borrow().last().cloned();
        self.pages.insert(screen.page.clone());
        self.bars.insert(screen.bar.clone());
        self.screens.borrow_mut().push(screen.clone());
        if let Some(below) = below {
            below.bar.show(false);
            self.turn(&screen, &below, way);
        }
    }

    /// Lets one screen take the place of another one.
    fn turn(&self, new: &Rc<Screen>, old: &Rc<Screen>, way: f64) {
        /// How far a screen comes from, in points.
        const FAR: f64 = 60.0;
        new.page.show(true);
        new.bar.show(true);
        let (new, old) = (new.clone(), old.clone());
        tween(&self.pages.element(), (way != 0.0).then_some(TIME), move |part| {
            new.page.look.set(Look { x: way * FAR * (1.0 - part), ..Look::default() });
            new.page.set_opacity(part);
            new.page.moved();
            if part >= 1.0 {
                old.page.show(false);
            }
        });
        let pages = self.pages.element();
        soon(move || focus_first(&pages));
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
        let last = self.screens.borrow().last().cloned();
        if let (Some(last), Some(top)) = (last, gone.last()) {
            self.turn(&last, top, -1.0);
        }
        self.forget(gone);
    }

    fn forget(&self, screens: Vec<Rc<Screen>>) {
        for screen in screens {
            screen.scopes.take().into_iter().for_each(drop);
            self.pages.take_away(&screen.page);
            self.bars.take_away(&screen.bar);
        }
    }
}

/// A button in a bar: only an icon or a word, until the pointer is over it.
fn bar_button(icon: Option<&'static str>, label: &str, color: Color, run: Rc<dyn Fn()>) -> Node {
    let mut button = View::new().padding(8).corner_radius(4).label(label.to_string());
    button.on_click = Some(run);
    match icon {
        Some(icon) => button.child(Icon::new().path(icon).size(18).color(color)),
        None => button.child(Text::new().color(color).text(label.to_string())),
    }
    .into_view()
}

/// The title and the buttons of one screen.
fn bar(header: Header, has_back: bool) -> BoxView {
    let native = BoxView::new(Arrangement::Flow(Flow {
        horizontal: true,
        gap: 4.0,
        padding: Edges { top: 6.0, bottom: 6.0, start: 8.0, end: 8.0 },
        align: Align::Center,
        ..Flow::column()
    }));
    let back = has_back.then(|| {
        let run: Rc<dyn Fn()> = Rc::new(|| {
            go_back();
        });
        bar_button(Some(icons::ARROW_LEFT), &words().back, Color::Text, run)
    });
    let owns = header;
    let title = Text::new().font_size(20).weight(Weight::Semibold).max_lines(1).text(move || owns.title());
    let title = View::new().padding_x(8).padding_y(4).grow(1).child(title).into_view();
    let actions = move |leading: bool| {
        let place = BoxView::new(Arrangement::Flow(Flow { horizontal: true, gap: 4.0, ..Flow::column() }));
        let (target, scope) = (place.clone(), RefCell::new(None));
        effect(move || {
            let wanted: Vec<HeaderAction> =
                header.actions().into_iter().filter(|action| action.leading == leading).collect();
            target.items().iter().for_each(|item| target.take_away(item));
            scope.replace(None);
            let ((), own) = Scope::run(|| {
                for action in wanted {
                    let color = if action.destructive { Color::Danger } else { Color::Accent };
                    let node = bar_button(action.icon, &action.label, color, action.on_click.clone());
                    target.insert(build(&node));
                }
            });
            scope.replace(Some(own));
        });
        Item::plain(place, false)
    };
    let mut items: Vec<Rc<Item>> = back.iter().map(build).collect();
    items.push(actions(true));
    items.push(build(&title));
    items.push(actions(false));
    native.insert_all(items);
    native
}

/// Builds a `Stack`.
pub(crate) fn build_stack(stack: &crate::Stack) -> Built {
    let (pages, bars) = (BoxView::layers(), BoxView::layers());
    let native = BoxView::column();
    if !stack.hide_header {
        native.insert(Item::plain(bars.clone(), false));
    }
    native.insert(page_item(pages.clone()));
    let pile = Rc::new(Pile { pages, bars, screens: RefCell::default() });
    pile.add(screen(&stack.children), stack.header, None, 0.0);
    PILES.with_borrow_mut(|piles| piles.push(Rc::downgrade(&pile)));
    // The stack lives as long as the part of the app that built it.
    on_cleanup(move || {
        for screen in pile.screens.take() {
            screen.scopes.take().into_iter().for_each(drop);
        }
        drop(pile);
    });
    native.into()
}

/// Builds a screen that owns its signals and effects.
fn titled(title: String, build_screen: BuildScreen) -> (BoxView, Header, Scope) {
    let ((view, header), scope) = Scope::run(|| {
        let (header, node) = Header::build(title, build_screen);
        let native = BoxView::column();
        native.insert(build(&node));
        // The one below must not be seen while this one comes in.
        follow_ground(&native);
        (native, header)
    });
    (view, header, scope)
}

fn needs_stack(what: &str) {
    platform()
        .show_error(&format!("`{what}` needs a `Stack`: wrap the screen (or the tab's content) in `Stack {{ ... }}`."));
}

pub(super) fn push(title: String, build: BuildScreen) {
    let Some(pile) = pile() else { return needs_stack("push") };
    let (view, header, scope) = titled(title, build);
    pile.add(view, header, Some(scope), 1.0);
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
    let (view, header, scope) = titled(title, build);
    let old = pile.screens.take();
    pile.forget(old);
    pile.add(view, header, Some(scope), 0.0);
}

// ---------------------------------------------------------------------------
// Tabs
// ---------------------------------------------------------------------------

/// Builds the `Tabs` of the app: a list at the side where there is room for it, and otherwise a
/// row below the screen.
pub(crate) fn build_tabs(tabs: &crate::Tabs) -> Built {
    let pages = BoxView::layers();
    let mut all = Vec::new();
    for child in &tabs.children {
        let Node::Tab(tab) = child else {
            continue;
        };
        let content = match tab.children.as_slice() {
            [Node::Stack(stack)] => late::stack(stack),
            children => screen(children).into(),
        };
        let item = page_item(content);
        item.show(all.is_empty());
        pages.insert(item.clone());
        all.push(item);
    }
    let selected = tabs.selected;
    if let Some(selected) = selected {
        effect(move || {
            let now = selected.get().min(all.len().saturating_sub(1));
            all.iter().enumerate().for_each(|(position, item)| item.show(position == now));
        });
    }
    let bar = |is_wide: bool| {
        let buttons =
            tabs.children.iter().filter_map(|child| if let Node::Tab(tab) = child { Some(tab) } else { None });
        let buttons = buttons.enumerate().map(|(position, tab)| build(&tab_button(tab, position, selected, is_wide)));
        let padding = if is_wide { 8.0 } else { 4.0 };
        let native = BoxView::new(Arrangement::Flow(Flow {
            horizontal: !is_wide,
            gap: 4.0,
            padding: Edges { top: padding, bottom: padding, start: padding, end: padding },
            ..Flow::column()
        }));
        native.insert_all(buttons.collect());
        let target = native.clone();
        effect(move || target.set_ground(&look::brush(Color::Surface)));
        let wish = Wish { width: is_wide.then_some(200.0), ..Wish::default() };
        Item::new(native.into(), wish, false, None)
    };
    let (side, below) = (bar(true), bar(false));
    let row = BoxView::new(Arrangement::Flow(Flow { horizontal: true, ..Flow::column() }));
    row.insert_all(vec![side.clone(), page_item(pages)]);
    let native = BoxView::column();
    native.insert_all(vec![page_item(row), below.clone()]);
    effect(move || {
        let is_wide = wide();
        side.show(is_wide);
        below.show(!is_wide);
    });
    native.into()
}

fn tab_button(tab: &crate::Tab, position: usize, selected: Option<crate::Signal<usize>>, is_wide: bool) -> Node {
    let is_chosen = move || selected.is_some_and(|selected| selected.get() == position);
    let ground = move || if is_chosen() { Color::Text.alpha(0.08) } else { Color::Text.alpha(0.0) };
    let ink = move || if is_chosen() { Color::Accent } else { Color::Text };
    let mut content: Vec<Node> = Vec::new();
    if !tab.icon.is_empty() {
        content.push(Icon::new().path(tab.icon.clone()).size(20).color(ink).into_view());
    }
    let title = Text::new().max_lines(1).font_size(if is_wide { 14 } else { 12 }).text(tab.title.clone());
    content.push(if is_wide { title.grow(1).into_view() } else { title.into_view() });
    let badge = tab.badge.clone().unwrap_or(Prop::Static(String::new()));
    let (has, name) = (badge.clone(), badge.clone());
    content.push(Node::when(
        move || !has.current().is_empty(),
        move || {
            let badge = badge.clone();
            let text = Text::new().font_size(11).color(Color::OnAccent).text(move || badge.current());
            vec![
                View::new()
                    .background(Color::Danger)
                    .corner_radius(8)
                    .padding_x(6)
                    .padding_y(1)
                    .child(text)
                    .into_view(),
            ]
        },
        Vec::new,
    ));
    let title = tab.title.clone();
    let label = move || {
        let badge = name.current();
        if badge.is_empty() { title.clone() } else { format!("{title}, {badge}") }
    };
    let click = move || {
        if let Some(selected) = selected.filter(|selected| selected.is_alive() && selected.get_untracked() != position)
        {
            selected.set(position);
        }
    };
    let button = if is_wide {
        let row = content.into_iter().fold(Row::new().gap(12).align(Align::Center), Row::child);
        View::new().padding_x(12).padding_y(9).child(row)
    } else {
        content.into_iter().fold(View::new().grow(1).padding(6).gap(4).align(Align::Center), View::child)
    };
    button.corner_radius(4).background(ground).selected(is_chosen).label(label).on_click(click).into_view()
}

// ---------------------------------------------------------------------------
// Sheets and covers
// ---------------------------------------------------------------------------

/// Gives the focus to the first thing in there that can have it.
fn focus_first(view: &UIElement) {
    let first = FocusManager::FindFirstFocusableElement(&base::<DependencyObject>(view));
    if let Ok(first) = first.and_then(|first| first.cast::<UIElement>()) {
        // Not as if somebody had used the Tab key, which would draw a frame around it.
        let _ = first.Focus(FocusState::Programmatic);
    }
}

/// Lets only the highest layer be reached, by the pointer, the keyboard and a screen reader.
fn reach_the_highest() {
    let mut all: Vec<UIElement> = BASE.with_borrow(|base| base.iter().filter_map(|base| base.view()).collect());
    LAYERS.with_borrow(|layers| all.extend(layers.iter().filter_map(|layer| layer.item.view())));
    let last = all.len().saturating_sub(1);
    for (position, view) in all.iter().enumerate() {
        let is_top = position == last;
        did(view.SetIsHitTestVisible(is_top));
        // The Tab key goes around in the highest one, and does not get into the others.
        let keys = if is_top && position > 0 { KeyboardNavigationMode::Cycle } else { KeyboardNavigationMode::Local };
        did(view.SetTabFocusNavigation(keys));
        let reads = if is_top { AccessibilityView::Content } else { AccessibilityView::Raw };
        did(AutomationProperties::SetAccessibilityView(&base::<DependencyObject>(view), reads));
    }
    if let Some(top) = all.last().cloned().filter(|_| last > 0) {
        soon(move || focus_first(&top));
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
    // The first one is the app.
    root.insert_at(layer.item.clone(), position + 1);
    LAYERS.with_borrow_mut(|layers| layers.insert(position, layer));
    reach_the_highest();
}

fn remove_layer(id: u64, is_sheet: bool) {
    let gone = LAYERS.with_borrow_mut(|layers| {
        let position = layers.iter().position(|layer| layer.id == id && layer.is_sheet == is_sheet)?;
        Some(layers.remove(position))
    });
    let (Some(gone), Some(root)) = (gone, ROOT.with_borrow(Clone::clone)) else { return };
    let Some(view) = gone.item.view() else { return };
    did(view.SetIsHitTestVisible(false));
    drop(gone.scope.take());
    reach_the_highest();
    let item = gone.item.clone();
    tween(&view, is_sheet.then_some(TIME), move |part| {
        item.set_opacity(1.0 - part);
        if part >= 1.0 {
            root.take_away(&item);
        }
    });
}

pub(super) fn sheet(id: u64, over_cover: bool, build_screen: BuildScreen) {
    let (item, scope) = Scope::run(|| {
        let content = BoxView::column();
        content.insert(build(&build_screen()));
        let scroll = scroller(&content, &Scrolling::default());
        let card = BoxView::layers();
        // Content that scrolls by itself takes the height that there is, and nothing scrolls around it.
        let scrolls = content.0.fills();
        card.insert(Item::plain(if scrolls { content.into() } else { Built::Scroll(base(&scroll), content) }, false));
        card.set_corners((8.0, 8.0));
        card.set_shadow(24.0);
        follow_ground(&card);
        // A click on the card is not one beside it.
        card.feel();
        page_item(shade(id, card))
    });
    let own = item.clone();
    add_layer(Layer { id, is_sheet: true, over_cover, held: Cell::new(false), item, scope: RefCell::new(Some(scope)) });
    if let Some(root) = shown() {
        tween(&base(&root.root), Some(TIME), move |part| own.set_opacity(part));
    }
}

/// What lies between a sheet and the screen under it.
fn shade(id: u64, card: BoxView) -> BoxView {
    let native = BoxView::new(Arrangement::Sheet);
    native.set_ground(&look::shade());
    native.insert(Item::plain(card.clone(), false));
    let own = Here::new(card.element());
    keep(did(native.element().Tapped(move |_, tap| {
        guard(|| {
            let Some(tap) = tap.as_ref().filter(|tap| !did(tap.Handled())) else { return };
            did(tap.SetHandled(true));
            let from = did(base::<super::bindings::RoutedEventArgs>(tap).OriginalSource());
            let is_beside = from.cast::<UIElement>().is_ok_and(|from| !around(&from).any(|view| view == *own));
            if is_beside {
                crate::sheets::close_by_user(id);
            }
        });
    })));
    native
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
    let (item, scope) = Scope::run(|| {
        let native = BoxView::column();
        native.insert(page_item(root_view(&build_screen())));
        follow_ground(&native);
        // Nothing gets through to what is behind it.
        native.feel();
        page_item(native)
    });
    let scope = RefCell::new(Some(scope));
    add_layer(Layer { id, is_sheet: false, over_cover: false, held: Cell::new(true), item, scope });
}

pub(super) fn uncover(id: u64) {
    remove_layer(id, false);
}
