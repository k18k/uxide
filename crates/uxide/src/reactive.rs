//! Fine-grained reactivity: [`signal`]s hold values, [`effect`]s are the code
//! that uses them.
//!
//! An effect records which signals it reads. When one of them changes, that
//! effect, and only that effect, runs again. A platform backend binds one
//! effect to one native property (a label's text, say), so a state change
//! updates exactly the views that show it. Nothing is re-rendered or diffed.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fmt;
use std::marker::PhantomData;
use std::mem::ManuallyDrop;
use std::panic::Location;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use uxv::Json;

use crate::inspect;

type EffectFn = Rc<RefCell<dyn FnMut()>>;

struct SignalSlot {
    value: Rc<dyn Any>,
    /// Effects to run when the value changes.
    subscribers: Vec<u64>,
    /// Where the signal was created, to find it again after a hot reload.
    origin: Origin,
    type_name: &'static str,
    /// See [`permanent_signal`].
    permanent: bool,
    /// Where in the code it was created.
    place: &'static Location<'static>,
    /// How often it was changed.
    changes: usize,
    /// What the app calls it, in debug builds.
    name: Option<Name>,
    /// The value from before a hot reload, until [`name_signal`] knows how to read it.
    #[cfg(debug_assertions)]
    waiting: Option<Json<'static>>,
}

/// A signal's name in the code, and how to write its value.
struct Name {
    signal: &'static str,
    component: &'static str,
    show: Show,
    write: Write,
}

/// Writes the value of a signal, if its type can be written.
type Show = Rc<dyn Fn(&dyn Any) -> Option<String>>;

/// Writes the value of a signal as JSON, if its type can be written and read again.
type Write = Rc<dyn Fn(&dyn Any) -> Option<Json<'static>>>;

/// How to write a value as JSON, and how to read it again.
pub(crate) type Keep<T> = (fn(&T) -> Option<Json<'static>>, fn(Json<'static>) -> Option<T>);

/// Identifies a signal across hot reloads: the source file that created it
/// and its position among the signals created from that file. Line numbers
/// are left out on purpose, since editing the code above a signal moves it.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Origin {
    file: String,
    position: usize,
}

/// The state kept from before a hot reload, waiting to be picked up.
struct Kept {
    /// `None` in a browser, where the new code starts with an empty memory.
    value: Option<Rc<dyn Any>>,
    /// For a type whose shape the new code may have changed.
    written: Option<Json<'static>>,
    type_name: String,
}

enum Owned {
    Signal(u64),
    Effect(u64),
    Cleanup(Box<dyn FnOnce()>),
    /// With what it has created.
    Task(u64, Rc<RefCell<Scope>>),
}

#[derive(Default)]
struct Runtime {
    next_id: u64,
    signals: HashMap<u64, SignalSlot>,
    effects: HashMap<u64, EffectFn>,
    /// The element each effect belongs to, in debug builds.
    elements: HashMap<u64, u64>,
    /// The effect that is running right now; signal reads subscribe it.
    observer: Option<u64>,
    /// Open [`Scope`]s, innermost last; new signals and effects join the last one.
    scopes: Vec<Vec<Owned>>,
    /// How many [`batch`] calls are open.
    batching: usize,
    /// Effects waiting for the outermost [`batch`] to finish.
    waiting: Vec<u64>,
    /// How many signals each source file has created since the last (re)load.
    created: HashMap<String, usize>,
    /// During a hot reload: the values of the previous version's signals.
    kept: Option<HashMap<Origin, Kept>>,
    /// How many signals the current hot reload has given their old value.
    restored: usize,
    /// How many old values it found in place but could not reuse.
    rejected: usize,
}

impl Runtime {
    fn fresh_id(&mut self) -> u64 {
        if cfg!(not(target_arch = "wasm32")) && self.next_id == 0 {
            self.next_id = THREAD.with(|thread| *thread) << THREAD_BITS;
        }
        self.next_id += 1;
        self.next_id
    }

    fn own(&mut self, owned: Owned) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.push(owned);
        }
    }
}

/// Each thread has signals of its own. The upper part of an id is the number of
/// its thread, so that a signal in the wrong one is noticed and not taken for
/// another. Below 2^53, so that the inspector can write ids as numbers.
const THREAD_BITS: u32 = 40;

thread_local! {
    /// Not dropped when a thread ends, see `tasks`.
    static RUNTIME: RefCell<ManuallyDrop<Runtime>> = RefCell::default();
    static THREAD: u64 = {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        NEXT.fetch_add(1, Ordering::Relaxed)
    };
}

// What a mistake says is kept out of the methods: those are compiled once for
// each type of a value.

/// A signal that is not there: of a screen that is gone, or of another thread.
#[cold]
#[inline(never)]
#[track_caller]
fn check_thread(id: u64) {
    // In a browser every thread has a memory of its own, so no signal gets there.
    if cfg!(not(target_arch = "wasm32")) && id >> THREAD_BITS != THREAD.with(|thread| *thread) {
        panic!(
            "a signal was used on another thread: read its value before the work starts, and come back with \
             `main_thread().run(…)` to change it"
        );
    }
}

#[cold]
#[inline(never)]
#[track_caller]
fn is_gone(id: u64) -> ! {
    check_thread(id);
    panic!(
        "a signal was read after the screen, or the `if` branch, that created it was removed: \
         create it further up, or check `is_alive()` first"
    )
}

#[cold]
#[inline(never)]
#[track_caller]
fn is_in_use(changed: bool) -> ! {
    if changed {
        panic!("a signal was changed inside of `with` or `update` of the same signal: do it after that");
    }
    panic!("a signal was read inside of `update` of the same signal: use the value that `update` gives you")
}

/// A reactive value. The handle is `Copy`, so closures can capture it without
/// cloning; all copies refer to the same value.
///
/// A signal belongs to the thread of the screen. Another thread can pass the
/// handle on, as with [`crate::main_thread`], but not use it: read the value
/// before you start [`background`](crate::background).
pub struct Signal<T> {
    id: u64,
    marker: PhantomData<fn() -> T>,
}

impl<T> Clone for Signal<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Signal<T> {}

/// Creates a signal holding `value`.
///
/// After a hot reload, a signal created at the same place as before starts
/// with the value it had, instead of `value` (see [`hot`]).
#[track_caller]
pub fn signal<T: 'static>(value: T) -> Signal<T> {
    let place = Location::caller();
    let file = place.file();
    let mut unused = None;
    let signal = RUNTIME.with_borrow_mut(|runtime| {
        let id = runtime.fresh_id();
        let position = runtime.created.entry(file.to_string()).or_default();
        let origin = Origin { file: file.to_string(), position: *position };
        *position += 1;

        let type_name = std::any::type_name::<T>();
        // Also in a released app: Android can take the screen of an app away and start it again. A
        // browser does that only for `--hot`.
        let can_be_kept = cfg!(any(debug_assertions, not(target_family = "wasm")));
        let previous = runtime.kept.as_mut().filter(|_| can_be_kept).and_then(|kept| kept.remove(&origin));
        let found = previous.is_some();
        let previous = previous.filter(|kept| kept.type_name == type_name);
        let written = previous.as_ref().and_then(|kept| kept.written.clone()).filter(|_| cfg!(debug_assertions));
        let kept = previous
            .and_then(|kept| kept.value)
            .filter(|_| survives_reload(type_name))
            .and_then(|kept| kept.downcast::<RefCell<T>>().ok())
            .or_else(|| Some(Rc::new(RefCell::new(plain::read::<T>(written.as_ref()?)?))));
        #[cfg(debug_assertions)]
        let waiting = written.filter(|_| kept.is_none());
        let stored: Rc<dyn Any> = match kept {
            Some(kept) => {
                runtime.restored += 1;
                unused = Some(value);
                kept
            }
            None => {
                runtime.rejected += usize::from(found);
                Rc::new(RefCell::new(value))
            }
        };

        let slot = SignalSlot {
            value: stored,
            subscribers: Vec::new(),
            origin,
            type_name,
            permanent: false,
            place,
            changes: 0,
            name: None,
            #[cfg(debug_assertions)]
            waiting,
        };
        runtime.signals.insert(id, slot);
        runtime.own(Owned::Signal(id));
        Signal { id, marker: PhantomData }
    });
    // Dropped outside the runtime borrow, in case its `Drop` uses signals.
    drop(unused);
    signal
}

/// Creates a signal that no screen owns: it lives as long as the app. For
/// app-wide state such as the theme or a cache.
#[track_caller]
pub fn global_signal<T: 'static>(value: T) -> Signal<T> {
    let scopes = RUNTIME.with_borrow_mut(|runtime| std::mem::take(&mut runtime.scopes));
    let signal = signal(value);
    RUNTIME.with_borrow_mut(|runtime| runtime.scopes = scopes);
    signal
}

/// A global signal of the framework itself. The framework stays loaded during a
/// hot reload, so such a signal simply lives on.
pub(crate) fn permanent_signal<T: 'static>(value: T) -> Signal<T> {
    let signal = global_signal(value);
    RUNTIME.with_borrow_mut(|runtime| {
        if let Some(slot) = runtime.signals.get_mut(&signal.id) {
            slot.permanent = true;
        }
    });
    signal
}

/// Whether a value of this type can be carried over a hot reload.
///
/// Only types made entirely of the standard library's and the framework's
/// types qualify: those are loaded once and cannot change shape. A type
/// defined in the app may have gained or lost a field in the new version, and
/// reading the old value as the new type would be memory-unsafe, so signals
/// holding such types start fresh.
fn survives_reload(type_name: &str) -> bool {
    type_name.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == ':')).filter(|path| path.contains("::")).all(
        |path| {
            let root = path.trim_start_matches(':').split("::").next().unwrap_or("");
            matches!(root, "core" | "alloc" | "std" | "uxide")
        },
    )
}

/// Hot reload: replacing the app's code while it runs, keeping its state.
///
/// A backend calls [`hot::begin`] before it mounts the new version of the app
/// and [`hot::end`] after. In between, every signal created where a signal
/// existed before takes over that signal's value.
pub mod hot {
    use std::collections::HashMap;

    #[cfg(any(test, target_arch = "wasm32", uxide_windows))]
    use uxv::{Json, json};

    use super::{Kept, Origin, RUNTIME, plain, survives_reload};

    /// What a reload did.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct Outcome {
        /// Signals that kept their value.
        pub kept: usize,
        /// Signals of the previous version that were not picked up: their
        /// place or type changed, or their type is defined in the app.
        pub dropped: usize,
    }

    /// Remembers the value of every live signal, for the mount that follows.
    pub fn begin() {
        // Cached query answers are values of the app's types: see there.
        crate::query::forget_for_new_code();
        crate::tasks::forget_all();
        let kept = written(|type_name| !survives_reload(type_name));
        RUNTIME.with_borrow_mut(|runtime| {
            runtime.kept = Some(kept);
            runtime.created.clear();
            runtime.restored = 0;
            runtime.rejected = 0;
        });
    }

    /// The signals that belong to the app, with their values as JSON where `wanted` says so for the type.
    fn written(wanted: impl Fn(&str) -> bool) -> HashMap<Origin, Kept> {
        let found: Vec<_> = RUNTIME.with_borrow(|runtime| {
            let own = runtime.signals.values().filter(|slot| !slot.permanent);
            let part = own.map(|slot| {
                let write = slot.name.as_ref().map(|name| name.write.clone());
                (slot.origin.clone(), slot.value.clone(), slot.type_name, write)
            });
            part.collect()
        });
        // Writing a value may read other signals, so the runtime is free by now.
        let kept = found.into_iter().map(|(origin, value, type_name, write)| {
            let write = || plain::write(&*value).or_else(|| write?(&*value));
            let written = if wanted(type_name) { write() } else { None };
            (origin, Kept { value: Some(value), written, type_name: type_name.to_string() })
        });
        kept.collect()
    }

    /// The app's state as JSON, for a browser and for a package: both start again with new
    /// memory.
    #[cfg(any(test, target_arch = "wasm32", uxide_windows))]
    pub(crate) fn save() -> String {
        let signals = written(|_| true)
            .into_iter()
            .filter_map(|(origin, kept)| Some(json!([origin.file, origin.position, kept.type_name, kept.written?])));
        let signals: Vec<Json<'static>> = signals.collect();
        json!({ "signals": signals, "trail": crate::router::trail() }).to_string()
    }

    /// Like [`begin`], with what [`save`] has written before the page was loaded again.
    #[cfg(any(test, target_arch = "wasm32", uxide_windows))]
    pub(crate) fn resume(saved: &str) -> Option<()> {
        let saved: Json<'static> = crate::data::told(saved).ok()?;
        let signals: Vec<(String, usize, String, Json<'static>)> =
            crate::data::told_value(saved["signals"].clone()).ok()?;
        let kept = signals.into_iter().map(|(file, position, type_name, written)| {
            (Origin { file, position }, Kept { value: None, written: Some(written), type_name })
        });
        let kept = kept.collect();
        RUNTIME.with_borrow_mut(|runtime| {
            runtime.kept = Some(kept);
            runtime.created.clear();
        });
        crate::router::set_trail(&saved["trail"]);
        Some(())
    }

    /// Ends the reload and forgets the values nobody picked up.
    pub fn end() -> Outcome {
        let (leftover, kept, rejected) =
            RUNTIME.with_borrow_mut(|runtime| (runtime.kept.take(), runtime.restored, runtime.rejected));
        let dropped = rejected + leftover.as_ref().map_or(0, |leftover| leftover.len());
        // Dropped outside the runtime borrow, in case a `Drop` uses signals.
        drop(leftover);
        Outcome { kept, dropped }
    }
}

/// Values that need nobody to say how to write them, wherever their signal was created.
mod plain {
    use std::any::Any;
    use std::cell::RefCell;

    use uxv::Json;
    use uxv::made::Saved;

    macro_rules! each {
        ($run:ident) => {
            $run!(bool, char, String, i8, i16, i32, i64, u8, u16, u32, u64, isize, usize, f32, f64, &'static str)
        };
    }

    /// `value` is the cell of a signal.
    pub fn write(value: &dyn Any) -> Option<Json<'static>> {
        macro_rules! try_each {
            ($($plain:ty),*) => { $(
                if let Some(cell) = value.downcast_ref::<RefCell<$plain>>() {
                    return Some(cell.try_borrow().ok()?.save());
                }
                if let Some(cell) = value.downcast_ref::<RefCell<Option<$plain>>>() {
                    return Some(cell.try_borrow().ok()?.save());
                }
                if let Some(cell) = value.downcast_ref::<RefCell<Vec<$plain>>>() {
                    return Some(cell.try_borrow().ok()?.save());
                }
            )* };
        }
        if cfg!(debug_assertions) {
            each!(try_each);
        }
        None
    }

    pub fn read<T: 'static>(written: &Json<'_>) -> Option<T> {
        fn find<T: 'static, P: Saved + 'static>(written: &Json<'_>) -> Option<T> {
            if std::any::TypeId::of::<T>() != std::any::TypeId::of::<P>() {
                return None;
            }
            let mut value = P::saved(written.clone().into_owned());
            (&mut value as &mut dyn Any).downcast_mut::<Option<T>>()?.take()
        }
        macro_rules! try_each {
            ($($plain:ty),*) => { $(
                if let Some(value) = find::<T, $plain>(written)
                    .or_else(|| find::<T, Option<$plain>>(written))
                    .or_else(|| find::<T, Vec<$plain>>(written))
                {
                    return Some(value);
                }
            )* };
        }
        if cfg!(debug_assertions) {
            each!(try_each);
        }
        None
    }
}

/// The value, unless the app is in the middle of changing it.
#[track_caller]
fn readable<T>(cell: &RefCell<T>) -> std::cell::Ref<'_, T> {
    match cell.try_borrow() {
        Ok(value) => value,
        Err(_) => is_in_use(false),
    }
}

impl<T: 'static> Signal<T> {
    /// Returns the value's cell, subscribing the running effect if `track`.
    /// `None` once the scope that owned the signal is gone.
    fn cell(&self, track: bool) -> Option<Rc<RefCell<T>>> {
        RUNTIME.with_borrow_mut(|runtime| {
            let observer = runtime.observer;
            let slot = runtime.signals.get_mut(&self.id)?;
            if track
                && let Some(observer) = observer
                && !slot.subscribers.contains(&observer)
            {
                slot.subscribers.push(observer);
            }
            Some(Rc::clone(&slot.value).downcast::<RefCell<T>>().expect("a signal's type never changes"))
        })
    }

    #[track_caller]
    fn live_cell(&self, track: bool) -> Rc<RefCell<T>> {
        // Not a closure: the panic should name the line in the app.
        match self.cell(track) {
            Some(cell) => cell,
            None => is_gone(self.id),
        }
    }

    /// Reads the value by reference. Inside an effect, this subscribes the
    /// effect to the signal.
    #[track_caller]
    pub fn with<R>(&self, read: impl FnOnce(&T) -> R) -> R {
        read(&readable(&self.live_cell(true)))
    }

    /// Reads the value by reference without subscribing the running effect.
    #[track_caller]
    pub fn with_untracked<R>(&self, read: impl FnOnce(&T) -> R) -> R {
        read(&readable(&self.live_cell(false)))
    }

    /// Returns a copy of the value. Inside an effect, this subscribes the
    /// effect to the signal.
    #[track_caller]
    pub fn get(&self) -> T
    where
        T: Clone,
    {
        self.with(T::clone)
    }

    /// Returns a copy of the value without subscribing the running effect.
    #[track_caller]
    pub fn get_untracked(&self) -> T
    where
        T: Clone,
    {
        self.with_untracked(T::clone)
    }

    /// Whether the screen that owns this signal is still shown.
    pub fn is_alive(&self) -> bool {
        self.cell(false).is_some()
    }

    /// Replaces the value and runs the effects that read this signal.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn set(&self, value: T) {
        self.update(|current| *current = value);
    }

    /// Changes the value in place and runs the effects that read this signal.
    /// Does nothing if the screen that owned the signal is gone, so a late
    /// network answer cannot crash the app.
    // In a release the line in the app would cost 3 kB in the smallest one.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn update(&self, change: impl FnOnce(&mut T)) {
        let Some(cell) = self.cell(false) else {
            check_thread(self.id);
            return;
        };
        match cell.try_borrow_mut() {
            Ok(mut value) => change(&mut value),
            Err(_) => is_in_use(true),
        }
        if cfg!(debug_assertions) {
            log_change(self.id);
        }
        let subscribers = RUNTIME.with_borrow_mut(|runtime| {
            let runtime = &mut **runtime;
            let subscribers = match runtime.signals.get_mut(&self.id) {
                Some(slot) => {
                    slot.changes += 1;
                    let all = std::mem::take(&mut slot.subscribers);
                    // One that is running now, such as a loop whose new row changes what the loop has
                    // read, does not run again for this. It has to hear of the next change.
                    let effects = &runtime.effects;
                    let is_running = |id: &&u64| effects.get(id).is_some_and(|run| run.try_borrow_mut().is_err());
                    slot.subscribers = all.iter().filter(is_running).copied().collect();
                    all
                }
                None => Vec::new(),
            };
            if runtime.batching == 0 {
                return subscribers;
            }
            // Inside `batch`: remember them, once each, for when it ends.
            for effect in subscribers {
                if !runtime.waiting.contains(&effect) {
                    runtime.waiting.push(effect);
                }
            }
            Vec::new()
        });
        // Each effect subscribes again as it re-reads the signal.
        for effect in subscribers {
            run_effect(effect);
        }
    }
}

/// Displaying a signal reads it, so `format!("{count}")` inside an effect
/// subscribes that effect to `count`.
impl<T: fmt::Display + 'static> fmt::Display for Signal<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.with(|value| value.fmt(f))
    }
}

impl<T: fmt::Debug + 'static> fmt::Debug for Signal<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.with(|value| f.debug_tuple("Signal").field(value).finish())
    }
}

/// Runs `run` now, and again whenever a signal it read changes.
pub fn effect(run: impl FnMut() + 'static) {
    let id = RUNTIME.with_borrow_mut(|runtime| {
        let id = runtime.fresh_id();
        runtime.effects.insert(id, Rc::new(RefCell::new(run)));
        if let Some(element) = inspect::current_element() {
            runtime.elements.insert(id, element);
        }
        runtime.own(Owned::Effect(id));
        id
    });
    run_effect(id);
}

fn run_effect(id: u64) {
    let Some(run) = RUNTIME.with_borrow(|runtime| runtime.effects.get(&id).cloned()) else {
        return; // The effect's scope was dropped.
    };
    // An effect that changes a signal it reads is already running; skip the
    // nested run instead of recursing forever.
    let Ok(mut run) = run.try_borrow_mut() else {
        if FROM_OUTSIDE.get() {
            MISSED.with_borrow_mut(|missed| missed.push(id));
        }
        return;
    };
    let (outer, element) =
        RUNTIME.with_borrow_mut(|runtime| (runtime.observer.replace(id), runtime.elements.get(&id).copied()));
    let _inside = inspect::inside(element);
    loop {
        // What it does now is its own again, wherever it was started from.
        let from_outside = FROM_OUTSIDE.replace(false);
        run();
        FROM_OUTSIDE.set(from_outside);
        let has_missed = MISSED.with_borrow_mut(|missed| {
            let before = missed.len();
            missed.retain(|effect| *effect != id);
            missed.len() < before
        });
        if !has_missed {
            break;
        }
    }
    RUNTIME.with_borrow_mut(|runtime| runtime.observer = outer);
}

thread_local! {
    static FROM_OUTSIDE: Cell<bool> = const { Cell::new(false) };
    /// Effects that were running when a change from outside came for them.
    static MISSED: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
}

/// For a change that the system makes in the middle of an update, such as a table that gives a row
/// another item while the row is changing. An effect that is running then runs once more. For a
/// change of its own it does not: that would never end.
#[cfg_attr(not(any(test, target_os = "ios")), allow(dead_code))]
pub(crate) fn from_outside(change: impl FnOnce()) {
    let before = FROM_OUTSIDE.replace(true);
    change();
    FROM_OUTSIDE.set(before);
}

/// A value computed from other signals. It is recomputed when they change,
/// and the things that read it only run again if the result is different.
#[track_caller]
pub fn memo<T: PartialEq + Clone + 'static>(compute: impl Fn() -> T + 'static) -> Signal<T> {
    let result = signal(untrack(&compute));
    effect(move || {
        let value = compute();
        if result.with_untracked(|current| *current != value) {
            result.set(value);
        }
    });
    result
}

/// Changes several signals as one step: the effects that read them run once,
/// after `change` returns, instead of once per signal.
pub fn batch<R>(change: impl FnOnce() -> R) -> R {
    RUNTIME.with_borrow_mut(|runtime| runtime.batching += 1);
    let result = change();
    let waiting = RUNTIME.with_borrow_mut(|runtime| {
        runtime.batching -= 1;
        if runtime.batching == 0 { std::mem::take(&mut runtime.waiting) } else { Vec::new() }
    });
    for effect in waiting {
        run_effect(effect);
    }
    result
}

/// Runs `cleanup` when the screen (or `if`/`for` branch) being built now is
/// removed. Also the way to keep a value alive for exactly that long.
pub fn on_cleanup(cleanup: impl FnOnce() + 'static) {
    RUNTIME.with_borrow_mut(|runtime| runtime.own(Owned::Cleanup(Box::new(cleanup))));
}

/// Forgets which effect is running. Used after a panic unwound through one.
pub(crate) fn reset_observer() {
    let _ = RUNTIME.try_with(|runtime| {
        if let Ok(mut runtime) = runtime.try_borrow_mut() {
            runtime.observer = None;
            runtime.batching = 0;
            runtime.waiting.clear();
        }
    });
    let _ = FROM_OUTSIDE.try_with(|from_outside| from_outside.set(false));
    let _ = MISSED.try_with(|missed| missed.take());
}

/// Runs `read` without subscribing the running effect to the signals it reads.
pub fn untrack<R>(read: impl FnOnce() -> R) -> R {
    let outer = RUNTIME.with_borrow_mut(|runtime| runtime.observer.take());
    let result = read();
    RUNTIME.with_borrow_mut(|runtime| runtime.observer = outer);
    result
}

/// Owns the signals and effects created while it was open, and frees them
/// when dropped. A mounted screen keeps its scope for as long as it is shown.
#[derive(Default)]
pub struct Scope {
    owned: Vec<Owned>,
}

/// Whether something is being built that will own what is created now.
pub(crate) fn has_scope() -> bool {
    RUNTIME.with_borrow(|runtime| !runtime.scopes.is_empty())
}

/// Lets the screen being built stop a task.
pub(crate) fn own_task(id: u64, made: Rc<RefCell<Scope>>) {
    RUNTIME.with_borrow_mut(|runtime| runtime.own(Owned::Task(id, made)));
}

impl Scope {
    /// Runs `build`, collecting every signal and effect it creates.
    pub fn run<R>(build: impl FnOnce() -> R) -> (R, Scope) {
        /// Closes the scope also when `build` panics, or it would own what others create.
        struct Open;
        impl Drop for Open {
            fn drop(&mut self) {
                drop(Scope { owned: close() });
            }
        }
        fn close() -> Vec<Owned> {
            RUNTIME.with_borrow_mut(|runtime| runtime.scopes.pop()).expect("the scope pushed below is still open")
        }
        RUNTIME.with_borrow_mut(|runtime| runtime.scopes.push(Vec::new()));
        let open = Open;
        let result = build();
        std::mem::forget(open);
        (result, Scope { owned: close() })
    }

    /// Takes over what another one owns.
    pub(crate) fn add(&mut self, mut other: Scope) {
        for owned in std::mem::take(&mut other.owned) {
            // A task that runs as long as its screen may start others all the time. Now and then the
            // ones that have ended and left nothing are forgotten.
            if self.owned.len() >= 32 && self.owned.len().is_power_of_two() {
                self.owned.retain(|owned| {
                    !matches!(owned, Owned::Task(id, made)
                        if made.borrow().owned.is_empty() && !crate::tasks::is_alive(*id))
                });
            }
            self.owned.push(owned);
        }
    }
}

impl Drop for Scope {
    fn drop(&mut self) {
        // Effects can hold native views; drop them after releasing the runtime.
        let (mut values, mut dropped) = (Vec::new(), Vec::new());
        let mut cleanups = Vec::new();
        let owned = std::mem::take(&mut self.owned);
        let _ = RUNTIME.try_with(|runtime| {
            let mut runtime = runtime.borrow_mut();
            for owned in owned {
                match owned {
                    Owned::Signal(id) => values.extend(runtime.signals.remove(&id)),
                    Owned::Effect(id) => {
                        runtime.elements.remove(&id);
                        dropped.extend(runtime.effects.remove(&id));
                    }
                    Owned::Cleanup(cleanup) => cleanups.push(cleanup),
                    Owned::Task(id, made) => cleanups.push(Box::new(move || {
                        crate::tasks::stop(id);
                        drop(made);
                    })),
                }
            }
        });
        // Values too: one can be a library's own, whose `Drop` needs its runtime or reads a signal.
        crate::tasks::inside(|| {
            drop(dropped);
            for cleanup in cleanups {
                cleanup();
            }
            drop(values);
        });
    }
}

/// Tells the inspector that a signal has changed, and which elements follow it.
fn log_change(id: u64) {
    let found = RUNTIME.with_borrow(|runtime| {
        let slot = runtime.signals.get(&id)?;
        let readers = slot.subscribers.iter().filter_map(|effect| runtime.elements.get(effect).copied()).collect();
        Some((slot.name.as_ref().map(|name| name.signal), slot.place, readers))
    });
    if let Some((name, place, readers)) = found {
        inspect::changed(name, place, readers);
    }
}

/// The names or places of the signals that each element reads.
pub(crate) fn signals_by_element() -> HashMap<u64, Vec<String>> {
    let mut found: HashMap<u64, Vec<String>> = HashMap::new();
    RUNTIME.with_borrow(|runtime| {
        let mut slots: Vec<_> = runtime.signals.iter().collect();
        slots.sort_by_key(|(id, _)| **id);
        for (_, slot) in slots {
            let Some(name) = inspect::signal_name(slot.name.as_ref().map(|name| name.signal), slot.place) else {
                continue;
            };
            for element in slot.subscribers.iter().filter_map(|effect| runtime.elements.get(effect)) {
                let names = found.entry(*element).or_default();
                if !names.contains(&name) {
                    names.push(name.clone());
                }
            }
        }
    });
    found
}

/// What the inspector shows about a signal.
#[derive(Debug, Clone, PartialEq)]
pub struct SignalInfo {
    pub name: String,
    pub component: String,
    /// The value as `{:?}` writes it, or its type if it cannot be written.
    pub value: String,
    /// The file and line that created it.
    pub place: String,
    /// How often it was changed.
    pub changes: usize,
    /// How many texts, properties and effects follow it.
    pub readers: usize,
}

/// Remembers what the app calls a signal. `#[component]` adds these calls in
/// debug builds.
pub(crate) fn name_signal<T: 'static>(
    signal: Signal<T>,
    name: &'static str,
    component: &'static str,
    show: Option<fn(&T) -> String>,
    keep: Option<Keep<T>>,
) {
    let show: Show = Rc::new(move |value| Some(show?(&*value.downcast_ref::<RefCell<T>>()?.try_borrow().ok()?)));
    let write: Write = Rc::new(move |value| keep?.0(&*value.downcast_ref::<RefCell<T>>()?.try_borrow().ok()?));
    let waiting = RUNTIME.with_borrow_mut(|runtime| {
        let slot = runtime.signals.get_mut(&signal.id)?;
        slot.name = Some(Name { signal: name, component, show, write });
        #[cfg(debug_assertions)]
        return slot.waiting.take();
        #[cfg(not(debug_assertions))]
        None
    });
    // Nobody has read the signal yet: it was created in the statement before.
    if let Some(value) = waiting.zip(keep).and_then(|(waiting, keep)| keep.1(waiting))
        && let Some(cell) = signal.cell(false)
    {
        let _old = cell.replace(value);
        RUNTIME.with_borrow_mut(|runtime| {
            runtime.restored += 1;
            runtime.rejected = runtime.rejected.saturating_sub(1);
        });
    }
}

/// Every named signal that is alive, oldest first.
pub(crate) fn named_signals() -> Vec<SignalInfo> {
    let mut found: Vec<_> = RUNTIME.with_borrow(|runtime| {
        runtime
            .signals
            .iter()
            .filter_map(|(id, slot)| {
                let name = slot.name.as_ref()?;
                let info = SignalInfo {
                    name: name.signal.to_string(),
                    component: name.component.to_string(),
                    value: String::new(),
                    place: format!("{}:{}", slot.place.file(), slot.place.line()),
                    changes: slot.changes,
                    readers: slot.subscribers.len(),
                };
                Some((*id, info, slot.value.clone(), name.show.clone(), slot.type_name))
            })
            .collect()
    });
    found.sort_by_key(|(id, ..)| *id);
    // Writing a value may read other signals, so the runtime is free by now.
    let write = |(_, info, value, show, type_name): (u64, SignalInfo, Rc<dyn Any>, Show, &str)| SignalInfo {
        value: show(&*value).unwrap_or_else(|| format!("({type_name})")),
        ..info
    };
    found.into_iter().map(write).collect()
}
