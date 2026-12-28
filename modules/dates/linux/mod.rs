//! A calendar, and two numbers for a time, in a dialog of the app.

use uxide::linux::gtk4;

use gtk4::glib;
use gtk4::prelude::*;

use super::{Date, Time};
use crate::module::Reply;

pub(super) fn pick_date(start: Date, reply: Reply<Option<Date>>) {
    let calendar = gtk4::Calendar::new();
    if let Ok(day) = glib::DateTime::from_utc(start.year, start.month as i32, start.day as i32, 0, 0, 0.0) {
        calendar.select_day(&day);
    }
    crate::linux::ask_for(&calendar.clone(), move |is_chosen| {
        let day = calendar.date();
        let date = Date { year: day.year(), month: day.month() as u32, day: day.day_of_month() as u32 };
        reply(is_chosen.then_some(date));
    });
}

pub(super) fn pick_time(start: Time, reply: Reply<Option<Time>>) {
    let number = |last: f64, value: u32| {
        let number = gtk4::SpinButton::with_range(0.0, last, 1.0);
        number.set_orientation(gtk4::Orientation::Vertical);
        number.set_wrap(true);
        number.set_width_chars(2);
        number.set_value(value.into());
        number.connect_output(|number| {
            number.set_text(&format!("{:02}", number.value_as_int()));
            glib::Propagation::Stop
        });
        number
    };
    let (hour, minute) = (number(23.0, start.hour), number(59.0, start.minute));
    let line = gtk4::Box::builder().spacing(8).halign(gtk4::Align::Center).build();
    line.append(&hour);
    line.append(&gtk4::Label::new(Some(":")));
    line.append(&minute);
    crate::linux::ask_for(&line, move |is_chosen| {
        let time = Time { hour: hour.value_as_int() as u32, minute: minute.value_as_int() as u32 };
        reply(is_chosen.then_some(time));
    });
}
