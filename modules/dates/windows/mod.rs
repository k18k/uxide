//! A calendar, and the wheels for a time, in a dialog of the app.

use windows_core::{PCWSTR, PWSTR};
use windows_time::{DateTime, TimeSpan};

use super::{Date, Time, days_since_1970};
use crate::module::Reply;
use crate::windows::bindings::{
    CalendarView, DayOfWeek, GetLocaleInfoEx, LOCALE_IFIRSTDAYOFWEEK, LOCALE_RETURN_NUMBER, TimePicker,
};
use crate::windows::dialogs::ask_for;
use crate::windows::{base, did};

const DAY: i64 = 86_400;

/// Noon there, so that no change of the clocks makes another day of it.
fn noon(date: Date) -> DateTime {
    let noon = days_since_1970(date) * DAY + DAY / 2;
    // Windows knows how far the clocks are from UTC at that moment.
    let away = DateTime::from_unix_secs(noon).to_local().unix_secs() - noon;
    DateTime::from_unix_secs(noon - away)
}

/// The first day of a week where the user lives.
fn first_day() -> DayOfWeek {
    let mut day = 0_u32;
    let what = (LOCALE_IFIRSTDAYOFWEEK | LOCALE_RETURN_NUMBER) as u32;
    // SAFETY: with this wish Windows writes a number of 32 bits, which it counts as two letters. Null
    // stands for the user's own settings.
    let written = unsafe { GetLocaleInfoEx(PCWSTR::null(), what, PWSTR((&raw mut day).cast()), 2) };
    // Windows begins with Monday here, and with Sunday there.
    if written == 0 { DayOfWeek::Monday } else { DayOfWeek(((day + 1) % 7) as i32) }
}

pub(super) fn pick_date(start: Date, reply: Reply<Option<Date>>) {
    let calendar = did(CalendarView::new());
    let day = noon(start);
    did(did(calendar.SelectedDates()).Append(day));
    did(calendar.SetDisplayDate(day));
    did(calendar.SetFirstDayOfWeek(first_day()));
    ask_for(base(&calendar), move |is_chosen| {
        // A second click on the day takes it away.
        let days = did(calendar.SelectedDates());
        let day = (did(days.Size()) > 0).then(|| did(days.GetAt(0)).to_local());
        let date = day.map(|day| Date { year: day.year() as i32, month: day.month(), day: day.day() });
        reply(date.filter(|_| is_chosen));
    });
}

pub(super) fn pick_time(start: Time, reply: Reply<Option<Time>>) {
    let picker = did(TimePicker::new());
    did(picker.SetSelectedTime(Some(TimeSpan::from_minutes(i64::from(start.hour * 60 + start.minute)))));
    ask_for(base(&picker), move |is_chosen| {
        let minutes = did(picker.Time()).whole_minutes() as u32;
        reply(is_chosen.then_some(Time { hour: minutes / 60, minute: minutes % 60 }));
    });
}
