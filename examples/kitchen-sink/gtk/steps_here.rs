//! A number from 0 to 5, with the buttons of GTK.

use uxide::gtk::gtk4::{self, prelude::*};
use uxide::prelude::*;

pub fn widget(value: Signal<f64>) -> gtk4::SpinButton {
    let field = gtk4::SpinButton::with_range(0.0, 5.0, 1.0);
    field.connect_value_changed(move |field| value.set(field.value()));
    let target = field.clone();
    effect(move || target.set_value(value.get()));
    field
}
