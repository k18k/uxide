//! A slider of WinUI, bound both ways to a signal.

use uxide::prelude::*;
use uxide::windows::winui::{AutomationProperties, RangeBase, Slider};
use uxide::windows::{base, did, handler, keep};

pub fn widget(value: Signal<f64>, min: f64, max: f64) -> Slider {
    let slider = did(Slider::new());
    did(AutomationProperties::SetName(&slider, "Step"));
    // The value belongs to the class that a slider is made of.
    let range: RangeBase = base(&slider);
    did(range.SetMaximum(max));
    did(range.SetMinimum(min));
    let source = range.clone();
    let changed = handler(move || value.set(did(source.Value())));
    keep(did(range.ValueChanged(move |_, _| changed())));
    // WinUI does not answer when the value is the same, so this does not go in circles.
    effect(move || did(range.SetValue(value.get())));
    slider
}
