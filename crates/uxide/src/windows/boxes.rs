//! The panel behind every container. It places its children by the rules in `layout.rs`, as on
//! iOS, and has what a container can have: a background, round corners, lines and a shadow.

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::{Rc, Weak};

use windows_core::{Interface, implement_decl};
use windows_numerics::{Vector2, Vector3};

use super::bindings::{
    AutomationPeer, Border, Brush, CompositeTransform, CompositionObject, CornerRadius, ElementCompositionPreview,
    FrameworkElement, ICompositor7, IFrameworkElementOverrides, IFrameworkElementOverrides_Impl, IUIElementCollection,
    IUIElementOverrides, IUIElementOverrides_Impl, Panel, PlaneProjection, Point, Rect, RectangleClip, Size,
    ThemeShadow, Thickness, UIElement, Visibility,
};
use super::here::Here;
use super::motion::{Look, tween};
use super::peers::{self, Class, element_as_usual, extend};
use super::{base, did, look};
use crate::layout::{self, Extent, Flow, Place, Space, Wish};
use crate::reactive::effect;
use crate::view::{Appear, Color, Edges, Frame};

/// How a container arranges its children.
#[derive(Clone, Copy)]
pub(crate) enum Arrangement {
    Flow(Flow),
    /// Beside each other with this gap, all as wide as the widest wants to be.
    Even(f64),
    /// On top of each other, with a space around them.
    Layers(Edges),
    /// A picture, which has a size of its own.
    Picture,
    /// One in the middle of the window, as high as it needs to be: a sheet.
    Sheet,
}

/// The body of an `if`, `for` or `match`: its views belong to the container around it.
#[derive(Default)]
pub(crate) struct Region {
    items: RefCell<Vec<Rc<Item>>>,
    host: RefCell<Weak<BoxState>>,
}

/// What the code of an element makes.
#[derive(Clone)]
pub(crate) enum Built {
    View(UIElement),
    /// Something to type in.
    Field(UIElement),
    Box(BoxView),
    /// Something that scrolls, and what is in it.
    Scroll(UIElement, BoxView),
    /// Something that takes the place it gets. It must not be asked how large it would like to be: a
    /// list would make all of its rows for the answer.
    Rows(UIElement),
    Region(Rc<Region>),
}

impl From<BoxView> for Built {
    fn from(view: BoxView) -> Self {
        Built::Box(view)
    }
}

impl From<Rc<Region>> for Built {
    fn from(region: Rc<Region>) -> Self {
        Built::Region(region)
    }
}

/// A view of WinUI as what an element becomes.
pub(crate) fn view(native: &impl Interface) -> Built {
    Built::View(base(native))
}

/// An element on screen, with what it asks of the container around it.
pub(crate) struct Item {
    pub built: Built,
    pub wish: Cell<Wish>,
    /// Whether it takes the height that is left, whatever is in it.
    pub fills: bool,
    /// Whether it takes no space and is not seen.
    hidden: Cell<bool>,
    /// How it is moved and turned.
    pub look: Cell<Look>,
    opacity: Cell<f64>,
    disappear: Option<(Appear, f64)>,
    /// Where it was placed last.
    place: Cell<Option<Place>>,
    /// How far it still is from its place, while it glides there.
    behind: Cell<(f64, f64)>,
    transform: OnceCell<CompositeTransform>,
    projection: OnceCell<PlaneProjection>,
    /// The space it was measured with last, and what WinUI answered.
    measured: Cell<Option<(Size, Size)>>,
    /// How large it is with that much width, until something in it changes.
    answers: RefCell<Vec<(Space, Extent)>>,
    /// Cuts it off at the round corners of its container.
    clip: OnceCell<RectangleClip>,
}

impl Item {
    pub fn new(built: Built, wish: Wish, fills: bool, frame: Option<&Frame>) -> Rc<Item> {
        let disappear = frame.and_then(|frame| {
            let time = frame.animate.unwrap_or(super::motion::APPEAR_TIME);
            frame.disappear.map(|motion| (motion, time))
        });
        Rc::new(Item {
            built,
            wish: Cell::new(wish),
            fills,
            hidden: Cell::new(false),
            look: Cell::new(Look::default()),
            opacity: Cell::new(1.0),
            disappear,
            place: Cell::new(None),
            behind: Cell::new((0.0, 0.0)),
            transform: OnceCell::new(),
            projection: OnceCell::new(),
            measured: Cell::default(),
            answers: RefCell::default(),
            clip: OnceCell::new(),
        })
    }

    /// One that is as large as its container lets it be.
    pub fn plain(built: impl Into<Built>, fills: bool) -> Rc<Item> {
        Item::new(built.into(), Wish::default(), fills, None)
    }

    /// The view, which a region does not have.
    pub fn view(&self) -> Option<UIElement> {
        match &self.built {
            Built::View(view) | Built::Field(view) | Built::Scroll(view, _) | Built::Rows(view) => Some(view.clone()),
            Built::Box(view) => Some(view.element()),
            Built::Region(_) => None,
        }
    }

    /// Shows or hides it. A hidden one stays as it is, but takes no space.
    pub fn show(&self, shows: bool) {
        if self.hidden.replace(!shows) == shows
            && let Some(view) = self.view()
        {
            did(view.SetVisibility(if shows { Visibility::Visible } else { Visibility::Collapsed }));
            self.asks_again();
        }
    }

    /// Whether it wants all the height there is.
    fn wants_height(&self) -> bool {
        let has_filling = || matches!(&self.built, Built::Box(view) if view.0.fills());
        self.wish.get().height.is_none() && (self.fills || has_filling())
    }

    pub fn opacity(&self) -> f64 {
        self.opacity.get()
    }

    pub fn set_opacity(&self, opacity: f64) {
        self.opacity.set(opacity);
        match &self.built {
            Built::Box(view) => view.0.show_opacity(Some(opacity)),
            _ => {
                if let Some(view) = self.view() {
                    did(view.SetOpacity(opacity));
                }
            }
        }
    }

    /// Shows how it is moved now.
    pub fn moved(&self) {
        let Some(view) = self.view() else { return };
        let (look, (x, y)) = (self.look.get(), self.behind.get());
        if self.transform.get().is_none() && (look, (x, y)) == (Look::default(), (0.0, 0.0)) {
            return;
        }
        let transform = self.transform.get_or_init(|| {
            let transform = did(CompositeTransform::new());
            did(view.SetRenderTransformOrigin(Point { x: 0.5, y: 0.5 }));
            did(view.SetRenderTransform(&transform));
            transform
        });
        did(transform.SetTranslateX(look.x + x));
        did(transform.SetTranslateY(look.y + y));
        // Nothing can be drawn at the size 0.
        let scale = if look.scale.abs() < 0.0001 { 0.0001 } else { look.scale };
        did(transform.SetScaleX(scale));
        did(transform.SetScaleY(scale));
        did(transform.SetRotation(look.turn));
        if look.flip != 0.0 || self.projection.get().is_some() {
            let projection = self.projection.get_or_init(|| {
                let projection = did(PlaneProjection::new());
                did(view.SetProjection(&projection));
                projection
            });
            // WinUI turns the other way than CSS and GTK.
            did(projection.SetRotationY(-look.flip));
        }
    }

    /// Shows that it asks for another size.
    pub fn asks_again(&self) {
        self.answers.borrow_mut().clear();
        if let Some(view) = self.view() {
            did(view.InvalidateMeasure());
            if let Some(host) = host_of(&view) {
                host.changed();
            }
        }
    }

    /// How large it is with that much width.
    fn natural_size(&self, space: Space) -> Extent {
        match &self.built {
            Built::Box(view) => view.0.extent(space),
            Built::Scroll(_, content) => content.0.extent(space),
            Built::Region(_) => Extent::default(),
            Built::Rows(_) => match space {
                Space::Open => Extent::default(),
                Space::AtMost(width) | Space::Exactly(width) => Extent { width, height: 0.0 },
            },
            Built::Field(view) | Built::View(view) => self.answer(view, space),
        }
    }

    /// Asks WinUI only once for each width. Every container above asks, each with another width, and
    /// WinUI takes a new measure for a change: it would lay out the window again and again, until it
    /// ends the app with "Layout cycle detected".
    fn answer(&self, view: &UIElement, space: Space) -> Extent {
        /// More widths than the containers above ask for at one size of the window.
        const MOST: usize = 24;
        let known = self.answers.borrow().iter().find(|(known, _)| *known == space).map(|(_, size)| *size);
        if let Some(known) = known {
            return known;
        }
        let is_field = matches!(self.built, Built::Field(_));
        let size = match space {
            // It would be as wide as what is typed in it, and grow with it.
            Space::Open if is_field => self.answer(view, Space::Exactly(USUAL_FIELD)),
            Space::AtMost(width) if is_field => self.answer(view, Space::Exactly(width.min(USUAL_FIELD))),
            Space::Open => self.measure(view, f64::INFINITY, f64::INFINITY),
            Space::AtMost(width) | Space::Exactly(width) => {
                let size = if self.has_room(view, width) {
                    self.answer(view, Space::Open)
                } else {
                    self.measure(view, width, f64::INFINITY)
                };
                Extent { width: if space == Space::Exactly(width) { width } else { size.width.min(width) }, ..size }
            }
        };
        let mut answers = self.answers.borrow_mut();
        if answers.len() >= MOST {
            answers.remove(0);
        }
        answers.push((space, size));
        size
    }

    /// Whether it can be as wide as it wants to be. A field has no such width.
    fn has_room(&self, view: &UIElement, width: f64) -> bool {
        !matches!(self.built, Built::Field(_)) && width >= self.answer(view, Space::Open).width
    }

    /// Asks WinUI. The height is open unless the view fills its place: a field with one height here
    /// and another one there is never done.
    fn measure(&self, view: &UIElement, width: f64, height: f64) -> Extent {
        let space = Size { width: width as f32, height: height as f32 };
        did(view.Measure(space));
        let size = did(view.DesiredSize());
        self.measured.set(Some((space, size)));
        // A part of a point less, and the last word of a text would go to another line.
        Extent { width: f64::from(size.width).ceil(), height: f64::from(size.height).ceil() }
    }

    /// Whether WinUI has another answer than before, such as for a new text. Then none of the known
    /// ones is true any more.
    fn has_changed(&self) -> bool {
        let (Built::View(view) | Built::Field(view), Some((space, before))) = (&self.built, self.measured.get()) else {
            return false;
        };
        // Costs nothing when the view is as it was.
        did(view.Measure(space));
        let size = did(view.DesiredSize());
        if size == before {
            return false;
        }
        self.measured.set(Some((space, size)));
        self.answers.borrow_mut().clear();
        true
    }

    /// Measures it with the size of its place. This happens while the container is measured: after a
    /// measure while things are placed WinUI begins again with the whole window, for every level of
    /// containers, and ends the app when that is too often.
    fn fit(&self, place: Place) {
        let Some(view) = self.view() else { return };
        let (_, _, width, height) = on_points(place);
        match &self.built {
            Built::View(view) | Built::Field(view) => {
                let space = if self.fills {
                    (width, height)
                } else if self.has_room(view, width) {
                    // With no limit WinUI tells when it wants to be wider.
                    (f64::INFINITY, f64::INFINITY)
                } else {
                    (width, f64::INFINITY)
                };
                let last = self.measured.get().map(|(space, _)| space);
                if last != Some(Size { width: space.0 as f32, height: space.1 as f32 }) {
                    self.measure(view, space.0, space.1);
                }
            }
            _ => did(view.Measure(Size { width: width as f32, height: height as f32 })),
        }
    }

    /// Gives the view its place. WinUI mirrors it in a language that runs from right to left.
    fn put(&self, place: Place, around: Extent, corners: (f64, f64)) {
        self.place.set(Some(place));
        let Some(view) = self.view() else { return };
        // Does something only if the container was measured with another size than it has got.
        self.fit(place);
        let (left, top, width, height) = on_points(place);
        did(view.Arrange(rect(left, top, width, height)));
        if corners != (0.0, 0.0) || self.clip.get().is_some() {
            self.cut(&view, (left, top), around, corners);
        }
    }

    /// The outline of the container, seen from the view.
    fn cut(&self, view: &UIElement, (left, top): (f64, f64), around: Extent, corners: (f64, f64)) {
        let clip = self.clip.get_or_init(|| {
            let visual = did(ElementCompositionPreview::GetElementVisual(view));
            let clip =
                did(base::<ICompositor7>(&did(base::<CompositionObject>(&visual).Compositor())).CreateRectangleClip());
            did(visual.SetClip(&clip));
            clip
        });
        did(clip.SetLeft(-left as f32));
        did(clip.SetTop(-top as f32));
        did(clip.SetRight((around.width - left) as f32));
        did(clip.SetBottom((around.height - top) as f32));
        let (above, below) = rounded(corners, around);
        let corner = |radius: f64| Vector2 { x: radius as f32, y: radius as f32 };
        did(clip.SetTopLeftRadius(corner(above)));
        did(clip.SetTopRightRadius(corner(above)));
        did(clip.SetBottomLeftRadius(corner(below)));
        did(clip.SetBottomRightRadius(corner(below)));
    }
}

/// How wide a field is where nothing says it.
const USUAL_FIELD: f64 = 170.0;

/// The left and the upper edge, the width and the height in whole points.
fn on_points(place: Place) -> (f64, f64, f64, f64) {
    let (left, top) = (place.x.round(), place.y.round());
    let right = (place.x + place.width).round();
    let bottom = (place.y + place.height).round();
    (left, top, (right - left).max(0.0), (bottom - top).max(0.0))
}

fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
    Rect { x: x as f32, y: y as f32, width: width as f32, height: height as f32 }
}

/// The place of a sheet in the window.
fn sheet(item: &Item, around: Extent) -> Place {
    /// The widest it gets, in points, and the space it leaves around it.
    const WIDEST: f64 = 560.0;
    const SPACE: f64 = 24.0;
    let width = (around.width - 2.0 * SPACE).clamp(0.0, WIDEST);
    let most = (around.height - 2.0 * SPACE).max(0.0);
    let height = if item.wants_height() { most } else { item.natural_size(Space::Exactly(width)).height.min(most) };
    Place { x: (around.width - width) / 2.0, y: (around.height - height) / 2.0, width, height }
}

/// A radius is at most half of the shorter side.
fn rounded((above, below): (f64, f64), size: Extent) -> (f64, f64) {
    let most = (size.width.min(size.height) / 2.0).max(0.0);
    (above.min(most), below.min(most))
}

pub(crate) struct BoxState {
    arrangement: Arrangement,
    /// The panel, without a count of its own: the panel owns this. See `panel`.
    panel: Cell<*mut std::ffi::c_void>,
    host: RefCell<Weak<BoxState>>,
    items: RefCell<Vec<Rc<Item>>>,
    /// Out of the layout, on their way to disappear.
    leaving: RefCell<Vec<Rc<Item>>>,
    /// Under the children, and over them.
    ground: OnceCell<Border>,
    cover: OnceCell<Border>,
    corners: Cell<(f64, f64)>,
    /// What was measured since something in it has changed.
    sizes: RefCell<Vec<(Space, Extent)>>,
    fills: Cell<Option<bool>>,
    /// How long children glide to a new place, in milliseconds.
    glide: Cell<Option<f64>>,
    /// The size of the picture in points; nothing has none.
    picture: Cell<(f64, f64)>,
    /// The size it was given last.
    arranged: Cell<Extent>,
    opacity: Cell<f64>,
    pressed: Cell<bool>,
    /// What a screen reader says of one that can be selected.
    pub(super) selected: Cell<Option<bool>>,
}

struct BoxPanel {
    state: Here<Rc<BoxState>>,
    class: Here<Class>,
}

implement_decl! {
    #[compose]
    impl BoxPanel as BoxPanel_Impl: [IFrameworkElementOverrides, IUIElementOverrides]
}

impl IFrameworkElementOverrides_Impl for BoxPanel_Impl {
    fn MeasureOverride(&self, available: &Size) -> windows_core::Result<Size> {
        let state = &*self.state;
        state.forget();
        let mut has_changed = false;
        each_item(&state.items, &mut |item| has_changed |= item.has_changed());
        if has_changed && let Some(host) = state.host.borrow().upgrade() {
            // WinUI tells whoever is around it only when the size with this much width is another.
            host.changed();
        }
        let space = if available.width.is_finite() { Space::AtMost(available.width.into()) } else { Space::Open };
        let size = state.extent(space);
        let (width, height): (f64, f64) = (available.width.into(), available.height.into());
        // Its container measures it with the size it will have. A control of WinUI around it leaves
        // that open, and is likely to give the size of the last time: with another one here and there
        // the two would never agree.
        let last = state.arranged.get();
        state.fit_children(Extent {
            width: if width.is_finite() { width } else { size.width.max(last.width) },
            height: if height.is_finite() { height } else { size.height.max(last.height) },
        });
        Ok(Size { width: size.width as f32, height: (size.height as f32).min(available.height) })
    }

    fn ArrangeOverride(&self, size: &Size) -> windows_core::Result<Size> {
        self.state.place_children(Extent { width: size.width.into(), height: size.height.into() });
        Ok(*size)
    }

    fn OnApplyTemplate(&self) -> windows_core::Result<()> {
        Ok(())
    }

    fn GoToElementStateCore(&self, _: &windows_core::HSTRING, _: bool) -> windows_core::Result<bool> {
        Ok(false)
    }
}

impl IUIElementOverrides_Impl for BoxPanel_Impl {
    fn OnCreateAutomationPeer(&self) -> windows_core::Result<AutomationPeer> {
        let own = self.state.view().and_then(|panel| peers::peer_of(&Rc::downgrade(&self.state), &panel));
        own.unwrap_or_else(|| self.class.get::<IUIElementOverrides>()?.OnCreateAutomationPeer())
    }

    element_as_usual!();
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
        self.items[child].natural_size(space)
    }
}

/// The panel and what Uxide knows about it.
#[derive(Clone)]
pub(crate) struct BoxView(pub(super) Rc<BoxState>, Panel);

/// One that does not keep it alive, for its own handlers.
#[derive(Clone)]
pub(crate) struct WeakBox(Weak<BoxState>);

impl WeakBox {
    pub fn upgrade(&self) -> Option<BoxView> {
        let state = self.0.upgrade()?;
        let panel = state.panel()?;
        Some(BoxView(state, panel))
    }
}

thread_local! {
    /// The state of every panel that is there, by its address.
    static BOXES: RefCell<std::collections::HashMap<usize, Weak<BoxState>>> = RefCell::default();
}

/// The container that places a view.
pub(super) fn host_of(view: &UIElement) -> Option<Rc<BoxState>> {
    let parent = view.cast::<FrameworkElement>().ok()?.Parent().ok()?;
    let panel: Panel = parent.cast().ok()?;
    BOXES.with_borrow(|all| all.get(&(panel.as_raw() as usize)).and_then(Weak::upgrade))
}

impl Drop for BoxPanel {
    fn drop(&mut self) {
        let address = self.state.panel.replace(std::ptr::null_mut());
        let _ = BOXES.try_with(|all| all.borrow_mut().remove(&(address as usize)));
    }
}

/// Calls `visit` for every child, and for those of an `if` or `for` instead of it.
fn each_item(items: &RefCell<Vec<Rc<Item>>>, visit: &mut dyn FnMut(&Rc<Item>)) {
    for item in &*items.borrow() {
        match &item.built {
            Built::Region(region) => each_item(&region.items, visit),
            _ => visit(item),
        }
    }
}

/// Makes `host` the container of everything in there.
fn adopt(items: &[Rc<Item>], host: &Weak<BoxState>) {
    for item in items {
        match &item.built {
            Built::Region(region) => {
                region.host.replace(host.clone());
                adopt(&region.items.borrow(), host);
            }
            Built::Box(view) => {
                view.0.host.replace(host.clone());
            }
            Built::Scroll(_, content) => {
                content.0.host.replace(host.clone());
            }
            Built::View(_) | Built::Field(_) | Built::Rows(_) => {}
        }
    }
}

/// Puts an item into a list, at the end or at a position. One that is there already moves.
fn put_into(items: &RefCell<Vec<Rc<Item>>>, item: Rc<Item>, position: Option<usize>) {
    let mut items = items.borrow_mut();
    items.retain(|known| !Rc::ptr_eq(known, &item));
    let position = position.unwrap_or(items.len()).min(items.len());
    items.insert(position, item);
}

impl Region {
    pub fn insert(&self, item: Rc<Item>, position: Option<usize>) {
        adopt(std::slice::from_ref(&item), &self.host.borrow());
        put_into(&self.items, item, position);
    }

    pub fn items(&self) -> Vec<Rc<Item>> {
        self.items.borrow().clone()
    }

    /// Takes a child away, with the motion it has for that.
    pub fn take_away(&self, item: &Rc<Item>) {
        self.items.borrow_mut().retain(|known| !Rc::ptr_eq(known, item));
        if let Some(host) = self.host.borrow().upgrade() {
            host.leave(item);
        }
    }

    /// Shows what has been inserted and taken away.
    pub fn show(&self) {
        if let Some(host) = self.host.borrow().upgrade() {
            host.show_children();
        }
    }
}

impl BoxView {
    pub fn new(arrangement: Arrangement) -> BoxView {
        let state = Rc::new(BoxState {
            arrangement,
            panel: Cell::new(std::ptr::null_mut()),
            host: RefCell::default(),
            items: RefCell::default(),
            leaving: RefCell::default(),
            ground: OnceCell::new(),
            cover: OnceCell::new(),
            corners: Cell::default(),
            sizes: RefCell::default(),
            fills: Cell::default(),
            glide: Cell::default(),
            picture: Cell::default(),
            arranged: Cell::default(),
            opacity: Cell::new(1.0),
            pressed: Cell::default(),
            selected: Cell::default(),
        });
        let class = Class::default();
        let own = BoxPanel { state: Here::new(state.clone()), class: Here::new(class.clone()) };
        let panel = did(extend::<IUIElementOverrides, _, _>(&class, own, |own| Panel::compose(own)));
        state.panel.set(panel.as_raw());
        BOXES.with_borrow_mut(|all| all.insert(panel.as_raw() as usize, Rc::downgrade(&state)));
        BoxView(state, panel)
    }

    pub fn column() -> BoxView {
        BoxView::new(Arrangement::Flow(Flow::column()))
    }

    pub fn layers() -> BoxView {
        BoxView::new(Arrangement::Layers(Edges::default()))
    }

    pub fn panel(&self) -> &Panel {
        &self.1
    }

    pub fn element(&self) -> UIElement {
        base(&self.1)
    }

    pub fn downgrade(&self) -> WeakBox {
        WeakBox(Rc::downgrade(&self.0))
    }

    pub fn insert(&self, item: Rc<Item>) {
        self.insert_all(vec![item]);
    }

    /// Puts one between the others.
    pub fn insert_at(&self, item: Rc<Item>, position: usize) {
        adopt(std::slice::from_ref(&item), &Rc::downgrade(&self.0));
        put_into(&self.0.items, item, Some(position));
        self.0.show_children();
    }

    pub fn items(&self) -> Vec<Rc<Item>> {
        self.0.items.borrow().clone()
    }

    pub fn insert_all(&self, items: Vec<Rc<Item>>) {
        adopt(&items, &Rc::downgrade(&self.0));
        self.0.items.borrow_mut().extend(items);
        self.0.show_children();
    }

    pub fn take_away(&self, item: &Rc<Item>) {
        self.0.items.borrow_mut().retain(|known| !Rc::ptr_eq(known, item));
        self.0.leave(item);
        self.0.show_children();
    }

    pub fn glide_for(&self, time: Option<f64>) {
        self.0.glide.set(time);
    }

    /// The view that paints the background.
    pub fn ground(&self) -> &Border {
        self.0.ground.get_or_init(|| {
            let ground = did(Border::new());
            did(did(self.1.Children()).InsertAt(0, &base::<UIElement>(&ground)));
            self.0.round(&ground, Extent::default());
            ground
        })
    }

    /// The view over the children, for lines and for what the pointer does.
    pub fn cover(&self) -> &Border {
        self.0.cover.get_or_init(|| {
            let cover = did(Border::new());
            did(base::<UIElement>(&cover).SetIsHitTestVisible(false));
            did(did(self.1.Children()).Append(&base::<UIElement>(&cover)));
            cover
        })
    }

    pub fn set_corners(&self, corners: (f64, f64)) {
        self.0.corners.set(corners);
        did(self.element().InvalidateArrange());
    }

    pub fn set_ground(&self, brush: &impl Interface) {
        did(self.ground().SetBackground(&base::<Brush>(brush)));
    }

    pub fn set_borders(&self, Edges { top, bottom, start, end }: Edges) {
        did(self.cover().SetBorderThickness(Thickness { left: start, top, right: end, bottom }));
    }

    /// A line at the lower edge that begins this far from the start.
    pub fn line_below(&self, from: f64) {
        let cover = self.cover().clone();
        did(base::<FrameworkElement>(&cover).SetMargin(Thickness { left: from, ..Thickness::default() }));
        self.set_borders(Edges { bottom: 1.0, ..Edges::default() });
        effect(move || did(cover.SetBorderBrush(&look::brush(Color::Separator))));
    }

    /// The shadow of WinUI, which grows with the height over what is behind it.
    pub fn set_shadow(&self, size: f64) {
        let ground: UIElement = base(self.ground());
        did(ground.SetShadow(&did(ThemeShadow::new())));
        did(ground.SetTranslation(Vector3 { x: 0.0, y: 0.0, z: (size * 2.0) as f32 }));
    }

    pub fn set_picture(&self, size: (f64, f64)) {
        if self.0.picture.replace(size) != size {
            self.0.changed();
        }
    }

    /// Says that it wants the pointer, also where it is empty.
    pub fn feel(&self) {
        did(self.1.SetBackground(&look::nothing()));
    }

    pub fn press(&self, pressed: bool) {
        self.0.pressed.set(pressed);
        self.0.show_opacity(None);
    }
}

impl BoxState {
    /// The panel, unless it is about to end.
    fn panel(&self) -> Option<Panel> {
        let raw = self.panel.get();
        // SAFETY: the panel owns this state and is freed together with it. Whoever else has the
        // state for longer than a call, a `BoxView`, has counted the panel too, so it is still
        // there. It takes the address back when it ends. `from_raw_borrowed` only borrows it to count it once more.
        unsafe { Panel::from_raw_borrowed(&raw) }.cloned()
    }

    pub(super) fn view(&self) -> Option<UIElement> {
        self.panel().map(|panel| base(&panel))
    }

    fn show_opacity(&self, opacity: Option<f64>) {
        let opacity = opacity.unwrap_or(self.opacity.get());
        self.opacity.set(opacity);
        if let Some(panel) = self.panel() {
            let part = if self.pressed.get() { 0.6 } else { 1.0 };
            did(base::<UIElement>(&panel).SetOpacity(opacity * part));
        }
    }

    /// Forgets what is not true any more.
    fn forget(&self) {
        self.sizes.borrow_mut().clear();
        self.fills.set(None);
    }

    /// Something in it wants another size or another place.
    pub(super) fn changed(&self) {
        self.forget();
        if let Some(panel) = self.panel() {
            did(base::<UIElement>(&panel).InvalidateMeasure());
        }
        // One around it has asked for the sizes too.
        if let Some(host) = self.host.borrow().upgrade() {
            host.changed();
        }
    }

    /// Makes the children of the panel what the items are, in the same order.
    fn show_children(&self) {
        let Some(panel) = self.panel() else { return };
        let mut wanted: Vec<UIElement> = self.ground.get().map(base).into_iter().collect();
        each_item(&self.items, &mut |item| wanted.extend(item.view()));
        wanted.extend(self.leaving.borrow().iter().filter_map(|item| item.view()));
        wanted.extend(self.cover.get().map(base::<UIElement>));
        let children = did(panel.Children());
        for (at, view) in (0..).zip(&wanted) {
            let count = did(children.Size());
            if at < count && did(children.GetAt(at)) == *view {
                continue;
            }
            let mut known = 0;
            if at < count && did(children.IndexOf(view, &mut known)) {
                did(base::<IUIElementCollection>(&children).Move(known, at));
            } else {
                did(children.InsertAt(at, view));
            }
        }
        for at in (wanted.len() as u32..did(children.Size())).rev() {
            did(children.RemoveAt(at));
        }
        self.changed();
    }

    /// Lets a child that was taken away disappear.
    fn leave(self: &Rc<Self>, item: &Rc<Item>) {
        let is_shown = || item.view().and_then(|view| view.cast::<FrameworkElement>().ok()?.IsLoaded().ok());
        let leaves = item.disappear.filter(|_| item.place.get().is_some() && is_shown() == Some(true));
        let (Some((motion, time)), Some(view)) = (leaves, item.view()) else { return };
        self.leaving.borrow_mut().push(item.clone());
        did(view.SetIsHitTestVisible(false));
        let (from, to) = (item.look.get(), item.look.get().hidden(motion));
        let (solid, own, host) = (item.opacity(), item.clone(), Rc::downgrade(self));
        tween(&view, Some(time), move |part| {
            own.look.set(from.towards(to, part));
            own.set_opacity(solid * (1.0 - part));
            own.moved();
            if part >= 1.0
                && let Some(host) = host.upgrade()
            {
                host.leaving.borrow_mut().retain(|item| !Rc::ptr_eq(item, &own));
                host.show_children();
            }
        });
    }

    fn shown(&self) -> Shown {
        let mut items = Vec::new();
        each_item(&self.items, &mut |item| items.extend((!item.hidden.get()).then(|| item.clone())));
        let wishes = items.iter().map(|item| Wish { fills: item.wants_height(), ..item.wish.get() }).collect();
        Shown { items, wishes }
    }

    /// Whether something in it scrolls or grows upwards.
    pub(super) fn fills(&self) -> bool {
        if let Some(known) = self.fills.get() {
            return known;
        }
        if matches!(self.arrangement, Arrangement::Picture) {
            return false;
        }
        let grows_up = !matches!(self.arrangement, Arrangement::Flow(flow) if flow.horizontal);
        let mut fills = false;
        each_item(&self.items, &mut |item| {
            let wish = item.wish.get();
            fills |=
                !item.hidden.get() && (item.wants_height() || grows_up && wish.height.is_none() && wish.grow > 0.0);
        });
        self.fills.set(Some(fills));
        fills
    }

    pub(super) fn extent(&self, space: Space) -> Extent {
        let known = self.sizes.borrow().iter().find(|(known, _)| *known == space).map(|(_, size)| *size);
        known.unwrap_or_else(|| {
            let size = self.compute(space);
            self.sizes.borrow_mut().push((space, size));
            size
        })
    }

    fn compute(&self, space: Space) -> Extent {
        match self.arrangement {
            Arrangement::Flow(flow) => flow.size(&self.shown(), space),
            Arrangement::Sheet => Extent::default(),
            Arrangement::Even(gap) => {
                let items = self.shown().items;
                let gaps = gap * items.len().saturating_sub(1) as f64;
                let widest = items.iter().map(|item| item.natural_size(Space::Open).width).fold(0.0, f64::max);
                let wanted = widest * items.len() as f64 + gaps;
                let width = match space {
                    Space::Open => wanted,
                    Space::AtMost(most) => wanted.min(most),
                    Space::Exactly(exact) => exact,
                };
                let each = Space::Exactly((width - gaps).max(0.0) / items.len().max(1) as f64);
                let height = items.iter().map(|item| item.natural_size(each).height).fold(0.0, f64::max);
                Extent { width, height }
            }
            Arrangement::Layers(padding) => {
                // Each layer is asked as if it was alone in a column.
                let alone = Flow { padding, ..Flow::column() };
                let Shown { items, wishes } = self.shown();
                items.into_iter().zip(wishes).fold(Extent::default(), |most, (item, wish)| {
                    let size = alone.size(&Shown { items: vec![item], wishes: vec![wish] }, space);
                    Extent { width: most.width.max(size.width), height: most.height.max(size.height) }
                })
            }
            Arrangement::Picture => {
                let (width, height) = self.picture.get();
                let shown = match space {
                    Space::Open => width,
                    Space::AtMost(most) => width.min(most),
                    Space::Exactly(exact) => exact,
                };
                Extent { width: shown, height: if width > 0.0 { height * shown / width } else { 0.0 } }
            }
        }
    }

    fn round(&self, view: &Border, size: Extent) {
        let (above, below) = rounded(self.corners.get(), size);
        did(view.SetCornerRadius(CornerRadius {
            top_left: above,
            top_right: above,
            bottom_right: below,
            bottom_left: below,
        }));
    }

    /// The children, each with its place in a container of this size.
    fn places(&self, size: Extent) -> Vec<(Rc<Item>, Place)> {
        let shown = self.shown();
        let places: Vec<Place> = match self.arrangement {
            Arrangement::Flow(flow) => flow.place(&shown, size),
            Arrangement::Even(gap) => {
                let count = shown.items.len() as f64;
                let width = ((size.width - gap * (count - 1.0)) / count).max(0.0);
                let place = |item| Place { x: (width + gap) * item as f64, y: 0.0, width, height: size.height };
                (0..shown.items.len()).map(place).collect()
            }
            Arrangement::Layers(Edges { top, bottom, start, end }) => {
                let place = |wish: &Wish| Place {
                    x: start,
                    y: top,
                    width: wish.width.unwrap_or(size.width - start - end),
                    height: wish.height.unwrap_or(size.height - top - bottom),
                };
                shown.wishes.iter().map(place).collect()
            }
            Arrangement::Picture => vec![Place { x: 0.0, y: 0.0, width: size.width, height: size.height }],
            Arrangement::Sheet => shown.items.iter().map(|item| sheet(item, size)).collect(),
        };
        shown.items.into_iter().zip(places).collect()
    }

    fn fit_children(&self, size: Extent) {
        for view in [self.ground.get(), self.cover.get()].into_iter().flatten() {
            did(base::<UIElement>(view).Measure(Size { width: size.width as f32, height: size.height as f32 }));
        }
        for (item, place) in self.places(size) {
            item.fit(place);
        }
    }

    fn place_children(&self, size: Extent) {
        self.arranged.set(size);
        for view in [self.ground.get(), self.cover.get()].into_iter().flatten() {
            self.round(view, size);
            let view: UIElement = base(view);
            did(view.Measure(Size { width: size.width as f32, height: size.height as f32 }));
            did(view.Arrange(rect(0.0, 0.0, size.width, size.height)));
        }
        for (item, place) in self.places(size) {
            self.glide(&item, place);
            item.put(place, size, self.corners.get());
        }
        for item in &*self.leaving.borrow() {
            if let Some(place) = item.place.get() {
                item.put(place, size, self.corners.get());
            }
        }
    }

    /// Lets a child that has got another place move there.
    fn glide(&self, item: &Rc<Item>, place: Place) {
        let (Some(time), Some(before)) = (self.glide.get(), item.place.get()) else { return };
        let (x, y) = item.behind.get();
        let (x, y) = (before.x + x - place.x, before.y + y - place.y);
        let Some(view) = item.view().filter(|_| (before.x, before.y) != (place.x, place.y)) else { return };
        item.behind.set((x, y));
        let own = item.clone();
        tween(&view, Some(time), move |part| {
            // A newer one has begun when the place is another.
            if own.place.get().is_none_or(|now| (now.x, now.y) == (place.x, place.y)) || part == 0.0 {
                own.behind.set((x * (1.0 - part), y * (1.0 - part)));
                own.moved();
            }
        });
        item.moved();
    }
}
