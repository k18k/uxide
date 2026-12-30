//! What a container can have besides its children: a look, and what the pointer and the keyboard do.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use windows_core::Interface;

use super::bindings::{HoldingState, ManipulationModes, PointerRoutedEventArgs, UIElement, VirtualKey};
use super::boxes::{Arrangement, BoxView};
use super::motion::tween;
use super::{Here, did, host_window, is_held, keep, look};
use crate::gradient::Fill;
use crate::platform::{guard, platform};
use crate::reactive::effect;
use crate::view::{Color, Drag, Edges, Pinch, Prop};

/// What a container element asks for besides its children.
pub(super) struct Surface<'a> {
    pub background: &'a Option<Prop<Fill>>,
    pub corners: (f64, f64),
    pub borders: Edges,
    pub border_color: &'a Option<Prop<Color>>,
    pub shadow: f64,
    pub animate: Option<f64>,
    pub animate_layout: Option<f64>,
    pub on_click: &'a Option<Rc<dyn Fn()>>,
    pub disabled: &'a Option<Prop<bool>>,
    pub on_long_press: &'a Option<Rc<dyn Fn()>>,
    pub on_drag: &'a Option<Rc<dyn Fn(Drag)>>,
    pub on_pinch: &'a Option<Rc<dyn Fn(Pinch)>>,
}

thread_local! {
    /// The containers with `on_click`, by the address of their panel.
    static BUTTONS: RefCell<HashMap<usize, Rc<dyn Fn()>>> = RefCell::default();
}

fn address(view: &UIElement) -> usize {
    view.as_raw() as usize
}

/// Lets a view hear the pointer where it is empty.
pub(super) fn feel(view: &UIElement) {
    if let Ok(panel) = view.cast::<super::bindings::Panel>()
        && panel.Background().is_err()
    {
        did(panel.SetBackground(&look::nothing()));
    }
}

/// Whether a container does something when it is clicked.
pub(super) fn is_button(view: &UIElement) -> bool {
    BUTTONS.with_borrow(|all| all.contains_key(&address(view)))
}

/// Clicks a container, for a screen reader and for tests.
pub(super) fn click(view: &UIElement) -> bool {
    let run = BUTTONS.with_borrow(|all| all.get(&address(view)).cloned());
    let is_usable = did(view.IsTabStop());
    run.filter(|_| is_usable).inspect(|run| guard(|| run())).is_some()
}

pub(super) fn surface(arrangement: Arrangement, settings: Surface) -> BoxView {
    let native = BoxView::new(arrangement);
    native.glide_for(settings.animate_layout);
    native.set_corners(settings.corners);
    if settings.shadow > 0.0 {
        native.set_shadow(settings.shadow);
    }
    if let Some(background) = settings.background.clone() {
        let (target, animate) = (native.clone(), settings.animate);
        let (turns, shown) = (Rc::new(Cell::new(0_u64)), Rc::new(Cell::new(None)));
        effect(move || {
            let own = turns.get() + 1;
            turns.set(own);
            let fill = background.current();
            let Fill::Color(color) = fill else {
                shown.set(None);
                return target.set_ground(&look::fill(&fill, 1.0));
            };
            let after = look::color(color);
            // Only from one color to another there is something in between.
            let (Some(before), Some(_)) = (shown.replace(Some(after)), animate) else {
                return target.set_ground(&look::solid(after));
            };
            let (view, target, turns) = (target.element(), target.clone(), turns.clone());
            tween(&view, animate, move |part| {
                if turns.get() == own {
                    target.set_ground(&look::solid(look::between(before, after, part)));
                }
            });
        });
    }
    if settings.borders != Edges::default() {
        native.set_borders(settings.borders);
        let color = settings.border_color.clone().unwrap_or(Prop::Static(Color::Separator));
        let target = native.cover().clone();
        effect(move || did(target.SetBorderBrush(&look::brush(color.current()))));
    }
    if let Some(on_click) = settings.on_click.clone() {
        clickable(&native, on_click);
    }
    if let (Some(disabled), true) = (settings.disabled, settings.on_click.is_some()) {
        let target = native.element();
        disabled.bind(move |disabled| did(target.SetIsTabStop(!disabled)));
    }
    if let Some(held) = settings.on_long_press.clone() {
        holdable(&native, held);
    }
    if let Some(dragged) = settings.on_drag.clone() {
        draggable(&native, dragged);
    }
    if let Some(pinched) = settings.on_pinch.clone() {
        pinchable(&native, pinched);
    }
    native
}

/// Makes a container a button, for the pointer and for the keyboard. One that is disabled cannot
/// have the focus, and that is how the handlers know.
fn clickable(native: &BoxView, on_click: Rc<dyn Fn()>) {
    native.feel();
    let view = native.element();
    did(view.SetIsTabStop(true));
    did(view.SetUseSystemFocusVisuals(true));
    let id = address(&view);
    BUTTONS.with_borrow_mut(|all| all.insert(id, on_click));
    crate::reactive::on_cleanup(move || {
        let _ = BUTTONS.try_with(|all| all.borrow_mut().remove(&id));
    });
    let press = |pressed: bool| {
        let own = Here::new(native.downgrade());
        move || {
            guard(|| {
                if let Some(own) = own.upgrade() {
                    own.press(pressed && did(own.element().IsTabStop()));
                }
            });
        }
    };
    let (down, up, gone, lost) = (press(true), press(false), press(false), press(false));
    keep(did(view.PointerPressed(move |_, _| down())));
    keep(did(view.PointerReleased(move |_, _| up())));
    keep(did(view.PointerCanceled(move |_, _| gone())));
    keep(did(view.PointerCaptureLost(move |_, _| lost())));
    let cover = native.cover().clone();
    let shade = |shows: bool| {
        let own = Here::new((did(cover.downgrade()), native.downgrade()));
        move || {
            guard(|| {
                let (Some(cover), Some(native)) = (own.0.upgrade(), own.1.upgrade()) else { return };
                let is_usable = did(native.element().IsTabStop());
                // What tells that a click here does something.
                const SHADE: f64 = 0.06;
                let brush = if shows && is_usable { look::brush(Color::Text.alpha(SHADE)) } else { look::nothing() };
                did(cover.SetBackground(&brush));
                if !shows {
                    native.press(false);
                }
            });
        }
    };
    let (enter, leave) = (shade(true), shade(false));
    keep(did(view.PointerEntered(move |_, _| enter())));
    keep(did(view.PointerExited(move |_, _| leave())));
    let own = Here::new(native.downgrade());
    keep(did(view.Tapped(move |_, tap| {
        guard(|| {
            let (Some(own), Some(tap)) = (own.upgrade(), tap.as_ref()) else { return };
            // A tap belongs to the innermost element that wants it.
            if !did(tap.Handled()) && click(&own.element()) {
                did(tap.SetHandled(true));
            }
        });
    })));
    let own = Here::new(native.downgrade());
    keep(did(view.KeyDown(move |_, key| {
        guard(|| {
            let (Some(own), Some(key)) = (own.upgrade(), key.as_ref()) else { return };
            // Not for a field inside of it.
            let from = did(key.cast::<super::bindings::RoutedEventArgs>().and_then(|key| key.OriginalSource()));
            let is_own = from.cast::<UIElement>().is_ok_and(|from| from == own.element());
            if is_own && matches!(did(key.Key()), VirtualKey::Enter | VirtualKey::Space) {
                did(key.SetHandled(true));
                click(&own.element());
            }
        });
    })));
}

/// Held for long with a finger, or the right button of a mouse.
fn holdable(native: &BoxView, held: Rc<dyn Fn()>) {
    native.feel();
    let view = native.element();
    let (own, right) = (Here::new(held.clone()), Here::new(held));
    // A finger that is lifted after this is a click with the right button for WinUI.
    let was_held = Rc::new(Cell::new(false));
    let (sets, reads) = (Here::new(was_held.clone()), Here::new(was_held));
    keep(did(view.Holding(move |_, hold| {
        guard(|| {
            let Some(hold) = hold.as_ref() else { return };
            did(hold.SetHandled(true));
            if did(hold.HoldingState()) == HoldingState::Started {
                sets.set(true);
                own();
            }
        });
    })));
    keep(did(view.RightTapped(move |_, tap| {
        guard(|| {
            let Some(tap) = tap.as_ref().filter(|tap| !did(tap.Handled())) else { return };
            did(tap.SetHandled(true));
            if !reads.replace(false) {
                right();
            }
        });
    })));
}

/// Where the pointer is in the window. The container may follow it, so its own place would not do.
fn place(event: &PointerRoutedEventArgs) -> Option<(f64, f64)> {
    let point = did(did(event.GetCurrentPoint(&host_window()?)).Position());
    Some((point.x.into(), point.y.into()))
}

fn draggable(native: &BoxView, dragged: Rc<dyn Fn(Drag)>) {
    /// Less than this is a click.
    const SLOP: f64 = 6.0;
    native.feel();
    let view = native.element();
    // Otherwise a finger would scroll what is around it.
    did(view.SetManipulationMode(ManipulationModes::None));
    /// Where it began, and whether it is more than a click.
    type State = Rc<Cell<Option<((f64, f64), bool)>>>;
    let state: State = Rc::default();
    let own = Here::new(state.clone());
    keep(did(view.PointerPressed(move |_, event| {
        guard(|| {
            let Some(event) = event.as_ref().filter(|event| !did(event.Handled())) else { return };
            let point = did(did(event.GetCurrentPoint(None::<&UIElement>)).Properties());
            if did(point.IsLeftButtonPressed()) {
                own.set(place(event).map(|start| (start, false)));
            }
        });
    })));
    let own = Here::new((state.clone(), native.downgrade(), dragged.clone()));
    keep(did(view.PointerMoved(move |_, event| {
        guard(|| {
            let (state, native, run) = &*own;
            let (Some(event), Some((start, was_drag))) = (event.as_ref(), state.get()) else { return };
            let Some(now) = place(event) else { return };
            let (x, y) = (now.0 - start.0, now.1 - start.1);
            if !was_drag && x.hypot(y) <= SLOP {
                return;
            }
            if !was_drag && let Some(native) = native.upgrade() {
                // Now the pointer belongs to this one, also when it leaves.
                did(native.element().CapturePointer(&did(event.Pointer())));
                native.press(false);
            }
            state.set(Some((start, true)));
            did(event.SetHandled(true));
            run(Drag { x, y, done: false });
        });
    })));
    type End = Here<(State, Rc<dyn Fn(Drag)>)>;
    let end = |own: End| {
        move |event: Option<&PointerRoutedEventArgs>| {
            guard(|| {
                let (Some(event), Some((start, true))) = (event, own.0.take()) else { return };
                let now = place(event).unwrap_or(start);
                own.1(Drag { x: now.0 - start.0, y: now.1 - start.1, done: true });
            });
        }
    };
    let up = end(Here::new((state.clone(), dragged.clone())));
    keep(did(view.PointerReleased(move |_, event| up(event.as_ref()))));
    let lost = end(Here::new((state, dragged)));
    keep(did(view.PointerCaptureLost(move |_, event| lost(event.as_ref()))));
}

/// Two fingers, or the wheel of a mouse with Ctrl as in a browser. The wheel ends when it rests.
fn pinchable(native: &BoxView, pinched: Rc<dyn Fn(Pinch)>) {
    native.feel();
    let view = native.element();
    did(view.SetManipulationMode(ManipulationModes::Scale));
    let run = Here::new(pinched.clone());
    keep(did(view.ManipulationDelta(move |_, event| {
        guard(|| {
            if let Some(event) = event.as_ref() {
                run(Pinch { scale: did(event.Cumulative()).scale.into(), done: false });
            }
        });
    })));
    let run = Here::new(pinched.clone());
    keep(did(view.ManipulationCompleted(move |_, event| {
        guard(|| {
            if let Some(event) = event.as_ref() {
                run(Pinch { scale: did(event.Cumulative()).scale.into(), done: true });
            }
        });
    })));
    let own = Here::new((Rc::new(Cell::new(1.0)), Rc::new(Cell::new(0_u64)), pinched));
    keep(did(view.PointerWheelChanged(move |_, event| {
        guard(|| {
            let Some(event) = event.as_ref().filter(|_| is_held(VirtualKey::Control)) else { return };
            did(event.SetHandled(true));
            let point = did(did(event.GetCurrentPoint(None::<&UIElement>)).Properties());
            /// What one notch of a wheel is for Windows.
            const NOTCH: f64 = 120.0;
            let by = f64::from(did(point.MouseWheelDelta())) / NOTCH;
            let (scale, turn, run) = (own.0.clone(), own.1.clone(), own.2.clone());
            scale.set(scale.get() * (1.0 + by * 0.1).max(0.1));
            turn.set(turn.get() + 1);
            run(Pinch { scale: scale.get(), done: false });
            let now = turn.get();
            platform().timeout(
                200,
                Box::new(move || {
                    if turn.get() == now {
                        run(Pinch { scale: scale.replace(1.0), done: true });
                    }
                }),
            );
        });
    })));
}
