//! `List`: a `GtkListView`, which makes only the rows that fit on the screen and uses them again.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::subclass::prelude::*;
use gtk4::{gdk, gio, glib};

use super::boxes::{Arrangement, BoxView, Item};
use super::elements::{build, follow_scrolling, on_refresh, scrolled};
use super::paint::{rgba, styled};
use crate::layout::{Flow, Wish};
use crate::platform::guard;
use crate::reactive::{Scope, Signal, effect, on_cleanup, signal};
use crate::view::{Color, Edges, List, Separators};

/// A list that only knows how long it is. What a row shows comes from its position.
#[derive(Default)]
pub struct CountState {
    count: Cell<u32>,
}

#[glib::object_subclass]
impl ObjectSubclass for CountState {
    const NAME: &'static str = "UxideCount";
    type Type = Count;
    type Interfaces = (gio::ListModel,);
}

impl ObjectImpl for CountState {}

impl ListModelImpl for CountState {
    fn item_type(&self) -> glib::Type {
        glib::Object::static_type()
    }

    fn n_items(&self) -> u32 {
        self.count.get()
    }

    fn item(&self, position: u32) -> Option<glib::Object> {
        // Another one each time: GTK does not take the same entry twice.
        (position < self.count.get()).then(|| glib::BoxedAnyObject::new(()).upcast())
    }
}

glib::wrapper! {
    pub struct Count(ObjectSubclass<CountState>) @implements gio::ListModel;
}

impl Count {
    /// Adds or removes entries at the end, so that the rows before them stay.
    fn set(&self, count: usize) {
        let count = u32::try_from(count).unwrap_or(u32::MAX);
        let before = self.imp().count.replace(count);
        if count != before {
            let same = count.min(before);
            self.items_changed(same, before - same, count - same);
        }
    }
}

/// A row and the part of the app that belongs to it.
struct Row {
    index: Signal<usize>,
    _scope: Scope,
}

pub(crate) fn build_list(list: &List) -> gtk4::Widget {
    let model: Count = glib::Object::new();
    // Rows end with the list, also those that GTK keeps for later.
    let rows: Rc<RefCell<std::collections::HashMap<usize, Row>>> = Rc::default();
    let factory = gtk4::SignalListItemFactory::new();
    let (above, beside) = list.row_space();
    let settings = Rc::new(Handlers {
        row: list.row.clone(),
        on_swipe: list.on_swipe.clone(),
        on_move: list.on_move.clone(),
        padding: Edges { top: above, bottom: above, start: beside, end: beside },
    });
    let key = |entry: &gtk4::ListItem| entry.as_ptr() as usize;
    // GTK 4.12 says here that it can also be the head of a section.
    let as_row = |entry: &glib::Object| entry.clone().downcast::<gtk4::ListItem>().ok();
    let (all, own) = (rows.clone(), settings.clone());
    factory.connect_setup(move |_, entry| {
        let Some(entry) = as_row(entry.upcast_ref()) else { return };
        guard(|| {
            let (index, scope) = Scope::run(|| own.make(&entry));
            all.borrow_mut().insert(key(&entry), Row { index, _scope: scope });
        });
    });
    let all = rows.clone();
    let show = move |entry: &gtk4::ListItem| {
        let index = all.borrow().get(&key(entry)).map(|row| row.index);
        let position = entry.position();
        if let Some(index) = index.filter(|index| position != gtk4::INVALID_LIST_POSITION && index.is_alive())
            && index.get_untracked() != position as usize
        {
            guard(|| index.set(position as usize));
        }
    };
    let bind = show.clone();
    factory.connect_bind(move |_, entry| {
        let Some(entry) = as_row(entry.upcast_ref()) else { return };
        bind(&entry);
        // Rows behind one that was removed get another position and are not bound again.
        let show = show.clone();
        // SAFETY: only this function and the next one use the name, always with this type.
        unsafe {
            if entry.data::<glib::SignalHandlerId>("uxide-position").is_none() {
                let follows = entry.connect_position_notify(move |entry| show(entry));
                entry.set_data("uxide-position", follows);
            }
        }
    });
    let all = rows.clone();
    factory.connect_teardown(move |_, entry| {
        if let Some(entry) = as_row(entry.upcast_ref()) {
            entry.set_child(None::<&gtk4::Widget>);
            let gone = all.borrow_mut().remove(&key(&entry));
            drop(gone);
        }
    });
    on_cleanup(move || drop(rows.take()));

    let native = gtk4::ListView::new(Some(gtk4::NoSelection::new(Some(model.clone()))), Some(factory));
    // The least height of a container is nothing, and with that all rows would be on top of each other.
    native.set_vscroll_policy(gtk4::ScrollablePolicy::Natural);
    let is_chosen = list.on_select.is_some();
    native.set_single_click_activate(is_chosen);
    if let Some(on_select) = list.on_select.clone() {
        native.connect_activate(move |_, position| guard(|| on_select(position as usize)));
    }
    let (target, inset) = (
        native.clone(),
        match list.separators {
            None | Some(Separators::Usual) => Some(0.0),
            Some(Separators::None) => None,
            Some(Separators::Inset(start)) => Some(start.max(0.0)),
        },
    );
    effect(move || {
        // The color of a line between the rows, and where it begins.
        let line = inset.map_or(String::new(), |_| format!("--uxide-line: {};", rgba(Color::Separator)));
        let _ = line;
        styled(&target, "background: none; color: inherit;");
    });
    native.set_show_separators(inset.is_some());
    let scroll = scrolled(&native);
    let target = native.clone();
    follow_scrolling(&scroll, &list.scrolling, move |row| {
        let target = target.clone();
        super::soon(move || {
            let _ = target.activate_action("list.scroll-to-item", Some(&(row as u32).to_variant()));
        });
    });
    list.count.bind(move |count| model.set(count));

    let outer = BoxView::new(Arrangement::Layers(Edges::default()));
    outer.insert(Item::new(scroll.clone().upcast(), Wish::default(), true, None), None);
    on_refresh(&outer, &scroll, &list.refresh);
    outer.upcast()
}

struct Handlers {
    row: Option<Rc<dyn Fn(Signal<usize>) -> crate::Node>>,
    on_swipe: Option<crate::view::SwipeAction>,
    on_move: Option<Rc<dyn Fn(usize, usize)>>,
    padding: Edges,
}

impl Handlers {
    /// Builds a row that shows whatever position its signal has.
    fn make(&self, entry: &gtk4::ListItem) -> Signal<usize> {
        let first = entry.position();
        let index = signal(if first == gtk4::INVALID_LIST_POSITION { 0 } else { first as usize });
        let holder = BoxView::new(Arrangement::Flow(Flow { padding: self.padding, ..Flow::column() }));
        if let Some(row) = &self.row {
            holder.insert(build(&row(index)), None);
        }
        if let Some(on_move) = &self.on_move {
            movable(&holder, index, on_move.clone());
        }
        self.add_menu(&holder, index);
        entry.set_child(Some(&holder));
        index
    }

    /// A mouse cannot swipe. The right button offers the same, and moving a row for people who
    /// cannot drag.
    fn add_menu(&self, holder: &BoxView, index: Signal<usize>) {
        let (swipe, moves) = (self.on_swipe.clone(), self.on_move.clone());
        if swipe.is_none() && moves.is_none() {
            return;
        }
        let entries = move || {
            let mut entries: Vec<super::menus::Entry> = Vec::new();
            if let Some(moves) = &moves {
                let words = crate::language::words();
                let now = index.get_untracked();
                let (up, down) = (moves.clone(), moves.clone());
                entries.push(super::menus::Entry {
                    title: words.move_up,
                    disabled: now == 0,
                    run: Rc::new(move || up(now, now.saturating_sub(1))),
                    ..Default::default()
                });
                entries.push(super::menus::Entry {
                    title: words.move_down,
                    run: Rc::new(move || down(now, now + 1)),
                    ..Default::default()
                });
            }
            if let Some((name, run)) = &swipe {
                let run = run.clone();
                entries.push(super::menus::Entry {
                    title: name.clone(),
                    destructive: true,
                    run: Rc::new(move || run(index.get_untracked())),
                    ..Default::default()
                });
            }
            entries
        };
        holder.feel();
        // It ends with the row.
        let _forever = super::menus::attach(holder.upcast_ref(), false, Rc::new(entries));
    }
}

/// Lets a row be dragged to the place of another one.
fn movable(holder: &BoxView, index: Signal<usize>, on_move: Rc<dyn Fn(usize, usize)>) {
    holder.feel();
    let drag = gtk4::DragSource::builder().actions(gdk::DragAction::MOVE).build();
    drag.connect_prepare(move |drag, x, y| {
        let row = drag.widget()?;
        drag.set_icon(Some(&gtk4::WidgetPaintable::new(Some(&row))), x as i32, y as i32);
        Some(gdk::ContentProvider::for_value(&(index.get_untracked() as u32).to_value()))
    });
    holder.add_controller(drag);
    let drop = gtk4::DropTarget::new(u32::static_type(), gdk::DragAction::MOVE);
    drop.connect_drop(move |_, from, _, _| {
        let Ok(from) = from.get::<u32>() else { return false };
        let to = index.get_untracked();
        if from as usize != to {
            // GTK is still busy with the drop.
            let on_move = on_move.clone();
            super::soon(move || on_move(from as usize, to));
        }
        true
    });
    holder.add_controller(drop);
}
