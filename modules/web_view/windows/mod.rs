//! A page of WebView2 in a window of its own, which lies above the place of the element. So nothing
//! of the app can be drawn over it, and it hides while something else is there.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ptr::null_mut;
use std::rc::{Rc, Weak};

use serde_json::{Value, json};
use windows_core::{Interface, PCWSTR, w};

use crate::module::{ElementRef, Reply};
use crate::platform::{guard, platform};
use crate::reactive::{effect, on_cleanup};
use crate::windows::bindings::{
    ClientToScreen, CreateWindowExW, DefWindowProcW, DependencyObject, DestroyWindow, FindNextElementOptions,
    FocusManager, FocusNavigationDirection, FrameworkElement, GetFocus, GetModuleHandleW, Grid, HWND, POINT, Panel,
    Point, RECT, Rect, RegisterClassW, SW_HIDE, SWP_NOACTIVATE, SWP_SHOWWINDOW, ScrollViewer, SetFocus, SetWindowPos,
    ShowWindow, UIElement, VisualTreeHelper, WNDCLASSW, WS_CHILD, WS_CLIPCHILDREN, WS_CLIPSIBLINGS,
};
use crate::windows::{base, did, host_window, keep, look, window_handle};

mod engine;

use engine::{Event, Web};

/// What a page gets, so that it is the same as on the other platforms.
const BRIDGE: &str = "window.uxide = { post(text) { chrome.webview.postMessage(String(text)); } };";

pub(super) type Tell = Rc<dyn Fn(Value)>;

/// Where a page is, in dots of the screen. Two of these are the same only if nothing has moved.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Place {
    all: (i32, i32, i32, i32),
    /// What of it can be seen: the rest is behind the end of something that scrolls.
    seen: (i32, i32, i32, i32),
    window: (i32, i32),
}

type Work = Box<dyn FnOnce(&Web)>;

struct Page {
    /// The window around the one of the page. It cuts off what cannot be seen.
    window: HWND,
    element: UIElement,
    web: RefCell<Option<Web>>,
    /// What came before the page was there.
    waiting: RefCell<Vec<Work>>,
    /// The answer to the question that is being asked.
    goes: Cell<bool>,
    /// Whether the app itself has just sent it somewhere.
    is_sent: Cell<bool>,
    place: Cell<Option<Place>>,
    /// Who had the focus before the page.
    before: Cell<HWND>,
}

thread_local! {
    static PAGES: RefCell<HashMap<u64, Rc<Page>>> = RefCell::default();
}

/// Works with the page of an element while it is on the screen.
fn with(element: ElementRef, work: impl FnOnce(&Web) + 'static) {
    if let Some(page) = PAGES.with_borrow(|pages| pages.get(&element.id()).cloned()) {
        page.with(work);
    }
}

pub(super) fn run(element: ElementRef, script: String, reply: Reply<()>) {
    with(element, move |web| web.run(&script));
    reply(());
}

pub(super) fn post(element: ElementRef, text: String, reply: Reply<()>) {
    let text = Value::String(text);
    run(element, format!("dispatchEvent(new CustomEvent('uxide', {{ detail: {text} }}))"), reply);
}

pub(super) fn back(element: ElementRef, reply: Reply<()>) {
    with(element, Web::back);
    reply(());
}

pub(super) fn reload(element: ElementRef, reply: Reply<()>) {
    with(element, Web::reload);
    reply(());
}

pub(super) fn decide(element: ElementRef, _id: u32, go: bool, reply: Reply<()>) {
    // The page waits for it in `hear`.
    if let Some(page) = PAGES.with_borrow(|pages| pages.get(&element.id()).cloned()) {
        page.goes.set(go);
    }
    reply(());
}

/// The view of a `WebView`. `wanted` follows signals.
pub(super) fn page(
    element: ElementRef,
    first: Option<String>,
    (media, asks): (bool, bool),
    wanted: impl Fn() -> (Option<String>, Option<String>) + 'static,
    tell: Tell,
) -> UIElement {
    let holder = did(Grid::new());
    // Something that cannot be seen, but shows whether another element lies above it.
    did(base::<Panel>(&holder).SetBackground(&look::nothing()));
    let view: UIElement = base(&holder);
    did(view.SetIsTabStop(true));
    let page = Rc::new(Page {
        window: make_window(),
        element: view.clone(),
        web: RefCell::default(),
        waiting: RefCell::default(),
        goes: Cell::new(true),
        is_sent: Cell::new(false),
        place: Cell::new(None),
        before: Cell::new(null_mut()),
    });
    PAGES.with_borrow_mut(|pages| pages.insert(element.id(), page.clone()));

    let own = Rc::downgrade(&page);
    let told = tell.clone();
    let hear = move |event| own.upgrade().is_some_and(|page| page.hear(event, asks, &told));
    let own = Rc::downgrade(&page);
    let failed = tell.clone();
    let mut scripts = vec![BRIDGE.to_string()];
    // It would go into the frames of a page too.
    scripts.extend(first.map(|first| format!("if (window === window.top) {first}")));
    engine::open(page.window, scripts, media, hear, move |made| match (own.upgrade(), made) {
        (Some(page), Ok(web)) => page.begin(web),
        // The element is gone already.
        (None, Ok(web)) => web.close(),
        (Some(_), Err(reason)) => failed(json!({ "error": reason })),
        (None, Err(_)) => {}
    });

    let own = crate::windows::Here::new(Rc::downgrade(&page));
    keep(did(view.GotFocus(move |_, _| {
        guard(|| {
            if let Some(page) = own.upgrade() {
                // SAFETY: it only asks which window of this thread has the focus.
                page.before.set(unsafe { GetFocus() });
                page.with(Web::focus);
            }
        });
    })));

    let own = page.clone();
    effect(move || {
        let (source, html) = wanted();
        let (page, tell) = (own.clone(), tell.clone());
        own.with(move |web| {
            page.is_sent.set(true);
            // A page without an address belongs to no website, so it cannot read what others keep.
            let is_sent = match (&html, &source) {
                (Some(html), _) => web.show(html),
                (None, Some(source)) => web.go(source),
                (None, None) => true,
            };
            if !is_sent {
                tell(json!({ "error": format!("{} is no address", source.unwrap_or_default()) }));
            }
        });
    });
    on_cleanup(move || {
        let _ = PAGES.try_with(|pages| {
            let mut pages = pages.borrow_mut();
            if pages.get(&element.id()).is_some_and(|own| Rc::ptr_eq(own, &page)) {
                pages.remove(&element.id());
            }
        });
        page.waiting.take();
        if let Some(web) = page.web.take() {
            web.close();
        }
        // SAFETY: the window was made for this page, and nobody uses it after this.
        let _ = unsafe { DestroyWindow(page.window) };
    });
    view
}

fn make_window() -> HWND {
    let name = w!("uxide-page");
    let none = null_mut();
    let parent = window_handle().unwrap_or(null_mut());
    // SAFETY: the texts end with a zero, and the zeros are the usual choice. A second class with the
    // same name is refused, which is no harm. The window ends with its page.
    unsafe {
        let program = GetModuleHandleW(PCWSTR::null());
        let class = WNDCLASSW {
            lpfnWndProc: Some(DefWindowProcW),
            hInstance: program as _,
            lpszClassName: name,
            ..Default::default()
        };
        RegisterClassW(&class);
        let style = (WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS) as u32;
        CreateWindowExW(0, name, PCWSTR::null(), style, 0, 0, 0, 0, parent, none as _, program as _, none as _)
    }
}

impl Page {
    fn with(&self, work: impl FnOnce(&Web) + 'static) {
        let web = self.web.borrow().clone();
        match web {
            Some(web) => work(&web),
            None => self.waiting.borrow_mut().push(Box::new(work)),
        }
    }

    fn begin(self: &Rc<Self>, web: Web) {
        web.set_visible(false);
        self.web.replace(Some(web.clone()));
        for work in self.waiting.take() {
            work(&web);
        }
        watch(Rc::downgrade(self));
    }

    /// Answers whether the page may go where it wants.
    fn hear(&self, event: Event, asks: bool, tell: &Tell) -> bool {
        let may = |url: &str| {
            self.goes.set(true);
            if asks {
                tell(json!({ "navigate": { "id": 0, "url": url } }));
            }
            self.goes.get()
        };
        match event {
            Event::Goes(url) => return self.is_sent.take() || url.starts_with("about:") || may(&url),
            Event::Opens(url) => {
                if may(&url) {
                    platform().open_url(&url);
                }
            }
            Event::Loaded => tell(json!("load")),
            Event::Failed(reason) => tell(json!({ "error": reason })),
            Event::Said(text) => tell(json!({ "message": text })),
            Event::Leaves { forward } => self.leave(forward),
        }
        true
    }

    /// Gives the focus to the element behind the page, or to the one before it.
    fn leave(&self, forward: bool) {
        let before = self.before.get();
        if before.is_null() {
            return;
        }
        // SAFETY: a window that is gone is refused.
        unsafe { SetFocus(before) };
        let way = if forward { FocusNavigationDirection::Next } else { FocusNavigationDirection::Previous };
        let Some(root) = host_window() else { return };
        // Without another element the focus stays where it is.
        let _ = FindNextElementOptions::new().and_then(|options| {
            options.SetSearchRoot(&base::<DependencyObject>(&root))?;
            FocusManager::TryMoveFocusWithOptions(way, &options)
        });
    }

    /// Where the page is now, or nothing if it is not to be seen.
    fn find(&self) -> Option<Place> {
        let own: FrameworkElement = base(&self.element);
        if !own.IsLoaded().ok()? {
            return None;
        }
        let root = host_window()?;
        let all = bounds(&self.element)?;
        let mut seen = meet(all, bounds(&root)?)?;
        let mut above = VisualTreeHelper::GetParent(&self.element).ok();
        while let Some(view) = above {
            if let Ok(scroll) = view.cast::<ScrollViewer>() {
                seen = meet(seen, bounds(&base(&scroll))?)?;
            }
            above = VisualTreeHelper::GetParent(&view).ok();
        }
        if self.is_covered(seen, &root) {
            return None;
        }
        let scale = root.XamlRoot().and_then(|root| root.RasterizationScale()).ok()?;
        let dots = |place: Rect| {
            let dot = |points: f32| (f64::from(points) * scale).round() as i32;
            let (left, top) = (dot(place.x), dot(place.y));
            (left, top, dot(place.x + place.width) - left, dot(place.y + place.height) - top)
        };
        let mut window = POINT { x: 0, y: 0 };
        // SAFETY: the place for the answer is valid.
        let _ = unsafe { ClientToScreen(window_handle()?, &mut window) };
        Some(Place { all: dots(all), seen: dots(seen), window: (window.x, window.y) })
    }

    /// Whether something of the app lies above: a sheet, a dialog, a menu or another screen.
    fn is_covered(&self, seen: Rect, root: &UIElement) -> bool {
        let popups = root.XamlRoot().and_then(|root| VisualTreeHelper::GetOpenPopupsForXamlRoot(&root));
        let is_below_popup = popups.is_ok_and(|popups| {
            let mut popups = popups.into_iter().filter_map(|popup| bounds(&popup.Child().ok()?));
            popups.any(|popup| meet(seen, popup).is_some())
        });
        is_below_popup
            || [(0.5, 0.5), (0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)].iter().any(|(right, down)| {
                let at = Point { x: seen.x + seen.width * right, y: seen.y + seen.height * down };
                let found = VisualTreeHelper::FindElementsInHostCoordinatesPoint(at, root);
                // The first one is in front of the others.
                found.is_ok_and(|found| found.into_iter().next().is_none_or(|first| first != self.element))
            })
    }

    /// Puts the page where the element is. Answers whether it has moved.
    fn follow(&self) -> bool {
        let Some(web) = self.web.borrow().clone() else { return false };
        let place = self.find();
        let before = self.place.replace(place);
        if before == place {
            return false;
        }
        let Some(Place { all, seen, .. }) = place else {
            web.set_visible(false);
            // SAFETY: the window is there for as long as the page.
            let _ = unsafe { ShowWindow(self.window, SW_HIDE) };
            return true;
        };
        let (left, top) = (all.0 - seen.0, all.1 - seen.1);
        web.place(RECT { left, top, right: left + all.2, bottom: top + all.3 });
        // SAFETY: the same. Null stands for the place in front of its siblings.
        let _ = unsafe {
            let how = (SWP_NOACTIVATE | SWP_SHOWWINDOW) as u32;
            SetWindowPos(self.window, null_mut(), seen.0, seen.1, seen.2, seen.3, how)
        };
        if before.is_none() {
            web.set_visible(true);
        }
        web.has_moved();
        true
    }
}

/// Looks where the element is: in every frame while it moves, and else now and then.
fn watch(page: Weak<Page>) {
    let Some(own) = page.upgrade() else { return };
    let mut has_moved = false;
    guard(|| has_moved = own.follow());
    if has_moved {
        platform().frame(Box::new(move |_| watch(page)));
    } else {
        platform().timeout(50, Box::new(move || watch(page)));
    }
}

/// Where a view is in the window, in points.
fn bounds(view: &UIElement) -> Option<Rect> {
    let own: FrameworkElement = view.cast().ok()?;
    let all = Rect { x: 0.0, y: 0.0, width: own.ActualWidth().ok()? as f32, height: own.ActualHeight().ok()? as f32 };
    let place = view.TransformToVisual(None::<&UIElement>).and_then(|way| way.TransformBounds(all)).ok()?;
    (place.width > 0.0 && place.height > 0.0).then_some(place)
}

/// What two places have in common.
fn meet(one: Rect, two: Rect) -> Option<Rect> {
    let (x, y) = (one.x.max(two.x), one.y.max(two.y));
    let right = (one.x + one.width).min(two.x + two.width);
    let bottom = (one.y + one.height).min(two.y + two.height);
    (right > x && bottom > y).then_some(Rect { x, y, width: right - x, height: bottom - y })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn of_a_page_that_is_scrolled_only_the_part_inside_is_seen() {
        let list = Rect { x: 0.0, y: 50.0, width: 300.0, height: 400.0 };
        let page = Rect { x: 20.0, y: -100.0, width: 400.0, height: 200.0 };
        assert_eq!(meet(page, list), Some(Rect { x: 20.0, y: 50.0, width: 280.0, height: 50.0 }));
        assert_eq!(meet(Rect { y: -200.0, ..page }, list), None);
    }
}
