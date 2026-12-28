//! The controls with widgets of GTK. They get closures of the app and nothing written as text.

use std::cell::Cell;
use std::rc::Rc;

use uxide::linux::gtk4;

use gtk4::prelude::*;
use gtk4::{gdk, glib};

use crate::platform::guard;
use crate::reactive::effect;

/// What one of the controls for choosing shows now.
pub(super) struct Choice {
    pub titles: Vec<String>,
    pub picked: Option<usize>,
    pub disabled: bool,
}

/// What a control asks for what it shows; inside an effect it hears of changes.
pub(super) type Now<T> = Rc<dyn Fn() -> T>;
/// Runs with what the user has picked.
pub(super) type Told<T> = Rc<dyn Fn(T)>;
/// Runs with the number, and whether the user has let go.
pub(super) type Moved = Rc<dyn Fn(f64, bool)>;

/// What a slider shows now.
pub(super) struct Range {
    pub value: f64,
    pub min: f64,
    pub max: f64,
    pub disabled: bool,
}

pub(super) fn slider(step: f64, now: Now<Range>, moved: Moved) -> gtk4::Widget {
    let native = gtk4::Scale::new(gtk4::Orientation::Horizontal, None::<&gtk4::Adjustment>);
    native.set_draw_value(false);
    native.set_hexpand(true);
    // Set while the app changes it, which is not the user.
    let quiet = Rc::new(Cell::new(false));
    let shown = Rc::new(Cell::new(f64::NAN));
    let (target, own, last) = (native.clone(), quiet.clone(), shown.clone());
    effect(move || {
        let Range { value, min, max, disabled } = now();
        own.set(true);
        target.set_range(min, max.max(min + f64::EPSILON));
        let by = if step > 0.0 { step } else { (max - min) / 100.0 };
        target.set_increments(by, by * 10.0);
        target.set_value(value);
        target.set_sensitive(!disabled);
        last.set(target.value());
        own.set(false);
    });
    let is_held = Rc::new(Cell::new(false));
    let (held, tell) = (is_held.clone(), moved.clone());
    native.connect_value_changed(move |native| {
        // GTK begins this signal again when the value changes during it.
        if quiet.get() || native.value() == shown.get() {
            return;
        }
        // The arrows of the keyboard move and let go at once.
        guard(|| tell(native.value(), !held.get()));
        if step > 0.0 {
            // Back to the step, also when that is where it was before.
            quiet.set(true);
            native.set_value(shown.get());
            quiet.set(false);
        }
    });
    let press = gtk4::EventControllerLegacy::new();
    // Before the slider itself, which takes the event.
    press.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let target = native.downgrade();
    press.connect_event(move |_, event| {
        match event.event_type() {
            gdk::EventType::ButtonPress | gdk::EventType::TouchBegin => is_held.set(true),
            gdk::EventType::ButtonRelease | gdk::EventType::TouchEnd | gdk::EventType::TouchCancel => {
                if is_held.replace(false)
                    && let Some(target) = target.upgrade()
                {
                    let moved = moved.clone();
                    // After the last movement.
                    glib::idle_add_local_once(move || guard(|| moved(target.value(), true)));
                }
            }
            _ => {}
        }
        glib::Propagation::Proceed
    });
    native.add_controller(press);
    native.upcast()
}

pub(super) fn select(placeholder: &str, now: Now<Choice>, pick: Told<usize>) -> gtk4::Widget {
    let native = gtk4::DropDown::from_strings(&[]);
    let (quiet, has_hint) = (Rc::new(Cell::new(false)), Rc::new(Cell::new(false)));
    let (target, own, hint, words) = (native.clone(), quiet.clone(), has_hint.clone(), placeholder.to_string());
    let shown = std::cell::RefCell::new(None);
    effect(move || {
        let Choice { mut titles, picked, disabled } = now();
        // A list of GTK has no place for a hint, so it is the first entry until something is chosen.
        let needs_hint = picked.is_none();
        if needs_hint {
            titles.insert(0, words.clone());
        }
        own.set(true);
        hint.set(needs_hint);
        if shown.borrow().as_ref() != Some(&titles) {
            let texts: Vec<&str> = titles.iter().map(String::as_str).collect();
            target.set_model(Some(&gtk4::StringList::new(&texts)));
            shown.replace(Some(titles));
        }
        target.set_selected(picked.unwrap_or(0) as u32);
        target.set_sensitive(!disabled);
        own.set(false);
    });
    native.connect_selected_notify(move |native| {
        let position = native.selected();
        let first = u32::from(has_hint.get());
        if !quiet.get() && position != gtk4::INVALID_LIST_POSITION && position >= first {
            let pick = pick.clone();
            // The list is still closing, and the app may change what is in it.
            glib::idle_add_local_once(move || guard(|| pick((position - first) as usize)));
        }
    });
    native.upcast()
}

/// Buttons of which one is pressed in: beside each other, or below each other with a dot.
pub(super) fn group(is_segments: bool, now: Now<Choice>, pick: Told<usize>) -> gtk4::Widget {
    let direction = if is_segments { gtk4::Orientation::Horizontal } else { gtk4::Orientation::Vertical };
    let native = gtk4::Box::builder()
        .orientation(direction)
        .spacing(if is_segments { 0 } else { 6 })
        .homogeneous(is_segments)
        .accessible_role(gtk4::AccessibleRole::RadioGroup)
        .build();
    if is_segments {
        native.add_css_class("linked");
    }
    let quiet = Rc::new(Cell::new(false));
    let target = native.clone();
    let shown = std::cell::RefCell::new((Vec::new(), Vec::<gtk4::Widget>::new()));
    effect(move || {
        let Choice { titles, picked, disabled } = now();
        quiet.set(true);
        let mut shown = shown.borrow_mut();
        if shown.0 != titles {
            shown.1.drain(..).for_each(|old| target.remove(&old));
            let mut first: Option<gtk4::Widget> = None;
            for (position, title) in titles.iter().enumerate() {
                let (quiet, pick) = (quiet.clone(), pick.clone());
                let chosen = move |active: bool| {
                    if active && !quiet.get() {
                        let pick = pick.clone();
                        glib::idle_add_local_once(move || guard(|| pick(position)));
                    }
                };
                let button: gtk4::Widget = if is_segments {
                    let button = gtk4::ToggleButton::with_label(title);
                    button.set_group(first.as_ref().and_then(|first| first.downcast_ref::<gtk4::ToggleButton>()));
                    button.connect_toggled(move |button| chosen(button.is_active()));
                    button.upcast()
                } else {
                    let button = gtk4::CheckButton::with_label(title);
                    // A group of its own also for a single one: that makes a dot of the check mark.
                    let other = first.as_ref().and_then(|first| first.downcast_ref::<gtk4::CheckButton>());
                    let alone = gtk4::CheckButton::new();
                    button.set_group(Some(other.unwrap_or(&alone)));
                    button.connect_toggled(move |button| chosen(button.is_active()));
                    button.upcast()
                };
                target.append(&button);
                first.get_or_insert_with(|| button.clone());
                shown.1.push(button);
            }
            shown.0 = titles;
        }
        for (position, button) in shown.1.iter().enumerate() {
            button.set_property("active", picked == Some(position));
        }
        target.set_sensitive(!disabled);
        quiet.set(false);
    });
    native.upcast()
}

/// Returns the text, whether it is on, and whether it is disabled.
pub(super) type Checked = Now<(String, bool, bool)>;

pub(super) fn checkbox(now: Checked, set: Told<bool>) -> gtk4::Widget {
    let native = gtk4::CheckButton::new();
    let quiet = Rc::new(Cell::new(false));
    let (target, own) = (native.clone(), quiet.clone());
    effect(move || {
        let (title, checked, disabled) = now();
        own.set(true);
        target.set_label((!title.is_empty()).then_some(title.as_str()));
        target.set_active(checked);
        target.set_sensitive(!disabled);
        own.set(false);
    });
    native.connect_toggled(move |native| {
        if !quiet.get() {
            guard(|| set(native.is_active()));
        }
    });
    native.upcast()
}

/// `None` is for something of which nobody knows how long it takes.
pub(super) fn progress(now: Now<Option<f64>>) -> gtk4::Widget {
    let native = gtk4::ProgressBar::builder().valign(gtk4::Align::Center).build();
    let moving = Rc::new(Cell::new(false));
    let (target, own) = (native.clone(), moving.clone());
    effect(move || {
        let value = now();
        if let Some(value) = value {
            target.set_fraction(value);
        }
        let begins = value.is_none() && !own.replace(value.is_none());
        if begins {
            let (target, own) = (target.downgrade(), own.clone());
            glib::timeout_add_local(std::time::Duration::from_millis(80), move || match target.upgrade() {
                Some(target) if own.get() => {
                    target.pulse();
                    glib::ControlFlow::Continue
                }
                _ => glib::ControlFlow::Break,
            });
        }
    });
    crate::reactive::on_cleanup(move || moving.set(false));
    native.upcast()
}
