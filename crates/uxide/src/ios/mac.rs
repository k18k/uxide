//! What an app does differently on a Mac, where `ios.rs` runs with Mac Catalyst: it has a window
//! that people name, resize and close, and a pointer.
//!
//! UIKit leaves some of this to AppKit, which every Catalyst app has in its process. The bindings
//! for UIKit do not know AppKit, so its classes are called by their names here. All of it is public.

use std::cell::{Cell, OnceCell, RefCell};
use std::ffi::CStr;
use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, Imp, Sel};
use objc2::{MainThreadMarker, class, msg_send, sel};
use objc2_core_foundation::CGSize;
use objc2_foundation::{NSArray, NSBundle, NSDictionary, NSNotification, NSNotificationCenter, NSNumber, NSString};
use objc2_ui_kit::{UIGestureRecognizerState, UIHoverGestureRecognizer, UIView, UIWindowScene};

use super::{add_gesture, app_window, close_top_sheet, main_thread, text};
use crate::platform::guard;

/// Where AppKit keeps the place and the size of the window until the next start.
const WINDOW_KEY: &str = "uxide.window";

thread_local! {
    /// The window of AppKit around that of UIKit.
    static WINDOW: RefCell<Option<Retained<AnyObject>>> = const { RefCell::new(None) };
    /// Whether everybody has agreed to the end, or the app itself wants it.
    static CLOSES: Cell<bool> = const { Cell::new(false) };
    static SMALLEST: OnceCell<CGSize> = const { OnceCell::new() };
    static TITLE: RefCell<Option<String>> = const { RefCell::new(None) };
}

fn application() -> Retained<AnyObject> {
    // SAFETY: a class method of AppKit without arguments, on the main thread.
    unsafe { msg_send![class!(NSApplication), sharedApplication] }
}

/// Before the first screen: what the system does with a program that does not ask to be spared.
pub(super) fn begin() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let process = objc2_foundation::NSProcessInfo::processInfo();
        // Without this ⌘Q ends the program before `before_close` is asked.
        // SAFETY: methods of NSProcessInfo with these arguments.
        unsafe {
            let () = msg_send![&process, disableSuddenTermination];
            let () = msg_send![&process, disableAutomaticTermination: &*text("a window is open")];
        }
        follow_keys();
        // While the signals are still there: what a component does at its end may need others, and
        // after this the program takes everything away in any order.
        super::observe("NSApplicationWillTerminateNotification", |_| super::end());
    });
}

/// Called with every layout, since AppKit has the window a moment after UIKit does.
pub(super) fn dress(scene: Option<Retained<UIWindowScene>>) {
    if WINDOW.with_borrow(Option::is_some) {
        return keep_limits();
    }
    let Some(scene) = scene else { return try_again() };
    // SAFETY: methods of NSApplication and NSWindow without arguments.
    let window = unsafe {
        let windows: Retained<NSArray> = msg_send![&application(), windows];
        windows.iter().find(|window| {
            let is_main: Bool = msg_send![&**window, canBecomeMainWindow];
            is_main.as_bool()
        })
    };
    let Some(window) = window else { return try_again() };
    WINDOW.set(Some(window.clone()));
    if let Some(limits) = scene.sizeRestrictions() {
        limits.setMinimumSize(smallest_size());
    }
    keep_limits();
    // Before the user can do something with the window, and once more when it is there for sure.
    super::observe("NSWindowDidUpdateNotification", |_| keep_limits());
    crate::platform::platform().timeout(100, Box::new(keep_limits));
    show_title(&scene);

    let key = text(WINDOW_KEY);
    // SAFETY: methods of NSWindow with these arguments.
    unsafe {
        let had: Bool = msg_send![&window, setFrameUsingName: &*key];
        if !had.as_bool() {
            let () = msg_send![&window, setContentSize: first_size()];
            let () = msg_send![&window, center];
        }
        // From now on it writes down every change.
        let _: Bool = msg_send![&window, setFrameAutosaveName: &*key];
    }
    ask_before_the_end(&window);
}

/// At the very first start of an app macOS 26 has the window of AppKit only after the last layout, so
/// nothing would call this again.
fn try_again() {
    thread_local! {
        static LEFT: Cell<u32> = const { Cell::new(200) };
        static WAITS: Cell<bool> = const { Cell::new(false) };
    }
    if LEFT.get() == 0 || WAITS.replace(true) {
        return;
    }
    LEFT.set(LEFT.get() - 1);
    let look = || {
        WAITS.set(false);
        dress(app_window().and_then(|window| window.windowScene()));
    };
    crate::platform::platform().timeout(25, Box::new(look));
}

/// UIKit alone takes the limit only for windows that it opens later, and may take back
/// what the window was told while it still sets it up.
fn keep_limits() {
    let Some(window) = WINDOW.with_borrow(Clone::clone) else { return };
    let wanted = SMALLEST.with(|smallest| *smallest.get_or_init(smallest_size));
    // SAFETY: methods of NSWindow with these arguments.
    unsafe {
        let now: CGSize = msg_send![&window, contentMinSize];
        if now != wanted {
            let () = msg_send![&window, setContentMinSize: wanted];
        }
    }
}

/// `[desktop]` in `uxide.toml`, which the command writes into the app.
fn smallest_size() -> CGSize {
    size_of("UxideSmallestWindow", CGSize::new(360.0, 300.0))
}

/// The size of the window at the first start.
pub(super) fn first_size() -> CGSize {
    let (first, smallest) = (size_of("UxideFirstWindow", CGSize::new(1000.0, 720.0)), smallest_size());
    CGSize::new(first.width.max(smallest.width), first.height.max(smallest.height))
}

fn size_of(name: &str, usual: CGSize) -> CGSize {
    let entry = NSBundle::mainBundle().objectForInfoDictionaryKey(&text(name));
    let size = entry.and_then(|entry| entry.downcast::<NSDictionary>().ok());
    let side = |name: &str| {
        let value = size.as_ref()?.objectForKey(&*text(name))?;
        Some(value.downcast::<NSNumber>().ok()?.as_f64())
    };
    CGSize::new(side("width").unwrap_or(usual.width), side("height").unwrap_or(usual.height))
}

// ---------------------------------------------------------------------------
// Title and end
// ---------------------------------------------------------------------------

pub(super) fn set_title(title: Option<&str>) {
    TITLE.set(title.map(str::to_string));
    if let Some(scene) = app_window().and_then(|window| window.windowScene()) {
        show_title(&scene);
    }
}

fn show_title(scene: &UIWindowScene) {
    let title = TITLE.with_borrow(Clone::clone).unwrap_or_else(|| crate::app_info().name);
    scene.setTitle(Some(&text(&title)));
}

/// Whether the app may end now.
fn may_end() -> bool {
    if CLOSES.get() {
        return true;
    }
    // A mistake in there must not keep the window open for ever.
    let mut may = true;
    guard(|| may = crate::may_close());
    CLOSES.set(may);
    may
}

pub(super) fn close() {
    CLOSES.set(true);
    // Not in the middle of what has called this.
    crate::platform::platform().timeout(0, Box::new(end));
}

fn end() {
    let nobody: Option<&AnyObject> = None;
    // SAFETY: a method of NSApplication that takes the sender, or nothing.
    unsafe {
        let () = msg_send![&application(), terminate: nobody];
    }
}

type Question = unsafe extern "C-unwind" fn(NonNull<AnyObject>, Sel, *mut AnyObject) -> isize;

thread_local! {
    /// What answered before Uxide did.
    static USUAL_CLOSE: OnceCell<Option<Imp>> = const { OnceCell::new() };
    static USUAL_END: OnceCell<Option<Imp>> = const { OnceCell::new() };
}

/// Puts `answer` in the place of a method of the object's class. UIKit has made that object, so
/// there is no other way to be asked.
fn answer_for(object: &AnyObject, question: Sel, kind: &CStr, answer: Imp) -> Option<Imp> {
    let class: *const AnyClass = object.class();
    // SAFETY: the class is alive, and `kind` describes the signature of `answer`.
    unsafe {
        // First its own copy, so that the method of a class above stays as it is.
        let usual = object.class().instance_method(question).map(|method| method.implementation());
        objc2::ffi::class_replaceMethod(class.cast_mut(), question, answer, kind.as_ptr());
        usual
    }
}

fn delegate_of(object: &AnyObject) -> Option<Retained<AnyObject>> {
    // SAFETY: NSWindow and NSApplication both have it.
    unsafe { msg_send![object, delegate] }
}

fn ask_before_the_end(window: &AnyObject) {
    unsafe extern "C-unwind" fn should_close(this: NonNull<AnyObject>, name: Sel, window: *mut AnyObject) -> Bool {
        if !may_end() {
            return Bool::NO;
        }
        let Some(usual) = USUAL_CLOSE.with(|usual| usual.get().copied().flatten()) else { return Bool::YES };
        // SAFETY: the method that was there has this signature.
        unsafe {
            let usual: unsafe extern "C-unwind" fn(NonNull<AnyObject>, Sel, *mut AnyObject) -> Bool =
                std::mem::transmute(usual);
            usual(this, name, window)
        }
    }

    unsafe extern "C-unwind" fn should_end(this: NonNull<AnyObject>, name: Sel, sender: *mut AnyObject) -> isize {
        const NO: isize = 0;
        const YES: isize = 1;
        if !may_end() {
            return NO;
        }
        let Some(usual) = USUAL_END.with(|usual| usual.get().copied().flatten()) else { return YES };
        // SAFETY: the method that was there has this signature.
        unsafe {
            let usual: Question = std::mem::transmute(usual);
            usual(this, name, sender)
        }
    }

    if let Some(delegate) = delegate_of(window) {
        // SAFETY: only the type of the pointer changes; it is called with its real signature.
        let answer = unsafe {
            std::mem::transmute::<unsafe extern "C-unwind" fn(NonNull<AnyObject>, Sel, *mut AnyObject) -> Bool, Imp>(
                should_close,
            )
        };
        let _ = USUAL_CLOSE.with(|usual| usual.set(answer_for(&delegate, sel!(windowShouldClose:), c"B@:@", answer)));
    }
    if let Some(delegate) = delegate_of(&application()) {
        // SAFETY: as above.
        let answer = unsafe { std::mem::transmute::<Question, Imp>(should_end) };
        let _ = USUAL_END
            .with(|usual| usual.set(answer_for(&delegate, sel!(applicationShouldTerminate:), c"q@:@", answer)));
    }
    // The app is its window.
    let closed = RcBlock::new(|_: NonNull<NSNotification>| {
        CLOSES.set(true);
        end();
    });
    // SAFETY: AppKit posts it on the main thread, and the center keeps the block.
    unsafe {
        NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
            Some(&NSString::from_str("NSWindowWillCloseNotification")),
            Some(window),
            None,
            &closed,
        );
    }
}

// ---------------------------------------------------------------------------
// Keys and pointer
// ---------------------------------------------------------------------------

/// Escape closes a sheet, which nobody can pull down with a mouse, and ⌘[ goes back like in other
/// programs.
fn follow_keys() {
    const KEY_DOWN: u64 = 1 << 10;
    const COMMAND: usize = 1 << 20;
    const OTHERS: usize = 1 << 17 | 1 << 18 | 1 << 19;
    const ESCAPE: u16 = 53;
    let pressed = RcBlock::new(|event: NonNull<AnyObject>| -> *mut AnyObject {
        // SAFETY: AppKit passes the event of a key, which has these properties.
        let (code, held, signs) = unsafe {
            let event = event.as_ref();
            let code: u16 = msg_send![event, keyCode];
            let held: usize = msg_send![event, modifierFlags];
            let signs: Option<Retained<NSString>> = msg_send![event, charactersIgnoringModifiers];
            (code, held & (COMMAND | OTHERS), signs)
        };
        let mut is_used = false;
        guard(|| {
            if code == ESCAPE && held == 0 && !is_composing() && !crate::keys::hears("Escape") {
                is_used = close_top_sheet();
            } else if held == COMMAND
                && signs.is_some_and(|signs| signs.to_string() == "[")
                && !crate::keys::hears("Ctrl+[")
            {
                crate::pop();
                is_used = true;
            }
        });
        if is_used { std::ptr::null_mut() } else { event.as_ptr() }
    });
    // SAFETY: a class method of NSEvent with these arguments. The app keeps what it returns for as
    // long as it runs.
    let watch: Option<Retained<AnyObject>> =
        unsafe { msg_send![class!(NSEvent), addLocalMonitorForEventsMatchingMask: KEY_DOWN, handler: &*pressed] };
    std::mem::forget(watch);
}

/// Whether a letter is being put together from several keys, as in Japanese: Escape is for that.
fn is_composing() -> bool {
    // SAFETY: methods of NSTextInputContext and its client without arguments.
    unsafe {
        let context: Option<Retained<AnyObject>> = msg_send![class!(NSTextInputContext), currentInputContext];
        let client: Option<Retained<AnyObject>> = context.and_then(|context| msg_send![&context, client]);
        client.is_some_and(|client| {
            let is: Bool = msg_send![&client, hasMarkedText];
            is.as_bool()
        })
    }
}

/// The pointer over a line that can be moved.
pub(crate) fn show_resizing(view: &UIView, vertical: bool) {
    let mtm: MainThreadMarker = main_thread();
    let hover = UIHoverGestureRecognizer::new(mtm);
    add_gesture(view, &hover, false, mtm, move |gesture| {
        let is_over = [UIGestureRecognizerState::Began, UIGestureRecognizerState::Changed].contains(&gesture.state());
        // SAFETY: class methods of NSCursor, and one of its objects without arguments.
        unsafe {
            let cursor: Retained<AnyObject> = match (is_over, vertical) {
                (false, _) => msg_send![class!(NSCursor), arrowCursor],
                (true, true) => msg_send![class!(NSCursor), resizeUpDownCursor],
                (true, false) => msg_send![class!(NSCursor), resizeLeftRightCursor],
            };
            let () = msg_send![&cursor, set];
        }
    });
}
