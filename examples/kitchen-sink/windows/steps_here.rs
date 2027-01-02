//! Up to five stars of WinUI.

use uxide::prelude::*;
use uxide::windows::winui::RatingControl;
use uxide::windows::{did, handler, keep};

pub fn widget(value: Signal<f64>) -> RatingControl {
    let stars = did(RatingControl::new());
    let source = stars.clone();
    // Without a star it says -1.
    let changed = handler(move || value.set(did(source.Value()).max(0.0)));
    keep(did(stars.ValueChanged(move |_, _| changed())));
    let target = stars.clone();
    effect(move || {
        let wanted = value.get();
        did(target.SetValue(if wanted == 0.0 { -1.0 } else { wanted }));
    });
    stars
}
