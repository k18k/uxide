//! A slider of GTK, bound both ways to a signal.

use uxide::gtk::gtk4::{self, prelude::*};
use uxide::prelude::*;

pub fn widget(value: Signal<f64>, min: f64, max: f64) -> gtk4::Scale {
    let slider = gtk4::Scale::with_range(gtk4::Orientation::Horizontal, min, max, 1.0);
    slider.update_property(&[gtk4::accessible::Property::Label("Step")]);
    slider.connect_value_changed(move |slider| value.set(slider.value()));
    // GTK does not answer when the value is the same, so this does not go in circles.
    let target = slider.clone();
    effect(move || target.set_value(value.get()));
    slider
}
