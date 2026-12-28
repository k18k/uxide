//! How widgets are moved, turned and faded, and how that takes time.

use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{glib, graphene, gsk};

use super::boxes::Item;
use crate::platform::guard;
use crate::reactive::on_cleanup;
use crate::view::{Appear, Frame, Prop};

/// How long an element takes to appear, unless it says otherwise.
pub(super) const APPEAR_TIME: f64 = 250.0;

/// Where a widget is drawn, compared to its place.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Look {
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

    /// Adds this to the transform that puts a widget to its place.
    pub fn transform(self, place: gsk::Transform, width: i32, height: i32) -> Option<gsk::Transform> {
        if self == Look::default() {
            return Some(place);
        }
        let (across, down) = (width as f32 / 2.0, height as f32 / 2.0);
        let mut moved = place.translate(&graphene::Point::new(self.x as f32 + across, self.y as f32 + down));
        if self.flip != 0.0 {
            /// How far away the eye is, in points.
            const DISTANCE: f32 = 800.0;
            moved = moved.perspective(DISTANCE).rotate_3d(self.flip as f32, &graphene::Vec3::y_axis());
        }
        // Nothing can be drawn at the size 0.
        let scale = if self.scale.abs() < 0.0001 { 0.0001 } else { self.scale } as f32;
        Some(moved.rotate(self.turn as f32).scale(scale, scale).translate(&graphene::Point::new(-across, -down)))
    }
}

/// Whether the user wants things to move.
fn moves() -> bool {
    gtk4::Settings::default().is_none_or(|settings| settings.is_gtk_enable_animations())
}

/// Calls `apply` with 0 to 1 while `time` passes, always with 1 at the end. At once without a time,
/// for a widget that nobody sees, and for people who want less motion.
pub(super) fn tween(on: &gtk4::Widget, time: Option<f64>, apply: impl Fn(f64) + 'static) {
    let Some(time) = time.filter(|time| *time > 0.0 && on.is_mapped() && moves()) else {
        return apply(1.0);
    };
    let started = std::cell::Cell::new(None);
    let ended = Rc::new(std::cell::Cell::new(false));
    let apply = Rc::new(apply);
    let (own, is_over) = (apply.clone(), ended.clone());
    on.add_tick_callback(move |_, clock| {
        if is_over.get() {
            return glib::ControlFlow::Break;
        }
        let now = clock.frame_time() as f64 / 1000.0;
        let start = started.get().unwrap_or(now);
        started.set(Some(start));
        let part = ((now - start) / time).min(1.0);
        // Fast at first, and slower towards the end.
        guard(|| own(1.0 - (1.0 - part).powi(3)));
        if part < 1.0 {
            return glib::ControlFlow::Continue;
        }
        is_over.set(true);
        glib::ControlFlow::Break
    });
    // A widget that is hidden meanwhile gets no more ticks, and has to end up right too.
    glib::timeout_add_local_once(std::time::Duration::from_millis(time as u64 + 100), move || {
        if !ended.replace(true) {
            guard(|| apply(1.0));
        }
    });
}

/// Keeps how an element is moved, turned and faded up to date.
pub(super) fn follow_look(item: &Rc<Item>, frame: &Frame) {
    type Set = fn(&mut Look, f64);
    let parts: [(&Option<Prop<f64>>, Set); 5] = [
        (&frame.offset_x, |look, value| look.x = value),
        (&frame.offset_y, |look, value| look.y = value),
        (&frame.scale, |look, value| look.scale = value),
        (&frame.rotate, |look, value| look.turn = value),
        (&frame.flip, |look, value| look.flip = value),
    ];
    // Each value ends its own movement and not those of the others.
    for (value, set) in parts {
        let Some(value) = value else { continue };
        let (item, animate) = (item.clone(), frame.animate);
        let turns = Rc::new(std::cell::Cell::new(0_u64));
        value.bind(move |value| {
            let own = turns.get() + 1;
            turns.set(own);
            let (item, turns, before) = (item.clone(), turns.clone(), item.look.get());
            let mut after = before;
            set(&mut after, value);
            let widget = item.widget.clone();
            tween(&widget, animate, move |part| {
                if turns.get() == own {
                    let mut look = item.look.get();
                    let between = before.towards(after, part);
                    // Only the one value, whatever else has changed since.
                    let only = |from: f64, to: f64, now: &mut f64, new: f64| {
                        if from != to {
                            *now = new;
                        }
                    };
                    only(before.x, after.x, &mut look.x, between.x);
                    only(before.y, after.y, &mut look.y, between.y);
                    only(before.scale, after.scale, &mut look.scale, between.scale);
                    only(before.turn, after.turn, &mut look.turn, between.turn);
                    only(before.flip, after.flip, &mut look.flip, between.flip);
                    item.look.set(look);
                    item.moved();
                }
            });
        });
    }
    if let Some(opacity) = &frame.opacity {
        let (widget, animate) = (item.widget.clone(), frame.animate);
        let turns = Rc::new(std::cell::Cell::new(0_u64));
        opacity.bind(move |opacity| {
            let own = turns.get() + 1;
            turns.set(own);
            let (target, turns, before) = (widget.clone(), turns.clone(), widget.opacity());
            tween(&widget, animate, move |part| {
                if turns.get() == own {
                    target.set_opacity(before + (opacity - before) * part);
                }
            });
        });
    }
    if let Some(appear) = frame.appear {
        come_in(item, appear, frame.animate.unwrap_or(APPEAR_TIME));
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
            item.widget.set_opacity(1.0 - low * (1.0 - LOW));
        });
    }
}

/// Lets an element come on screen, once it is there.
fn come_in(item: &Rc<Item>, appear: Appear, time: f64) {
    let (solid, after) = (item.widget.opacity(), item.look.get());
    item.look.set(after.hidden(appear));
    item.widget.set_opacity(0.0);
    let (own, is_new) = (Rc::downgrade(item), std::cell::Cell::new(true));
    item.widget.connect_map(move |widget| {
        let Some(item) = own.upgrade().filter(|_| is_new.replace(false)) else { return };
        let before = after.hidden(appear);
        tween(widget, Some(time), move |part| {
            item.look.set(before.towards(after, part));
            item.widget.set_opacity(solid * part);
            item.moved();
        });
    });
}

/// Calls `apply` with 0 to 1 again and again, once in `time` milliseconds, until that is 0.
fn repeat(item: &Rc<Item>, time: &Prop<f64>, apply: fn(&Item, f64)) {
    let running: Rc<std::cell::RefCell<Option<gtk4::TickCallbackId>>> = Rc::default();
    let own = running.clone();
    on_cleanup(move || {
        if let Some(tick) = own.take() {
            tick.remove();
        }
    });
    let item = item.clone();
    time.bind(move |time| {
        if let Some(tick) = running.take() {
            tick.remove();
        }
        if time <= 0.0 || !moves() {
            return apply(&item, 0.0);
        }
        let own = Rc::downgrade(&item);
        let tick = item.widget.add_tick_callback(move |_, clock| {
            let Some(item) = own.upgrade() else { return glib::ControlFlow::Break };
            let now = clock.frame_time() as f64 / 1000.0;
            guard(|| apply(&item, (now % time) / time));
            glib::ControlFlow::Continue
        });
        running.replace(Some(tick));
    });
}
