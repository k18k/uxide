//! The services of the phone. Most are changes that the base carries out when the package
//! has returned; what has an answer at once is asked for.

use std::rc::Rc;

use crate::module::{Cancel, NativeCall};
use crate::patches::protocol::{Change, Deed, Question, Reply, Wanted};
use crate::{BuildScreen, Confirmed, Dialog, HttpDone, Platform, Request};

use super::{Builder, ask, fresh, state, tell};

pub struct Phone;

/// A screen that the base will ask for once.
fn later(build: BuildScreen) -> u32 {
    let id = fresh();
    state().builders.borrow_mut().insert(id, Builder::Screen(build));
    id
}

/// Where the running code belongs to, for what lies over what.
fn from() -> Option<u32> {
    crate::patches::inside::place().and_then(|place| place.try_into().ok())
}

fn wait(done: Confirmed) -> u32 {
    let id = fresh();
    state().timers.borrow_mut().insert(id, done);
    id
}

fn deed(deed: Deed) {
    tell(Change::Do(deed));
}

fn number(wanted: Wanted) -> f64 {
    let Reply::Number(number) = ask(&wanted) else { return 0.0 };
    number
}

/// How large a text of a canvas will be; the base knows the fonts.
pub fn measure_text(text: &str, size: f64, weight: crate::Weight, font: Option<&str>) -> (f64, f64, f64) {
    let wanted = Wanted::TextSize(text.into(), size, weight as u8, font.map(Into::into));
    let Reply::Size(width, above, height) = ask(&wanted) else { return (0.0, 0.0, 0.0) };
    (width, above, height)
}

fn text(wanted: Wanted) -> Option<String> {
    let Reply::Text(text) = ask(&wanted) else { return None };
    text
}

impl Platform for Phone {
    fn push(&self, title: String, build: BuildScreen) {
        tell(Change::Push { title, builder: later(build), replaces: false, from: from() });
    }
    fn replace(&self, title: String, build: BuildScreen) {
        tell(Change::Push { title, builder: later(build), replaces: true, from: from() });
    }
    fn pop(&self) {
        deed(Deed::Pop);
    }
    fn pop_to_root(&self) {
        deed(Deed::PopToRoot);
    }
    fn sheet(&self, id: u64, _over_cover: bool, build: BuildScreen) {
        // The base sees by itself whether the opener is in a cover.
        tell(Change::Sheet { id, builder: later(build), from: from() });
    }
    fn dismiss_sheet(&self, id: u64) {
        deed(Deed::DismissSheet(id));
    }
    fn hold_sheet(&self, id: u64, held: bool) {
        deed(Deed::HoldSheet(id, held));
    }
    fn cover(&self, id: u64, build: BuildScreen) {
        tell(Change::Cover { id, builder: later(build), from: from() });
    }
    fn uncover(&self, id: u64) {
        tell(Change::Uncover(id));
    }
    fn timeout(&self, milliseconds: u32, done: Box<dyn FnOnce()>) {
        tell(Change::Timer { id: wait(done), milliseconds });
    }
    fn frame(&self, done: Box<dyn FnOnce(f64)>) {
        let id = fresh();
        state().frames.borrow_mut().insert(id, done);
        tell(Change::Frame(id));
    }
    fn now(&self) -> f64 {
        number(Wanted::Now)
    }
    fn timestamp(&self) -> f64 {
        number(Wanted::Timestamp)
    }
    fn locale(&self) -> String {
        text(Wanted::Locale).unwrap_or_default()
    }
    fn local_time(&self, at: Option<f64>) -> String {
        text(Wanted::LocalTime(at)).unwrap_or_default()
    }
    fn env(&self, name: &str) -> Option<String> {
        text(Wanted::Env(name.into()))
    }
    fn asset(&self, path: &str) -> String {
        text(Wanted::Asset(path.into())).unwrap_or_default()
    }
    fn share(&self, text: &str) {
        deed(Deed::Share(text.into()));
    }
    fn open_url(&self, url: &str) {
        deed(Deed::OpenUrl(url.into()));
    }
    fn clipboard_set(&self, text: &str) {
        deed(Deed::Copy(text.into()));
    }
    fn haptic(&self) {
        deed(Deed::Haptic);
    }
    fn hide_keyboard(&self) {
        deed(Deed::HideKeyboard);
    }
    fn forget_pictures(&self) {
        deed(Deed::ForgetPictures);
    }
    fn open_app_settings(&self) {
        deed(Deed::OpenSettings);
    }
    fn http(&self, request: Request, done: HttpDone) {
        let id = fresh();
        state().requests.borrow_mut().insert(id, done);
        let Request { method, url, headers, body } = request;
        tell(Change::Http { id, method, url, headers, body });
    }
    fn dialog(&self, dialog: &Dialog, confirmed: Option<Confirmed>) {
        let (title, message, action, cancel, destructive) = dialog.parts();
        tell(Change::Ask(Question {
            title: title.into(),
            message: message.into(),
            action: action.map(str::to_string),
            cancel: cancel.map(str::to_string),
            destructive,
            agreed: confirmed.map(wait),
        }));
    }
    fn storage_get(&self, key: &str) -> Option<String> {
        text(Wanted::Load(key.into()))
    }
    fn storage_set(&self, key: &str, value: Option<&str>) {
        ask(&Wanted::Save(key.into(), value.map(str::to_string)));
    }
    fn has_module(&self, module: &str) -> bool {
        number(Wanted::HasModule(module.into())) != 0.0
    }
    fn native_call(&self, call: NativeCall) -> Cancel {
        let id = fresh();
        state().calls.borrow_mut().insert(id, (Rc::clone(&call.reply), call.events));
        tell(Change::Call {
            id,
            module: call.module.into(),
            swift: call.swift.into(),
            kotlin: call.kotlin.into(),
            js: call.js.into(),
            function: call.function.into(),
            arguments: call.arguments,
            events: call.events,
        });
        Box::new(move || {
            let gone = state().calls.borrow_mut().remove(&id);
            if gone.is_some() {
                tell(Change::Cancel(id));
            }
        })
    }
    fn show_error(&self, message: &str) {
        tell(Change::Error(message.into()));
    }
}
