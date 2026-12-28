//! The widget behind every container. It places its children by the rules in `layout.rs`, as on
//! iOS, and paints what a container can have: a background, round corners, lines and a shadow.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::subclass::prelude::*;
use gtk4::{gdk, glib, graphene, gsk};

use super::motion::{Look, tween};
use super::paint::Paint;
use crate::layout::{self, Extent, Flow, Place, Space, Wish};
use crate::view::{Appear, Edges, Frame};

/// How a container arranges its children.
#[derive(Clone, Copy)]
pub(super) enum Arrangement {
    Flow(Flow),
    /// On top of each other, with a space around them.
    Layers(Edges),
    /// The body of an `if`, `for` or `match`: its widgets belong to the container around it.
    Region,
    /// A picture, which has no children.
    Picture,
}

/// An element on screen, with what it asks of the container around it.
pub(super) struct Item {
    pub widget: gtk4::Widget,
    pub wish: Cell<Wish>,
    /// Whether it takes the height that is left, whatever is in it.
    pub fills: bool,
    /// How it is moved and turned.
    pub look: Cell<Look>,
    pub disappear: Option<(Appear, f64)>,
    /// Where it was placed last.
    place: Cell<Option<Place>>,
    /// How far it still is from its place, while it glides there.
    behind: Cell<(f64, f64)>,
}

impl Item {
    pub fn new(widget: gtk4::Widget, wish: Wish, fills: bool, frame: Option<&Frame>) -> Rc<Item> {
        let disappear = frame.and_then(|frame| {
            let time = frame.animate.unwrap_or(super::motion::APPEAR_TIME);
            frame.disappear.map(|motion| (motion, time))
        });
        Rc::new(Item {
            widget,
            wish: Cell::new(wish),
            fills,
            look: Cell::new(Look::default()),
            disappear,
            place: Cell::new(None),
            behind: Cell::new((0.0, 0.0)),
        })
    }

    fn region(&self) -> Option<&BoxView> {
        self.widget.downcast_ref::<BoxView>().filter(|view| view.is_region())
    }

    /// Whether it wants all the height there is.
    fn wants_height(&self) -> bool {
        self.wish.get().height.is_none()
            && (self.fills || self.widget.downcast_ref::<BoxView>().is_some_and(BoxView::fills))
    }

    /// Shows how it is moved now.
    pub fn moved(&self) {
        if let Some(container) = container_of(&self.widget) {
            container.queue_allocate();
        }
    }

    /// Shows that it asks for another size.
    pub fn asks_again(&self) {
        self.widget.queue_resize();
    }

    /// Gives the widget its place. In a language that runs from right to left the start is on
    /// the right.
    fn put(&self, place: Place, space: f64) {
        self.place.set(Some(place));
        let is_mirrored = self.widget.direction() == gtk4::TextDirection::Rtl;
        let x = if is_mirrored { space - place.x - place.width } else { place.x };
        let (left, top) = (x.round(), place.y.round());
        let (least_width, ..) = self.widget.measure(gtk4::Orientation::Horizontal, -1);
        let width = ((x + place.width).round() - left).max(f64::from(least_width)) as i32;
        // GTK complains about less than a widget needs.
        let (least_height, ..) = self.widget.measure(gtk4::Orientation::Vertical, width);
        let height = ((place.y + place.height).round() - top).max(f64::from(least_height)) as i32;
        let (behind_x, behind_y) = self.behind.get();
        let look = self.look.get();
        let start = graphene::Point::new((left + behind_x) as f32, (top + behind_y) as f32);
        let moved = gsk::Transform::new().translate(&start);
        self.widget.allocate(width, height, -1, look.transform(moved, width, height));
    }
}

/// The container that places a widget.
pub(super) fn container_of(widget: &gtk4::Widget) -> Option<BoxView> {
    let mut around = widget.parent();
    while let Some(view) = around.and_downcast::<BoxView>() {
        if !view.is_region() {
            return Some(view);
        }
        around = view.parent();
    }
    None
}

#[derive(Default)]
pub struct BoxState {
    arrangement: Cell<Option<Arrangement>>,
    items: RefCell<Vec<Rc<Item>>>,
    /// Out of the layout, on their way to disappear.
    leaving: RefCell<Vec<Rc<Item>>>,
    pub(super) paint: RefCell<Paint>,
    /// What was measured since something in it has changed.
    sizes: RefCell<Vec<(Space, Extent)>>,
    fills: Cell<Option<bool>>,
    /// How long children glide to a new place, in milliseconds.
    pub(super) glide: Cell<Option<f64>>,
    /// Whether it has a use for the pointer.
    pub(super) feels: Cell<bool>,
    pub(super) pressed: Cell<bool>,
}

#[glib::object_subclass]
impl ObjectSubclass for BoxState {
    const NAME: &'static str = "UxideBox";
    type Type = BoxView;
    type ParentType = gtk4::Widget;
}

impl ObjectImpl for BoxState {
    fn dispose(&self) {
        while let Some(child) = self.obj().first_child() {
            child.unparent();
        }
    }
}

impl WidgetImpl for BoxState {
    fn request_mode(&self) -> gtk4::SizeRequestMode {
        gtk4::SizeRequestMode::HeightForWidth
    }

    fn measure(&self, orientation: gtk4::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
        let natural = match (orientation, for_size) {
            (gtk4::Orientation::Horizontal, _) => {
                if for_size < 0 {
                    // GTK keeps this answer until something in here changes, and then asks
                    // again. So that is the moment to forget the other ones.
                    self.sizes.borrow_mut().clear();
                    self.fills.set(None);
                }
                self.obj().extent_now(Space::Open).width
            }
            (_, ..0) => self.obj().extent(Space::Open).height,
            (_, width) => self.obj().extent(Space::Exactly(width.into())).height,
        };
        // Whoever has too little space gets less, and does not make the window larger.
        (0, natural.ceil() as i32, -1, -1)
    }

    fn size_allocate(&self, width: i32, height: i32, _baseline: i32) {
        self.obj().place_children(f64::from(width), f64::from(height));
    }

    fn snapshot(&self, snapshot: &gtk4::Snapshot) {
        let view = self.obj();
        let (width, height) = (view.width() as f32, view.height() as f32);
        let paint = self.paint.borrow();
        if self.pressed.get() {
            snapshot.push_opacity(0.6);
        }
        let clips = paint.below(snapshot, width, height);
        // What is in the container.
        let mut child = view.first_child();
        while let Some(widget) = child {
            view.snapshot_child(&widget, snapshot);
            child = widget.next_sibling();
        }
        paint.above(snapshot, width, height, clips);
        if view.is_focusable() && view.state_flags().contains(gtk4::StateFlags::PRELIGHT) {
            paint.under_pointer(snapshot, width, height);
        }
        if self.pressed.get() {
            snapshot.pop();
        }
    }

    /// Moves the focus in the order in which the app has the elements. GTK would go by their places,
    /// and what stands in an `if` or a `for` has none that it knows of.
    fn focus(&self, direction: gtk4::DirectionType) -> bool {
        let view = self.obj();
        let is_forward = match direction {
            gtk4::DirectionType::TabForward => true,
            gtk4::DirectionType::TabBackward => false,
            _ => return self.parent_focus(direction),
        };
        let focused = view.root().and_then(|root| root.focus());
        let is_here = focused.as_ref() == Some(view.upcast_ref());
        let is_inside = !is_here && focused.as_ref().is_some_and(|focused| focused.is_ancestor(&*view));
        if is_forward && !is_here && !is_inside && view.is_focusable() {
            return view.grab_focus();
        }
        if is_here && !is_forward {
            return false;
        }
        let mut children = Vec::new();
        let mut child = view.first_child();
        while let Some(widget) = child {
            child = widget.next_sibling();
            children.push(widget);
        }
        if !is_forward {
            children.reverse();
        }
        let has_focus = |child: &gtk4::Widget| {
            focused.as_ref().is_some_and(|focused| focused == child || focused.is_ancestor(child))
        };
        let start = children.iter().position(has_focus).filter(|_| is_inside).unwrap_or(0);
        children[start..].iter().any(|child| child.child_focus(direction))
            || !is_forward && view.is_focusable() && view.grab_focus()
    }

    fn state_flags_changed(&self, before: &gtk4::StateFlags) {
        self.parent_state_flags_changed(before);
        let view = self.obj();
        let is_over = |flags: gtk4::StateFlags| flags.contains(gtk4::StateFlags::PRELIGHT);
        if view.is_focusable() && is_over(*before) != is_over(view.state_flags()) {
            view.queue_draw();
        }
    }

    /// The empty parts of a container let the pointer through, to what is behind it.
    fn contains(&self, x: f64, y: f64) -> bool {
        self.feels.get() && self.parent_contains(x, y)
    }
}

glib::wrapper! {
    /// The widget behind every container.
    pub struct BoxView(ObjectSubclass<BoxState>)
        @extends gtk4::Widget,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget;
}

/// The items of a container while it is measured or arranged.
struct Shown {
    items: Vec<Rc<Item>>,
    wishes: Vec<Wish>,
}

impl layout::Children for Shown {
    fn count(&self) -> usize {
        self.items.len()
    }

    fn wish(&self, child: usize) -> Wish {
        self.wishes[child]
    }

    fn size(&self, child: usize, space: Space) -> Extent {
        natural_size(&self.items[child].widget, space)
    }
}

/// How large a widget is with that much width.
pub(super) fn natural_size(widget: &gtk4::Widget, space: Space) -> Extent {
    if let Some(view) = widget.downcast_ref::<BoxView>() {
        return view.extent(space);
    }
    let limit = match space {
        Space::Open => f64::INFINITY,
        Space::AtMost(width) | Space::Exactly(width) => width,
    };
    if let Some(scroll) = widget.downcast_ref::<gtk4::ScrolledWindow>() {
        let content = super::elements::content_of(scroll);
        return content.map_or(Extent::default(), |content| content.extent(space));
    }
    if let (Some(label), true) = (widget.downcast_ref::<gtk4::Label>(), limit.is_finite()) {
        // GTK would take all the width as soon as a text needs two lines.
        let text = label.layout().copy();
        text.set_width((limit.floor() as i32).max(1).saturating_mul(gtk4::pango::SCALE));
        let (width, height) = text.pixel_size();
        return Extent { width: f64::from(width).min(limit), height: height.into() };
    }
    let (least, natural_width, ..) = widget.measure(gtk4::Orientation::Horizontal, -1);
    let mut width = f64::from(natural_width);
    if widget.is::<gtk4::Entry>() || widget.is::<gtk4::Overlay>() {
        /// It would be as wide as what is typed in it, and grow with it.
        const USUAL_FIELD: f64 = 170.0;
        width = USUAL_FIELD;
    }
    let width = if let Space::Exactly(width) = space { width } else { width.min(limit) };
    // GTK refuses to think about less width than a widget needs.
    let height = widget.measure(gtk4::Orientation::Vertical, (width.round() as i32).max(least)).1;
    Extent { width, height: height.into() }
}

impl BoxView {
    pub(super) fn new(arrangement: Arrangement) -> BoxView {
        BoxView::with_role(arrangement, gtk4::AccessibleRole::Generic)
    }

    pub(super) fn with_role(arrangement: Arrangement, role: gtk4::AccessibleRole) -> BoxView {
        let view: BoxView = glib::Object::builder().property("accessible-role", role).build();
        view.imp().arrangement.set(Some(arrangement));
        view
    }

    fn arrangement(&self) -> Arrangement {
        self.imp().arrangement.get().unwrap_or(Arrangement::Region)
    }

    pub(super) fn is_region(&self) -> bool {
        matches!(self.arrangement(), Arrangement::Region)
    }

    /// Puts a child into the box, at the end or at a position. One that is here already moves
    /// there.
    pub(super) fn insert(&self, item: Rc<Item>, position: Option<usize>) {
        let mut items = self.imp().items.borrow_mut();
        items.retain(|known| !Rc::ptr_eq(known, &item));
        let position = position.unwrap_or(items.len()).min(items.len());
        let next = items.get(position).map(|next| next.widget.clone());
        item.widget.insert_before(self, next.as_ref());
        items.insert(position, item);
        drop(items);
        self.queue_resize();
    }

    pub(super) fn items(&self) -> Vec<Rc<Item>> {
        self.imp().items.borrow().clone()
    }

    /// Takes a child away, with the motion it has for that.
    pub(super) fn take_away(&self, item: &Rc<Item>) {
        self.imp().items.borrow_mut().retain(|known| !Rc::ptr_eq(known, item));
        let leaves = item.disappear.filter(|_| item.place.get().is_some() && item.widget.is_mapped());
        let Some((motion, time)) = leaves else {
            return item.widget.unparent();
        };
        self.imp().leaving.borrow_mut().push(item.clone());
        item.widget.set_can_target(false);
        item.widget.set_can_focus(false);
        let (from, to) = (item.look.get(), item.look.get().hidden(motion));
        let (solid, own, view) = (item.widget.opacity(), item.clone(), self.downgrade());
        tween(self.upcast_ref(), Some(time), move |part| {
            own.look.set(from.towards(to, part));
            own.widget.set_opacity(solid * (1.0 - part));
            own.moved();
            if part >= 1.0
                && let Some(view) = view.upgrade()
            {
                view.imp().leaving.borrow_mut().retain(|item| !Rc::ptr_eq(item, &own));
                if own.widget.parent().is_some() {
                    own.widget.unparent();
                }
            }
        });
    }

    /// Calls `visit` for every child, and for those of an `if` or `for` instead of it.
    fn each_item(&self, visit: &mut dyn FnMut(&Rc<Item>)) {
        for item in &*self.imp().items.borrow() {
            match item.region() {
                Some(region) => region.each_item(visit),
                None => visit(item),
            }
        }
    }

    fn shown(&self) -> Shown {
        let mut items = Vec::new();
        self.each_item(&mut |item| items.push(item.clone()));
        let wishes = items.iter().map(|item| Wish { fills: item.wants_height(), ..item.wish.get() }).collect();
        Shown { items, wishes }
    }

    /// Whether something in it scrolls or grows upwards.
    pub(super) fn fills(&self) -> bool {
        self.look_again();
        if let Some(known) = self.imp().fills.get() {
            return known;
        }
        let grows_up = !matches!(self.arrangement(), Arrangement::Flow(flow) if flow.horizontal);
        let mut fills = false;
        self.each_item(&mut |item| {
            let wish = item.wish.get();
            fills |= item.wants_height() || grows_up && wish.height.is_none() && wish.grow > 0.0;
        });
        self.imp().fills.set(Some(fills));
        fills
    }

    /// Forgets what is not true any more, see `measure`.
    fn look_again(&self) {
        self.measure(gtk4::Orientation::Horizontal, -1);
    }

    pub(super) fn extent(&self, space: Space) -> Extent {
        self.look_again();
        self.extent_now(space)
    }

    fn extent_now(&self, space: Space) -> Extent {
        let known = self.imp().sizes.borrow().iter().find(|(known, _)| *known == space).map(|(_, size)| *size);
        known.unwrap_or_else(|| {
            let size = self.compute(space);
            self.imp().sizes.borrow_mut().push((space, size));
            size
        })
    }

    fn compute(&self, space: Space) -> Extent {
        match self.arrangement() {
            Arrangement::Flow(flow) => flow.size(&self.shown(), space),
            Arrangement::Layers(padding) => {
                // Each layer is asked as if it was alone in a column.
                let alone = Flow { padding, ..Flow::column() };
                let Shown { items, wishes } = self.shown();
                items.into_iter().zip(wishes).fold(Extent::default(), |most, (item, wish)| {
                    let size = alone.size(&Shown { items: vec![item], wishes: vec![wish] }, space);
                    Extent { width: most.width.max(size.width), height: most.height.max(size.height) }
                })
            }
            Arrangement::Region => Extent::default(),
            Arrangement::Picture => {
                let (width, height) = self.imp().paint.borrow().picture_size();
                let shown = match space {
                    Space::Open => width,
                    Space::AtMost(most) => width.min(most),
                    Space::Exactly(exact) => exact,
                };
                Extent { width: shown, height: if width > 0.0 { height * shown / width } else { 0.0 } }
            }
        }
    }

    fn place_children(&self, width: f64, height: f64) {
        let shown = self.shown();
        let places = match self.arrangement() {
            Arrangement::Flow(flow) => flow.place(&shown, Extent { width, height }),
            Arrangement::Layers(Edges { top, bottom, start, end }) => {
                let place = |wish: &Wish| Place {
                    x: start,
                    y: top,
                    width: wish.width.unwrap_or(width - start - end),
                    height: wish.height.unwrap_or(height - top - bottom),
                };
                shown.wishes.iter().map(place).collect()
            }
            // The container around it places them.
            Arrangement::Region | Arrangement::Picture => return,
        };
        self.cover_with_regions(width as i32, height as i32);
        for (item, place) in shown.items.iter().zip(places) {
            self.glide(item, place);
            item.put(place, width);
        }
        self.each_leaving(&mut |item| {
            if let Some(place) = item.place.get() {
                item.put(place, width);
            }
        });
        // A child that has asked for another size while it got its place has marked everything around
        // it as not placed. GTK takes that back for a widget whose turn it is, and these had theirs:
        // without this it would not draw them.
        self.cover_with_regions(width as i32, height as i32);
    }

    /// Lets a child that has got another place move there.
    fn glide(&self, item: &Rc<Item>, place: Place) {
        let before = item.place.get();
        let (Some(time), Some(before)) = (self.imp().glide.get(), before) else { return };
        let (x, y) = item.behind.get();
        let (x, y) = (before.x + x - place.x, before.y + y - place.y);
        if (before.x, before.y) == (place.x, place.y) || !self.is_mapped() {
            return;
        }
        item.behind.set((x, y));
        let own = item.clone();
        tween(self.upcast_ref(), Some(time), move |part| {
            // A newer one has begun when the place is another.
            if own.place.get().is_some_and(|now| (now.x, now.y) == (place.x, place.y)) {
                own.behind.set((x * (1.0 - part), y * (1.0 - part)));
                own.moved();
            }
        });
    }

    fn each_leaving(&self, visit: &mut dyn FnMut(&Rc<Item>)) {
        self.imp().leaving.borrow().iter().for_each(&mut *visit);
        for item in &*self.imp().items.borrow() {
            if let Some(region) = item.region() {
                region.each_leaving(visit);
            }
        }
    }

    /// Makes the bodies of `if` and `for` as large as the box, so that places in them are places
    /// in the box.
    fn cover_with_regions(&self, width: i32, height: i32) {
        for item in &*self.imp().items.borrow() {
            if let Some(region) = item.region() {
                region.measure(gtk4::Orientation::Horizontal, -1);
                region.allocate(width, height, -1, None);
                region.cover_with_regions(width, height);
            }
        }
    }

    /// How long children glide to a new place.
    pub(super) fn glide_for(&self, time: Option<f64>) {
        self.imp().glide.set(time);
    }

    pub(super) fn paint<T>(&self, read: impl FnOnce(&Paint) -> T) -> T {
        read(&self.imp().paint.borrow())
    }

    /// Changes how it is painted.
    pub(super) fn repaint(&self, change: impl FnOnce(&mut Paint)) {
        change(&mut self.imp().paint.borrow_mut());
        self.queue_draw();
    }

    /// Shows a picture, or none.
    pub(super) fn show_picture(&self, picture: Option<gdk::Texture>) {
        let before = self.imp().paint.borrow().picture_size();
        self.repaint(|paint| paint.picture = picture);
        if self.imp().paint.borrow().picture_size() != before {
            self.queue_resize();
        }
    }

    /// Says that it wants the pointer, also where it is empty.
    pub(super) fn feel(&self) {
        self.imp().feels.set(true);
    }

    pub(super) fn press(&self, pressed: bool) {
        if self.imp().pressed.replace(pressed) != pressed {
            self.queue_draw();
        }
    }
}
