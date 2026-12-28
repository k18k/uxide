//! Notifications of the desktop. One for later is shown only if the app still runs then: Linux has
//! nobody else who would remember it.

use std::cell::RefCell;
use std::collections::HashMap;

use uxide::linux::gtk4;

use gtk4::prelude::*;
use gtk4::{gio, glib};

use crate::module::Reply;
use crate::platform::guard;

const ACTION: &str = "uxide-notification";

thread_local! {
    static PLANNED: RefCell<HashMap<String, glib::SourceId>> = RefCell::default();
}

fn application() -> Option<gio::Application> {
    gio::Application::default()
}

fn stop_planned(id: &str) {
    if let Some(planned) = PLANNED.with_borrow_mut(|all| all.remove(id)) {
        planned.remove();
    }
}

/// The user decides in the settings of the desktop, and is not asked.
pub(super) fn ask(reply: Reply<bool>) {
    reply(true);
}

pub(super) fn show(id: String, title: String, text: String, seconds: u32, link: Option<String>, reply: Reply<()>) {
    stop_planned(&id);
    let (name, own) = (id.clone(), id.clone());
    let send = move || {
        let Some(application) = application() else { return };
        if application.lookup_action(ACTION).is_none() {
            let action = gio::SimpleAction::new(ACTION, Some(glib::VariantTy::STRING));
            action.connect_activate(|_, link| {
                if let Some(window) = crate::linux::app_window() {
                    window.present();
                }
                if let Some(link) = link.and_then(|link| link.get::<String>()).filter(|link| !link.is_empty()) {
                    guard(|| {
                        crate::router::open_link(&link);
                    });
                }
            });
            application.add_action(&action);
        }
        let notification = gio::Notification::new(&title);
        notification.set_body(Some(&text));
        let target = link.unwrap_or_default().to_variant();
        notification.set_default_action_and_target_value(&format!("app.{ACTION}"), Some(&target));
        application.send_notification(Some(&own), &notification);
    };
    if seconds == 0 {
        send();
    } else {
        let later = std::time::Duration::from_secs(seconds.into());
        let own = id.clone();
        let planned = glib::timeout_add_local_once(later, move || {
            PLANNED.with_borrow_mut(|all| all.remove(&own));
            send();
        });
        PLANNED.with_borrow_mut(|all| all.insert(name, planned));
    }
    reply(());
}

pub(super) fn cancel(id: String, reply: Reply<()>) {
    stop_planned(&id);
    if let Some(application) = application() {
        application.withdraw_notification(&id);
    }
    reply(());
}
