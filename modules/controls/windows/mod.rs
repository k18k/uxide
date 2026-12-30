//! The controls of WinUI. They get closures of the app and nothing written as text.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use windows_core::{EventRevoker, IInspectable, Interface};

use super::{Checked, Choice, Moved, Now, Range, Told};
use crate::layout::{Flow, Wish};
use crate::platform::guard;
use crate::reactive::effect;
use crate::view::Color;
use crate::windows::bindings::{
    ButtonBase, CheckBox, ComboBox, ContentControl, Control, FrameworkElement, ProgressBar, RadioButtons, RangeBase,
    Selector, Slider, ToggleButton, UIElement,
};
use crate::windows::boxes::{Arrangement, BoxView, Item, view};
use crate::windows::{Here, base, did, keep, look, soon, text_of};

pub(super) fn slider(step: f64, now: Now<Range>, moved: Moved) -> UIElement {
    let native = did(Slider::new());
    let range: RangeBase = base(&native);
    look::color_slider(&base(&native));
    // Set while the app changes it, which is not the user.
    let quiet = Rc::new(Cell::new(false));
    let (target, own) = (native.clone(), quiet.clone());
    effect(move || {
        let Range { value, min, max, disabled } = now();
        let range: RangeBase = base(&target);
        own.set(true);
        // The largest first: it must not be under the smallest.
        did(range.SetMaximum(max.max(min)));
        did(range.SetMinimum(min));
        // WinUI moves in steps of 1 unless told otherwise.
        let by = if step > 0.0 { step } else { (max - min) / 100.0 };
        did(target.SetStepFrequency(if step > 0.0 { step } else { ((max - min) / 1000.0).max(f64::EPSILON) }));
        did(range.SetSmallChange(by));
        did(range.SetLargeChange(by * 10.0));
        did(range.SetValue(value));
        did(base::<Control>(&range).SetIsEnabled(!disabled));
        own.set(false);
    });
    let own = Here::new((did(native.downgrade()), quiet, moved.clone()));
    keep(did(range.ValueChanged(move |_, _| {
        guard(|| {
            let Some(native) = own.0.upgrade().filter(|_| !own.1.get()) else { return };
            // The pointer holds it. The arrows of the keyboard move and let go at once.
            // With nothing that holds it there is no list either.
            let held = base::<UIElement>(&native).PointerCaptures();
            let is_held = held.is_ok_and(|held| held.into_iter().next().is_some());
            (own.2)(did(base::<RangeBase>(&native).Value()), !is_held);
        });
    })));
    let own = Here::new((did(native.downgrade()), moved));
    let element: UIElement = base(&native);
    keep(did(element.PointerCaptureLost(move |_, _| {
        guard(|| {
            if let Some(native) = own.0.upgrade() {
                (own.1)(did(base::<RangeBase>(&native).Value()), true);
            }
        });
    })));
    element
}

/// The texts as WinUI wants what is in a list.
fn list(titles: &[String]) -> IInspectable {
    let texts = titles.iter().map(|title| Some(text_of(title))).collect();
    // SAFETY: only this thread and WinUI on it use the list, and it holds nothing but texts.
    base(&unsafe { windows_collections::IObservableVector::<IInspectable>::from_unchecked(texts) })
}

fn position(picked: Option<usize>) -> i32 {
    picked.map_or(-1, |picked| picked as i32)
}

/// Tells of a choice of the user, once the control is done with it: the app may change what is in it.
fn tell(picked: i32, shown: &Cell<i32>, pick: &Told<usize>) {
    if picked >= 0 && shown.replace(picked) != picked {
        let pick = pick.clone();
        soon(move || pick(picked as usize));
    }
}

pub(super) fn select(placeholder: &str, now: Now<Choice>, pick: Told<usize>) -> UIElement {
    let native = did(ComboBox::new());
    did(native.SetPlaceholderText(placeholder));
    crate::windows::elements::stretch(&native);
    let choice: Selector = base(&native);
    let (shown, titles_shown, quiet) = (Rc::new(Cell::new(-1)), RefCell::new(None), Rc::new(Cell::new(false)));
    let (target, own, still) = (choice.clone(), shown.clone(), quiet.clone());
    effect(move || {
        let Choice { titles, picked, disabled } = now();
        still.set(true);
        if titles_shown.borrow().as_ref() != Some(&titles) {
            did(base::<crate::windows::bindings::ItemsControl>(&target).SetItemsSource(&list(&titles)));
            titles_shown.replace(Some(titles));
        }
        own.set(position(picked));
        did(target.SetSelectedIndex(position(picked)));
        did(base::<Control>(&target).SetIsEnabled(!disabled));
        still.set(false);
    });
    let own = Here::new((did(choice.downgrade()), shown, quiet, pick));
    keep(did(choice.SelectionChanged(move |_, _| {
        guard(|| {
            if let Some(choice) = own.0.upgrade().filter(|_| !own.2.get()) {
                tell(did(choice.SelectedIndex()), &own.1, &own.3);
            }
        });
    })));
    base(&native)
}

/// Buttons of which one is pressed in: beside each other, or below each other with a dot.
pub(super) fn group(is_segments: bool, now: Now<Choice>, pick: Told<usize>) -> UIElement {
    if is_segments { segments(now, pick) } else { dots(now, pick) }
}

fn dots(now: Now<Choice>, pick: Told<usize>) -> UIElement {
    let native = did(RadioButtons::new());
    look::color_choice(&base(&native));
    let (shown, titles_shown, quiet) = (Rc::new(Cell::new(-1)), RefCell::new(None), Rc::new(Cell::new(false)));
    let (target, own, still) = (native.clone(), shown.clone(), quiet.clone());
    effect(move || {
        let Choice { titles, picked, disabled } = now();
        still.set(true);
        if titles_shown.borrow().as_ref() != Some(&titles) {
            did(target.SetItemsSource(&list(&titles)));
            titles_shown.replace(Some(titles));
        }
        own.set(position(picked));
        did(target.SetSelectedIndex(position(picked)));
        did(base::<Control>(&target).SetIsEnabled(!disabled));
        still.set(false);
    });
    let own = Here::new((did(native.downgrade()), shown, quiet, pick));
    keep(did(native.SelectionChanged(move |_, _| {
        guard(|| {
            if let Some(native) = own.0.upgrade().filter(|_| !own.2.get()) {
                tell(did(native.SelectedIndex()), &own.1, &own.3);
            }
        });
    })));
    base(&native)
}

/// WinUI has no control for it, so these are its toggle buttons, all with the same width.
fn segments(now: Now<Choice>, pick: Told<usize>) -> UIElement {
    let native = BoxView::new(Arrangement::Flow(Flow { horizontal: true, gap: 2.0, ..Flow::column() }));
    let target = native.clone();
    type Buttons = (Vec<String>, Vec<(ToggleButton, EventRevoker)>);
    let shown: RefCell<Buttons> = RefCell::default();
    let chosen: Rc<Cell<Option<usize>>> = Rc::default();
    effect(move || {
        let Choice { titles, picked, disabled } = now();
        chosen.set(picked);
        let mut shown = shown.borrow_mut();
        if shown.0 != titles {
            target.items().iter().for_each(|item| target.take_away(item));
            shown.1.clear();
            for (position, title) in titles.iter().enumerate() {
                let button = did(ToggleButton::new());
                crate::windows::elements::stretch(&button);
                did(base::<ContentControl>(&button).SetContent(&text_of(title)));
                look::color_choice(&base(&button));
                let own = Here::new((did(button.downgrade()), chosen.clone(), pick.clone()));
                let heard = did(base::<ButtonBase>(&button).Click(move |_, _| {
                    guard(|| {
                        // A click on the one that is chosen would switch it off.
                        if let Some(button) = own.0.upgrade() {
                            did(button.SetIsChecked(Some(own.1.get() == Some(position))));
                        }
                        let pick = own.2.clone();
                        if own.1.get() != Some(position) {
                            soon(move || pick(position));
                        }
                    });
                }));
                let wish = Wish { grow: 1.0, ..Wish::default() };
                target.insert(Item::new(view(&button), wish, false, None));
                shown.1.push((button, heard));
            }
            shown.0 = titles;
        }
        for (position, (button, _)) in shown.1.iter().enumerate() {
            did(button.SetIsChecked(Some(picked == Some(position))));
            did(base::<Control>(button).SetIsEnabled(!disabled));
        }
    });
    native.element()
}

pub(super) fn checkbox(now: Checked, set: Told<bool>) -> UIElement {
    let native = did(CheckBox::new());
    did(base::<FrameworkElement>(&native).SetMinWidth(0.0));
    look::color_choice(&base(&native));
    let toggle: ToggleButton = base(&native);
    let (target, own) = (toggle.clone(), Rc::new(Cell::new(false)));
    let shown = own.clone();
    let last = RefCell::new(None);
    effect(move || {
        let (title, checked, disabled) = now();
        shown.set(checked);
        did(target.SetIsChecked(Some(checked)));
        did(base::<Control>(&target).SetIsEnabled(!disabled));
        if last.borrow().as_ref() != Some(&title) {
            did(base::<ContentControl>(&target).SetContent(&text_of(&title)));
            last.replace(Some(title));
        }
    });
    let own = Here::new((did(toggle.downgrade()), own, set));
    keep(did(base::<ButtonBase>(&native).Click(move |_, _| {
        guard(|| {
            let Some(toggle) = own.0.upgrade() else { return };
            let is_on = did(toggle.IsChecked());
            (own.2)(is_on);
            // With `checked` the value may stay what it was.
            did(toggle.SetIsChecked(Some(own.1.get())));
        });
    })));
    base(&native)
}

/// `None` is for something of which nobody knows how long it takes.
pub(super) fn progress(now: Now<Option<f64>>) -> UIElement {
    let native = did(ProgressBar::new());
    let range: RangeBase = base(&native);
    did(range.SetMaximum(1.0));
    let target = native.clone();
    effect(move || {
        let value = now();
        did(target.SetIsIndeterminate(value.is_none()));
        did(range.SetValue(value.unwrap_or(0.0)));
    });
    let target: Control = base(&native);
    effect(move || did(target.SetForeground(&look::brush(Color::Accent))));
    base(&native)
}
