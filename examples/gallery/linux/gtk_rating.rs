//! Five stars with buttons of GTK.

use uxide::linux::gtk4::{self, prelude::*};
use uxide::prelude::*;

pub fn widget(value: Signal<f64>) -> gtk4::Box {
    let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    for number in 1..=5 {
        let star = gtk4::Button::builder().css_classes(["flat"]).build();
        star.update_property(&[gtk4::accessible::Property::Label(&number.to_string())]);
        star.connect_clicked(move |_| value.set(f64::from(number)));
        row.append(&star);
        effect(move || {
            let is_full = value.get() >= f64::from(number);
            star.set_icon_name(if is_full { "starred-symbolic" } else { "non-starred-symbolic" });
        });
    }
    row
}
