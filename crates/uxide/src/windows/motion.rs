//! How views are moved, turned and faded, and how that takes time.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use windows_core::{EventRevoker, Interface};

use super::bindings::{CompositionTarget, FrameworkElement, UIElement, UISettings};
use super::boxes::Item;
use super::{base, did, now};
use crate::platform::guard;
use crate::reactive::on_cleanup;
use crate::view::{Appear, Frame, Prop};

/// How long an element takes to appear, unless it says otherwise.
pub(super) const APPEAR_TIME: f64 = 250.0;

/// Where a view is drawn, compared to its place.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Look {
    pub x: f64,
    pub y: f64,
    pub scale: f64,
    pub turn: f64,
    pub flip: f64,
}

impl Default for Look {
    fn default() -> Self {
        Look { x: 0.0, y: 0.0, scale: 1.0, turn: 0.0, flip: 0.0 }
    }
}

impl Look {
    /// Between this and another one.
    pub fn towards(self, other: Look, part: f64) -> Look {
        let between = |from: f64, to: f64| from + (to - from) * part;
        Look {
            x: between(self.x, other.x),
            y: between(self.y, other.y),
            scale: between(self.scale, other.scale),
            turn: between(self.turn, other.turn),
            flip: between(self.flip, other.flip),
        }
    }

    /// Before it appears, or after it has gone.
    pub fn hidden(self, motion: Appear) -> Look {
        match motion {
            Appear::Fade => self,
            Appear::Rise => Look { y: self.y + 16.0, ..self },
            Appear::Grow => Look { scale: self.scale * 0.9, ..self },
        }
    }
}

type Tick = Rc<dyn Fn(f64) -> bool>;

thread_local! {
    /// What runs before each picture that WinUI draws, until it says `false`.
    static TICKS: RefCell<Vec<(u64, Tick)>> = const { RefCell::new(Vec::new()) };
    static LAST_TICK: Cell<u64> = const { Cell::new(0) };
    /// WinUI draws all the time while somebody listens, so nobody does without a reason.
    static CLOCK: RefCell<Option<EventRevoker>> = const { RefCell::new(None) };
}

/// Calls `run` with the time before each picture, until it returns `false`. The number ends it.
pub(super) fn on_tick(run: impl Fn(f64) -> bool + 'static) -> u64 {
    let id = LAST_TICK.get() + 1;
    LAST_TICK.set(id);
    TICKS.with_borrow_mut(|ticks| ticks.push((id, Rc::new(run))));
    if CLOCK.with_borrow(Option::is_none) {
        CLOCK.set(Some(did(CompositionTarget::Rendering(|_, _| tick()))));
    }
    id
}

pub(super) fn end_tick(id: u64) {
    let _ = TICKS.try_with(|ticks| ticks.borrow_mut().retain(|(known, _)| *known != id));
}

fn tick() {
    let time = now();
    for (id, run) in TICKS.with_borrow(Clone::clone) {
        // One before it may have ended this one.
        if TICKS.with_borrow(|ticks| ticks.iter().any(|(known, _)| *known == id)) {
            let mut goes_on = false;
            guard(|| goes_on = run(time));
            if !goes_on {
                end_tick(id);
            }
        }
    }
    if TICKS.with_borrow(Vec::is_empty) {
        drop(CLOCK.take());
    }
}

/// Everything ends with the window.
pub(super) fn end() {
    drop((TICKS.take(), CLOCK.take()));
}

/// Whether the user wants things to move.
pub(super) fn moves() -> bool {
    UISettings::new().and_then(|settings| settings.AnimationsEnabled()).unwrap_or(true)
}

/// Calls `apply` with 0 to 1 while `time` passes, always with 1 at the end. At once without a time,
/// for a view that nobody sees, and for people who want less motion.
pub(super) fn tween(on: &UIElement, time: Option<f64>, apply: impl Fn(f64) + 'static) {
    let is_shown = || on.cast::<FrameworkElement>().and_then(|view| view.IsLoaded()).unwrap_or(false);
    let Some(time) = time.filter(|time| *time > 0.0 && is_shown() && moves()) else {
        return apply(1.0);
    };
    let started = Cell::new(None);
    on_tick(move |now| {
        let start = started.get().unwrap_or(now);
        started.set(Some(start));
        let part = ((now - start) / time).min(1.0);
        // Fast at first, and slower towards the end.
        apply(1.0 - (1.0 - part).powi(3));
        part < 1.0
    });
}

/// Keeps how an element is moved, turned and faded up to date.
pub(super) fn follow_look(item: &Rc<Item>, frame: &Frame) {
    let Some(view) = item.view() else { return };
    type Part = fn(&mut Look) -> &mut f64;
    let parts: [(&Option<Prop<f64>>, Part); 5] = [
        (&frame.offset_x, |look| &mut look.x),
        (&frame.offset_y, |look| &mut look.y),
        (&frame.scale, |look| &mut look.scale),
        (&frame.rotate, |look| &mut look.turn),
        (&frame.flip, |look| &mut look.flip),
    ];
    // Each value ends its own movement and not those of the others.
    for (value, part_of) in parts {
        let Some(value) = value else { continue };
        let (item, animate, view) = (item.clone(), frame.animate, view.clone());
        let turns = Rc::new(Cell::new(0_u64));
        value.bind(move |value| {
            let own = turns.get() + 1;
            turns.set(own);
            let (item, turns, mut before) = (item.clone(), turns.clone(), item.look.get());
            let from = *part_of(&mut before);
            tween(&view, animate, move |part| {
                if turns.get() == own {
                    let mut look = item.look.get();
                    *part_of(&mut look) = from + (value - from) * part;
                    item.look.set(look);
                    item.moved();
                }
            });
        });
    }
    if let Some(opacity) = &frame.opacity {
        let (item, animate, view) = (item.clone(), frame.animate, view.clone());
        let turns = Rc::new(Cell::new(0_u64));
        opacity.bind(move |opacity| {
            let own = turns.get() + 1;
            turns.set(own);
            let (item, turns, before) = (item.clone(), turns.clone(), item.opacity());
            tween(&view, animate, move |part| {
                if turns.get() == own {
                    item.set_opacity(before + (opacity - before) * part);
                }
            });
        });
    }
    if let Some(appear) = frame.appear {
        come_in(item, &view, appear, frame.animate.unwrap_or(APPEAR_TIME));
    }
    if let Some(time) = &frame.spin {
        repeat(item, time, |item, part| {
            item.look.set(Look { turn: part * 360.0, ..item.look.get() });
            item.moved();
        });
    }
    if let Some(time) = &frame.pulse {
        /// How much of a view is left in between.
        const LOW: f64 = 0.35;
        repeat(item, time, |item, part| {
            let low = (1.0 - (part * std::f64::consts::TAU).cos()) / 2.0;
            item.set_opacity(1.0 - low * (1.0 - LOW));
        });
    }
}

/// Lets an element come on screen, once it is there.
fn come_in(item: &Rc<Item>, view: &UIElement, appear: Appear, time: f64) {
    let (solid, after) = (item.opacity(), item.look.get());
    item.look.set(after.hidden(appear));
    item.set_opacity(0.0);
    item.moved();
    let (own, is_new) = (Rc::downgrade(item), Cell::new(true));
    super::on_loaded(&base::<FrameworkElement>(view), move || {
        let Some(item) = own.upgrade().filter(|_| is_new.replace(false)) else { return };
        let Some(view) = item.view() else { return };
        let before = after.hidden(appear);
        tween(&view, Some(time), move |part| {
            item.look.set(before.towards(after, part));
            item.set_opacity(solid * part);
            item.moved();
        });
    });
}

/// Calls `apply` with 0 to 1 again and again, once in `time` milliseconds, until that is 0.
fn repeat(item: &Rc<Item>, time: &Prop<f64>, apply: fn(&Item, f64)) {
    let running: Rc<Cell<Option<u64>>> = Rc::default();
    let own = running.clone();
    on_cleanup(move || own.take().into_iter().for_each(end_tick));
    let item = item.clone();
    time.bind(move |time| {
        running.take().into_iter().for_each(end_tick);
        if time <= 0.0 || !moves() {
            return apply(&item, 0.0);
        }
        let own = Rc::downgrade(&item);
        running.set(Some(on_tick(move |now| {
            let Some(item) = own.upgrade() else { return false };
            apply(&item, (now % time) / time);
            true
        })));
    });
}
