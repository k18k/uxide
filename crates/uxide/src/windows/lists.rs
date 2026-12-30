//! `List`: an `ItemsRepeater`, which makes only the rows that fit on the screen and uses them again.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use windows_collections::IObservableVector;
use windows_core::{IInspectable, Interface, implement_decl};

use super::bindings::{
    BringIntoViewOptions, DataPackageOperation, ElementFactoryGetArgs, ElementFactoryRecycleArgs, FlyoutBase,
    FrameworkElement, IElementFactory, IElementFactory_Impl, ItemsRepeater, MenuFlyout, MenuFlyoutItem,
    MenuFlyoutItemBase, ScrollViewer, UIElement,
};
use super::boxes::{Arrangement, BoxView, Built, Item};
use super::elements::{build, follow_scrolling, refreshable, scrolled};
use super::{Here, base, did, keep, soon};
use crate::layout::Flow;
use crate::platform::guard;
use crate::reactive::{Scope, Signal, on_cleanup, signal};
use crate::view::{Edges, Frame, List, Separators, View};

/// A row and the part of the app that belongs to it.
struct Row {
    _holder: BoxView,
    index: Signal<usize>,
    _scope: Scope,
}

struct Rows {
    row: Option<Rc<dyn Fn(Signal<usize>) -> crate::Node>>,
    on_select: Option<Rc<dyn Fn(usize)>>,
    on_swipe: Option<crate::view::SwipeAction>,
    on_move: Option<Rc<dyn Fn(usize, usize)>>,
    count: Rc<Cell<usize>>,
    padding: Edges,
    /// Where the line under a row begins, if there is one.
    line: Option<f64>,
    /// All of them, by the address of their view, and those that show nothing now.
    all: RefCell<HashMap<usize, Row>>,
    free: RefCell<Vec<UIElement>>,
}

struct Factory(Here<Rc<Rows>>);

implement_decl! {
    impl Factory as Factory_Impl: [IElementFactory]
}

impl IElementFactory_Impl for Factory_Impl {
    fn GetElement(&self, asked: windows_core::Ref<ElementFactoryGetArgs>) -> windows_core::Result<UIElement> {
        let position: i32 = asked.ok()?.Data()?.cast::<windows_reference::IReference<i32>>()?.Value()?;
        Ok(self.0.show(usize::try_from(position).unwrap_or(0)))
    }

    fn RecycleElement(&self, given: windows_core::Ref<ElementFactoryRecycleArgs>) -> windows_core::Result<()> {
        self.0.free.borrow_mut().push(given.ok()?.Element()?);
        Ok(())
    }
}

fn address(view: &UIElement) -> usize {
    view.as_raw() as usize
}

impl Rows {
    /// A row that shows this position: one that is free, or a new one.
    fn show(self: &Rc<Self>, position: usize) -> UIElement {
        if let Some(view) = self.free.borrow_mut().pop() {
            let index = self.all.borrow().get(&address(&view)).map(|row| row.index);
            if let Some(index) = index.filter(|index| index.is_alive() && index.get_untracked() != position) {
                guard(|| index.set(position));
            }
            return view;
        }
        let ((holder, index), scope) = Scope::run(|| self.make(position));
        let view = holder.element();
        self.all.borrow_mut().insert(address(&view), Row { _holder: holder, index, _scope: scope });
        view
    }

    /// Builds a row that shows whatever position its signal has.
    fn make(self: &Rc<Self>, position: usize) -> (BoxView, Signal<usize>) {
        let index = signal(position);
        let flow = Flow { padding: self.padding, ..Flow::column() };
        let look = View {
            on_click: self.on_select.clone().map(|run| Rc::new(move || run(index.get_untracked())) as Rc<dyn Fn()>),
            corner_radius: 4.0,
            frame: Frame::default(),
            ..View::default()
        };
        let holder = super::elements::surface_of_view(&look, Arrangement::Flow(flow));
        // On its own: a row that fails must not take the list with it.
        guard(|| {
            if let Some(row) = &self.row {
                holder.insert(build(&row(index)));
            }
        });
        if let Some(from) = self.line {
            holder.line_below(from);
        }
        if let Some(on_move) = &self.on_move {
            movable(&holder.element(), index, on_move.clone());
        }
        self.add_menu(&holder, index);
        (holder, index)
    }

    /// A mouse cannot swipe. The right button offers the same, and moving a row for people who
    /// cannot drag.
    fn add_menu(self: &Rc<Self>, holder: &BoxView, index: Signal<usize>) {
        if self.on_swipe.is_none() && self.on_move.is_none() {
            return;
        }
        holder.feel();
        let menu = did(MenuFlyout::new());
        let add = |title: &str, run: Rc<dyn Fn()>| {
            let entry = did(MenuFlyoutItem::new());
            did(entry.SetText(title));
            let run = Here::new(run);
            keep(did(entry.Click(move |_, _| {
                // The menu is still there, and the row may be gone after this.
                let run = run.clone();
                soon(move || run());
            })));
            did(did(menu.Items()).Append(&base::<MenuFlyoutItemBase>(&entry)));
            entry
        };
        let mut moves = Vec::new();
        if let Some(on_move) = &self.on_move {
            let words = crate::language::words();
            let (up, down) = (on_move.clone(), on_move.clone());
            moves.push(add(
                &words.move_up,
                Rc::new(move || {
                    let now = index.get_untracked();
                    up(now, now.saturating_sub(1));
                }),
            ));
            moves.push(add(
                &words.move_down,
                Rc::new(move || {
                    let now = index.get_untracked();
                    down(now, now + 1);
                }),
            ));
        }
        if let Some((name, run)) = &self.on_swipe {
            let run = run.clone();
            add(name, Rc::new(move || run(index.get_untracked())));
        }
        let own = Here::new((moves, self.count.clone()));
        keep(did(base::<FlyoutBase>(&menu).Opening(move |_, _| {
            guard(|| {
                if let [up, down] = own.0.as_slice() {
                    let now = index.get_untracked();
                    did(base::<super::bindings::Control>(up).SetIsEnabled(now > 0));
                    did(base::<super::bindings::Control>(down).SetIsEnabled(now + 1 < own.1.get()));
                }
            });
        })));
        did(holder.element().SetContextFlyout(&base::<FlyoutBase>(&menu)));
    }
}

/// Builds a `List`.
pub(crate) fn build_list(list: &List) -> Built {
    let (above, beside) = list.row_space();
    let count = Rc::new(Cell::new(0));
    let rows = Rc::new(Rows {
        row: list.row.clone(),
        on_select: list.on_select.clone(),
        on_swipe: list.on_swipe.clone(),
        on_move: list.on_move.clone(),
        count: count.clone(),
        padding: Edges { top: above, bottom: above, start: beside, end: beside },
        line: match list.separators {
            Some(Separators::None) => None,
            Some(Separators::Inset(from)) => Some(from),
            Some(Separators::Usual) | None => Some(0.0),
        },
        all: RefCell::default(),
        free: RefCell::default(),
    });
    let native = did(ItemsRepeater::new());
    let factory: IElementFactory = Factory(Here::new(rows.clone())).into();
    did(native.SetItemTemplate(&factory));
    // The list only knows how long it is. What a row shows comes from its position.
    // SAFETY: only this thread and WinUI on it use the list, and it holds nothing but numbers.
    let positions = unsafe { IObservableVector::<IInspectable>::from_unchecked(Vec::new()) };
    did(native.SetItemsSource(&positions));
    let scroll = scrolled(&base(&native));
    let (target, own) = (native.clone(), scroll.clone());
    follow_scrolling(&scroll, &base::<FrameworkElement>(&native), &list.scrolling, move |row| {
        let (target, scroll) = (target.clone(), own.clone());
        soon(move || show_row(&scroll, &target, row));
    });
    // Rows end with the list, also those that are kept for later.
    let target = native.clone();
    on_cleanup(move || {
        let _ = target.SetItemsSource(None::<&IInspectable>);
        rows.free.take();
        drop(rows.all.take());
    });
    list.count.bind(move |new| {
        // At the end, so that the rows before it stay.
        for position in count.get()..new {
            did(positions.Append(&base::<IInspectable>(&windows_reference::IReference::from(position as i32))));
        }
        for _ in new..count.get() {
            did(positions.RemoveAtEnd());
        }
        count.set(new);
    });
    let outer = BoxView::layers();
    outer.insert(Item::plain(Built::Rows(refreshable(&scroll, &list.refresh)), true));
    outer.into()
}

/// Scrolls until a row stands at the top.
fn show_row(scroll: &ScrollViewer, list: &ItemsRepeater, row: usize) {
    let Ok(view) = list.GetOrCreateElement(row as i32) else { return };
    did(base::<UIElement>(scroll).UpdateLayout());
    let how = did(BringIntoViewOptions::new());
    did(how.SetVerticalAlignmentRatio(0.0));
    did(how.SetAnimationDesired(false));
    did(view.StartBringIntoViewWithOptions(&how));
}

thread_local! {
    /// The row that is dragged now.
    static DRAGGED: Cell<Option<(usize, usize)>> = const { Cell::new(None) };
}

/// Lets a row be dragged to the place of another one of the same list.
fn movable(holder: &UIElement, index: Signal<usize>, on_move: Rc<dyn Fn(usize, usize)>) {
    // The same for all rows of a list, and another one for each list.
    let list = Rc::as_ptr(&on_move).cast::<()>() as usize;
    did(holder.SetCanDrag(true));
    did(holder.SetAllowDrop(true));
    keep(did(holder.DragStarting(move |_, drag| {
        guard(|| {
            DRAGGED.set(Some((list, index.get_untracked())));
            if let Some(drag) = drag.as_ref() {
                did(did(drag.Data()).SetRequestedOperation(DataPackageOperation::Move));
            }
        });
    })));
    keep(did(holder.DragOver(move |_, drag| {
        guard(|| {
            let is_own = DRAGGED.get().is_some_and(|(from, _)| from == list);
            if let Some(drag) = drag.as_ref().filter(|_| is_own) {
                did(drag.SetAcceptedOperation(DataPackageOperation::Move));
                did(drag.SetHandled(true));
            }
        });
    })));
    let on_move = Here::new(on_move);
    keep(did(holder.Drop(move |_, _| {
        guard(|| {
            let Some((_, from)) = DRAGGED.take().filter(|(known, _)| *known == list) else { return };
            let to = index.get_untracked();
            if from != to {
                // WinUI is still busy with the drop.
                let on_move = on_move.clone();
                soon(move || on_move(from, to));
            }
        });
    })));
}
