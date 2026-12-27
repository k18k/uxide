//! A screen over the whole app, such as a lock, that keeps what is under it.

use std::cell::Cell;
use std::rc::Rc;

use crate::context::{Context, provide_context, try_use_context};
use crate::platform::platform;
use crate::prop::IntoProp;
use crate::reactive::{effect, on_cleanup, untrack};
use crate::view::IntoView;

/// In the context of everything a cover shows.
#[derive(Clone, Copy)]
struct Inside;

/// Whether the running code belongs to a cover. A sheet it opens goes over the
/// cover, and one of the app under it.
pub(crate) fn inside() -> bool {
    try_use_context::<Inside>().is_some()
}

thread_local! {
    /// How many are shown.
    static SHOWN: Cell<usize> = const { Cell::new(0) };
}

/// Whether one is shown.
pub(crate) fn any() -> bool {
    SHOWN.get() > 0
}

/// Shows a screen over everything, also over tabs, pushed screens and sheets,
/// for as long as `when` is true. The user cannot leave it, and screen readers
/// do not find what is under it. That stays as it is: the open screens, what
/// was typed, how far something was scrolled.
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn App() -> impl IntoView {
///     let locked = signal(false);
///     effect(move || if app_state() == AppState::Background { locked.set(true) });
///     cover(locked, move || ux! {
///         View {
///             padding: 24,
///             Text { "The app is locked" }
///             Button { on_click: move || locked.set(false), "Unlock" }
///         }
///     });
///     ux! { Stack { title: "Notes", Text { "My notes" } } }
/// }
/// # let app = uxide::headless::Headless::mount(App);
/// # app.set_active(false);
/// # assert_eq!(app.texts(), ["The app is locked"]);
/// # app.click("Unlock");
/// # assert_eq!(app.texts(), ["My notes"]);
/// ```
///
/// Call it in the root component. It goes away with the component it is in.
pub fn cover<V: IntoView, M>(when: impl IntoProp<bool, M>, build: impl Fn() -> V + 'static) {
    thread_local! {
        static NEXT: Cell<u64> = const { Cell::new(1) };
    }
    let (when, context, build) = (when.into_prop(), Context::current(), Rc::new(build));
    let shown: Rc<Cell<Option<u64>>> = Rc::default();
    let open = shown.clone();
    effect(move || match (when.current(), open.get()) {
        (true, None) => {
            let id = NEXT.replace(NEXT.get() + 1);
            open.set(Some(id));
            SHOWN.set(SHOWN.get() + 1);
            let (context, build) = (context.clone(), build.clone());
            let content = move || {
                context.run(|| {
                    provide_context(Inside);
                    crate::returns::is_place();
                    crate::header::begin_screen();
                    build().into_view()
                })
            };
            untrack(|| platform().cover(id, Box::new(content)));
        }
        (false, Some(id)) => {
            open.set(None);
            SHOWN.set(SHOWN.get().saturating_sub(1));
            untrack(|| platform().uncover(id));
        }
        _ => {}
    });
    on_cleanup(move || {
        if let Some(id) = shown.take() {
            let _ = SHOWN.try_with(|shown| shown.set(shown.get().saturating_sub(1)));
            platform().uncover(id);
        }
    });
}
