//! What runs when a server or the user calls the app, whether it has a screen or not. The backends
//! know only this, so that an app that wants none of it contains none of it.

use std::cell::RefCell;
use std::mem::ManuallyDrop;
use std::rc::Rc;

/// Gets what has come, as JSON, and gives its answer to the other one.
type Handler = Rc<dyn Fn(String, Box<dyn FnOnce(String)>)>;

thread_local! {
    static HANDLERS: RefCell<ManuallyDrop<Vec<(&'static str, Handler)>>> = const { RefCell::new(ManuallyDrop::new(Vec::new())) };
}

/// Of each kind there is one, and the last one counts: `main` may run again in the same process.
pub(crate) fn hear(kind: &'static str, run: impl Fn(String, Box<dyn FnOnce(String)>) + 'static) {
    HANDLERS.with_borrow_mut(|all| {
        all.retain(|(known, _)| *known != kind);
        all.push((kind, Rc::new(run)));
    });
}

/// The message begins with its kind and a line break. Without a handler the answer is empty.
#[cfg_attr(not(any(target_os = "ios", target_os = "android", test)), allow(dead_code))]
pub(crate) fn woken(message: &str, done: impl FnOnce(String) + 'static) {
    let (kind, message) = message.split_once('\n').unwrap_or((message, ""));
    let handler = HANDLERS.with_borrow(|all| all.iter().find(|(known, _)| *known == kind).map(|(_, run)| run.clone()));
    match handler {
        Some(run) => run(message.to_string(), Box::new(done)),
        None => done(String::new()),
    }
}

/// Whether somebody listens to this kind.
pub(crate) fn hears(kind: &str) -> bool {
    HANDLERS.with_borrow(|all| all.iter().any(|(known, _)| *known == kind))
}

#[cfg(test)]
pub(crate) fn forget(kind: &str) {
    HANDLERS.with_borrow_mut(|all| all.retain(|(known, _)| *known != kind));
}
