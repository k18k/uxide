//! Notifications of Windows. Those for later are planned by the app, so they come only while it runs.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use windows_core::Interface;

use crate::module::Reply;
use crate::platform::{guard, platform};
use crate::windows::bindings::{
    IToastNotification2, NotificationSetting, ToastNotification, ToastNotificationManager, ToastNotifier, XmlDocument,
};
use crate::windows::{from_afar, identity};

/// Under this name Windows keeps all of the app together.
const GROUP: &str = "uxide";

thread_local! {
    /// The number of the last one that was planned under a name; older ones are given up.
    static PLANNED: RefCell<HashMap<String, u64>> = RefCell::default();
    static LAST: Cell<u64> = const { Cell::new(0) };
    /// The ones that are shown, because only they hear of a click.
    static SHOWN: RefCell<HashMap<String, ToastNotification>> = RefCell::default();
}

fn notifier() -> windows_core::Result<ToastNotifier> {
    ToastNotificationManager::CreateToastNotifierWithId(&identity())
}

/// Windows asks nobody: they are allowed until somebody turns them off in the settings.
pub(super) fn ask(reply: Reply<bool>) {
    // Before the first one of an app the system knows nothing about it.
    let is_off =
        notifier().and_then(|notifier| notifier.Setting()).is_ok_and(|now| now != NotificationSetting::Enabled);
    reply(!is_off);
}

pub(super) fn show(id: String, title: String, text: String, seconds: u32, link: Option<String>, reply: Reply<()>) {
    let turn = LAST.get() + 1;
    LAST.set(turn);
    PLANNED.with_borrow_mut(|all| all.insert(id.clone(), turn));
    let send = move || {
        if PLANNED.with_borrow(|all| all.get(&id) != Some(&turn)) {
            return;
        }
        PLANNED.with_borrow_mut(|all| all.remove(&id));
        if let Err(error) = send(&id, &title, &text, link) {
            platform().show_error(&format!("The notification could not be shown: {error}"));
        }
    };
    if seconds == 0 {
        send();
    } else {
        platform().timeout(seconds.saturating_mul(1000), Box::new(move || guard(send)));
    }
    reply(());
}

/// Windows takes names of 64 letters.
fn tag(id: &str) -> String {
    use std::hash::{DefaultHasher, Hash, Hasher};
    if id.encode_utf16().count() <= 64 {
        return id.to_string();
    }
    let mut hash = DefaultHasher::new();
    id.hash(&mut hash);
    format!("{:016x}", hash.finish())
}

fn escaped(text: &str) -> String {
    // A control character would make the whole of it wrong.
    let text: String = text.chars().filter(|letter| !letter.is_control() || *letter == '\n').collect();
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn send(id: &str, title: &str, text: &str, link: Option<String>) -> windows_core::Result<()> {
    let content = XmlDocument::new()?;
    content.cast::<crate::windows::bindings::IXmlDocumentIO>()?.LoadXml(&format!(
        "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual></toast>",
        escaped(title),
        escaped(text)
    ))?;
    let toast = ToastNotification::CreateToastNotification(&content)?;
    let named: IToastNotification2 = toast.cast()?;
    named.SetTag(&tag(id))?;
    named.SetGroup(GROUP)?;
    let open = from_afar(move |()| {
        crate::windows::come_to_front();
        if let Some(link) = link.as_ref().filter(|link| !link.is_empty()) {
            crate::router::open_link(link);
        }
    });
    toast.Activated(move |_, _| open(()))?.into_token();
    notifier()?.Show(&toast)?;
    SHOWN.with_borrow_mut(|all| all.insert(id.to_string(), toast));
    Ok(())
}

pub(super) fn cancel(id: String, reply: Reply<()>) {
    PLANNED.with_borrow_mut(|all| all.remove(&id));
    SHOWN.with_borrow_mut(|all| all.remove(&id));
    // One that is not there is no harm.
    let _ =
        ToastNotificationManager::History().and_then(|all| all.RemoveGroupedTagWithId(&tag(&id), GROUP, &identity()));
    reply(());
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_text_cannot_become_a_part_of_the_notification() {
        assert_eq!(super::escaped("a <b> & \"c\"\u{1}"), "a &lt;b&gt; &amp; &quot;c&quot;");
    }
}
