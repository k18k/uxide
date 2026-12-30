//! Five stars of WinUI, which has a control for them.

use uxide::prelude::*;
use uxide::windows::winui::RatingControl;
use uxide::windows::{did, handler, keep};

pub fn widget(value: Signal<f64>) -> RatingControl {
    let stars = did(RatingControl::new());
    did(stars.SetIsClearEnabled(false));
    let source = stars.clone();
    let changed = handler(move || value.set(did(source.Value())));
    keep(did(stars.ValueChanged(move |_, _| changed())));
    // WinUI does not answer when the value is the same, so this does not go in circles.
    let target = stars.clone();
    effect(move || did(target.SetValue(value.get())));
    stars
}
