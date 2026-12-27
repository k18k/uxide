//! Parts of the phone that there is only one of, such as the screen that stays on. The
//! native part of the app and each package count for themselves who wants what, so
//! somebody has to put that together before the system hears of it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::module::{Cancel, NativeCall};
use crate::patches::inside::platform;
use serde_json::{Value, json};

/// Who calls: a package by its place, or the app itself.
pub const APP: u32 = 0;

type Reply = Rc<dyn Fn(&str)>;

#[derive(Default)]
struct Wishes {
    /// Who wants the screen to stay on, and who the splash screen to stay.
    awake: Vec<u32>,
    splash: Vec<u32>,
    /// The last one counts.
    turned: Vec<(u32, String)>,
    shortcuts: Vec<(u32, Vec<Value>)>,
    /// Who hears the keys.
    keys: Vec<(u32, Reply)>,
    /// How to call each of these modules again.
    known: Vec<NativeCall>,
}

thread_local! {
    static WISHES: RefCell<Wishes> = RefCell::default();
    /// Somebody has used the key that is told now.
    static IS_TAKEN: Cell<bool> = const { Cell::new(false) };
}

fn again(call: &NativeCall) -> NativeCall {
    NativeCall {
        module: call.module,
        swift: call.swift,
        kotlin: call.kotlin,
        js: call.js,
        function: call.function,
        arguments: call.arguments.clone(),
        events: call.events,
        reply: call.reply.clone(),
    }
}

/// Answers a call that the system need not hear of.
fn done(call: &NativeCall) -> Cancel {
    (call.reply)(r#"{"Ok":null}"#);
    Box::new(|| {})
}

/// Notes whether somebody wants something, and returns whether that changes it for all.
fn want(all: &mut Vec<u32>, from: u32, on: bool) -> bool {
    let before = all.is_empty();
    all.retain(|own| *own != from);
    if on {
        all.push(from);
    }
    before != all.is_empty()
}

pub fn call(from: u32, call: NativeCall) -> Cancel {
    let arguments = || serde_json::from_str::<Value>(&call.arguments).unwrap_or_default();
    let is_new = match (call.module, call.function) {
        ("Awake", "keep") => {
            let on = arguments()["on"] == true;
            WISHES.with_borrow_mut(|wishes| want(&mut wishes.awake, from, on))
        }
        ("Splash", what @ ("keep" | "hide")) => {
            WISHES.with_borrow_mut(|wishes| want(&mut wishes.splash, from, what == "keep"))
        }
        ("Turning", "lock") => {
            let wanted = arguments()["orientation"].as_str().unwrap_or_default().to_string();
            return turn(from, wanted, call);
        }
        ("Keys", "show") => {
            let own = arguments()["shortcuts"].as_array().cloned().unwrap_or_default();
            return show(from, own, call);
        }
        ("Keys", "listen") => return listen(from, call),
        ("Keys", "taken") => {
            IS_TAKEN.set(true);
            true
        }
        _ => return platform().native_call(call),
    };
    remember(&call);
    if is_new { platform().native_call(call) } else { done(&call) }
}

fn remember(call: &NativeCall) {
    WISHES.with_borrow_mut(|wishes| {
        if !wishes.known.iter().any(|known| (known.module, known.function) == (call.module, call.function)) {
            wishes.known.push(NativeCall { reply: Rc::new(|_| {}), ..again(call) });
        }
    });
}

fn turn(from: u32, wanted: String, mut call: NativeCall) -> Cancel {
    remember(&call);
    let (before, now) = WISHES.with_borrow_mut(|wishes| {
        let last = |all: &[(u32, String)]| all.last().map(|(_, wanted)| wanted.clone()).unwrap_or_default();
        let before = last(&wishes.turned);
        wishes.turned.retain(|(own, _)| *own != from);
        if !wanted.is_empty() {
            wishes.turned.push((from, wanted));
        }
        (before, last(&wishes.turned))
    });
    if before == now {
        return done(&call);
    }
    call.arguments = json!({ "orientation": now }).to_string();
    platform().native_call(call)
}

fn show(from: u32, own: Vec<Value>, mut call: NativeCall) -> Cancel {
    remember(&call);
    let all: Vec<Value> = WISHES.with_borrow_mut(|wishes| {
        wishes.shortcuts.retain(|(other, _)| *other != from);
        wishes.shortcuts.push((from, own));
        wishes.shortcuts.iter().flat_map(|(_, all)| all.clone()).collect()
    });
    call.arguments = json!({ "shortcuts": all }).to_string();
    platform().native_call(call)
}

/// The system tells keys to one listener. Whoever has come last is asked first, since a
/// component stands in what was there before it, and asking ends with who uses the key.
fn listen(from: u32, mut call: NativeCall) -> Cancel {
    let is_first = WISHES.with_borrow_mut(|wishes| {
        wishes.keys.retain(|(own, _)| *own != from);
        wishes.keys.push((from, call.reply.clone()));
        wishes.keys.len() == 1
    });
    if is_first {
        call.reply = Rc::new(|event| {
            let all: Vec<Reply> = WISHES.with_borrow(|wishes| wishes.keys.iter().map(|(_, run)| run.clone()).collect());
            IS_TAKEN.set(false);
            for run in all.iter().rev() {
                run(event);
                if IS_TAKEN.get() {
                    break;
                }
            }
        });
        let _goes_on = platform().native_call(call);
    }
    Box::new(|| {})
}

/// A package is gone, and with it all that it wanted.
pub fn leave(from: u32) {
    let (known, has_shortcuts) = WISHES.with_borrow_mut(|wishes| {
        wishes.keys.retain(|(own, _)| *own != from);
        let has_shortcuts = wishes.shortcuts.iter().any(|(own, all)| *own == from && !all.is_empty());
        (wishes.known.iter().map(again).collect::<Vec<_>>(), has_shortcuts)
    });
    for own in known {
        match (own.module, own.function) {
            ("Awake", "keep") => drop(call(from, NativeCall { arguments: json!({ "on": false }).to_string(), ..own })),
            ("Splash", "keep") => {
                drop(call(from, NativeCall { function: "hide", arguments: "{}".to_string(), ..own }));
            }
            ("Turning", "lock") => drop(turn(from, String::new(), own)),
            ("Keys", "show") if has_shortcuts => drop(show(from, Vec::new(), own)),
            _ => {}
        }
    }
}
