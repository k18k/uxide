//! The keyring of the desktop: GNOME Keyring, KWallet or another program that speaks
//! <https://specifications.freedesktop.org/secret-service/>. It is asked over D-Bus.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::task::{Poll, Waker};

use uxide::linux::gtk4;

use gtk4::gio::DBusCallFlags;
use gtk4::prelude::*;
use gtk4::{gio, glib};

use crate::module::Reply;
use crate::platform::platform;

const SERVICE: &str = "org.freedesktop.secrets";
const ROOT: &str = "/org/freedesktop/secrets";

type Path = glib::variant::ObjectPath;
/// The session, parameters of an encryption, the value and what it is.
type Secret = (Path, Vec<u8>, Vec<u8>, String);

pub(super) fn get(key: String, reply: Reply<Option<String>>) {
    in_turn(async move {
        let found = async { Keyring::open().await?.get(&key).await }.await;
        reply(found.unwrap_or_else(|error| {
            tell("read", &error);
            None
        }));
    });
}

pub(super) fn set(key: String, value: String, reply: Reply<()>) {
    in_turn(async move {
        if let Err(error) = async { Keyring::open().await?.set(&key, value).await }.await {
            tell("kept", &error);
        }
        reply(());
    });
}

pub(super) fn remove(key: String, reply: Reply<()>) {
    in_turn(async move {
        if let Err(error) = async { Keyring::open().await?.remove(&key).await }.await {
            tell("removed", &error);
        }
        reply(());
    });
}

fn tell(what: &str, error: &str) {
    platform().show_error(&format!(
        "A secret could not be {what}. The keyring of this computer said: {error}. It needs a program such as GNOME \
         Keyring or KWallet."
    ));
}

/// Runs one after another, so that a value is there for whoever asks after it was set.
fn in_turn(work: impl Future<Output = ()> + 'static) {
    thread_local! {
        static LAST: RefCell<Option<glib::JoinHandle<()>>> = const { RefCell::new(None) };
    }
    let before = LAST.take();
    LAST.set(Some(glib::spawn_future_local(async move {
        if let Some(before) = before {
            let _ = before.await;
        }
        work.await;
    })));
}

struct Keyring {
    bus: gio::DBusConnection,
    session: Path,
}

fn path(text: &str) -> Path {
    Path::try_from(text.to_string()).expect("a path of D-Bus")
}

impl Keyring {
    async fn open() -> Result<Keyring, String> {
        let bus = gio::bus_get_future(gio::BusType::Session).await.map_err(|error| error.message().to_string())?;
        let mut keyring = Keyring { bus, session: path("/") };
        // The bus belongs to the user alone, and is what every program could be asked over anyway.
        let (_, session): (glib::Variant, Path) =
            keyring.call(ROOT, "Service", "OpenSession", ("plain", "".to_variant()).to_variant()).await?;
        keyring.session = session;
        Ok(keyring)
    }

    async fn call<T: glib::variant::FromVariant>(
        &self,
        object: &str,
        interface: &str,
        method: &str,
        arguments: glib::Variant,
    ) -> Result<T, String> {
        let interface = format!("org.freedesktop.Secret.{interface}");
        self.ask(object, &interface, method, arguments).await
    }

    async fn ask<T: glib::variant::FromVariant>(
        &self,
        object: &str,
        interface: &str,
        method: &str,
        arguments: glib::Variant,
    ) -> Result<T, String> {
        // The user may have to type a password first.
        const NEVER: i32 = i32::MAX;
        let flags = DBusCallFlags::NONE;
        let answer =
            self.bus.call_future(Some(SERVICE), object, interface, method, Some(&arguments), None, flags, NEVER);
        let answer = answer.await.map_err(|error| error.message().to_string())?;
        answer.get().ok_or_else(|| format!("{method} has answered with {}", answer.type_()))
    }

    /// Waits for the user, if the keyring wants to ask them something.
    async fn follow(&self, prompt: &Path) -> Result<(), String> {
        if prompt.as_str() == "/" {
            return Ok(());
        }
        let (answer, waiting) = (Rc::new(Cell::new(None)), Rc::new(Cell::new(None::<Waker>)));
        let (own, own_waiting) = (answer.clone(), waiting.clone());
        let _listening = self.bus.subscribe_to_signal(
            Some(SERVICE),
            Some("org.freedesktop.Secret.Prompt"),
            Some("Completed"),
            Some(prompt.as_str()),
            None,
            gio::DBusSignalFlags::NONE,
            move |signal| {
                own.set(Some(signal.parameters.child_value(0).get::<bool>().unwrap_or(true)));
                if let Some(waiting) = own_waiting.take() {
                    waiting.wake();
                }
            },
        );
        self.call::<()>(prompt.as_str(), "Prompt", "Prompt", ("",).to_variant()).await?;
        let is_dismissed = std::future::poll_fn(|context| match answer.get() {
            Some(is_dismissed) => Poll::Ready(is_dismissed),
            None => {
                waiting.set(Some(context.waker().clone()));
                Poll::Pending
            }
        })
        .await;
        if is_dismissed { Err("it was not unlocked".to_string()) } else { Ok(()) }
    }

    async fn unlock(&self, object: &Path) -> Result<(), String> {
        let (_, prompt): (Vec<Path>, Path) =
            self.call(ROOT, "Service", "Unlock", (vec![object.clone()],).to_variant()).await?;
        self.follow(&prompt).await
    }

    fn attributes(key: &str) -> HashMap<String, String> {
        let pairs = [("xdg:schema", "dev.uxide.Secret"), ("app", &crate::app_info().id), ("key", key)];
        pairs.map(|(name, value)| (name.to_string(), value.to_string())).into()
    }

    async fn find(&self, key: &str) -> Result<Vec<Path>, String> {
        let wanted = (Self::attributes(key),).to_variant();
        let (mut open, locked): (Vec<Path>, Vec<Path>) = self.call(ROOT, "Service", "SearchItems", wanted).await?;
        for item in locked {
            self.unlock(&item).await?;
            open.push(item);
        }
        Ok(open)
    }

    async fn get(&self, key: &str) -> Result<Option<String>, String> {
        let Some(item) = self.find(key).await?.into_iter().next() else { return Ok(None) };
        let (secret,): (Secret,) =
            self.call(item.as_str(), "Item", "GetSecret", (self.session.clone(),).to_variant()).await?;
        String::from_utf8(secret.2).map(Some).map_err(|error| error.to_string())
    }

    /// The keyring that the user has for new secrets, made if there is none.
    async fn collection(&self) -> Result<Path, String> {
        let (mut collection,): (Path,) = self.call(ROOT, "Service", "ReadAlias", ("default",).to_variant()).await?;
        if collection.as_str() == "/" {
            let label = HashMap::from([("org.freedesktop.Secret.Collection.Label", "Login".to_variant())]);
            let (made, prompt): (Path, Path) =
                self.call(ROOT, "Service", "CreateCollection", (label, "default").to_variant()).await?;
            self.follow(&prompt).await?;
            collection = made;
            if collection.as_str() == "/" {
                (collection,) = self.call(ROOT, "Service", "ReadAlias", ("default",).to_variant()).await?;
            }
        }
        self.unlock(&collection).await?;
        Ok(collection)
    }

    async fn set(&self, key: &str, value: String) -> Result<(), String> {
        let collection = self.collection().await?;
        let name = crate::app_info().name;
        let properties = HashMap::from([
            ("org.freedesktop.Secret.Item.Label", format!("{name}: {key}").to_variant()),
            ("org.freedesktop.Secret.Item.Attributes", Self::attributes(key).to_variant()),
        ]);
        let secret: Secret = (self.session.clone(), Vec::new(), value.into_bytes(), "text/plain".to_string());
        // `true` replaces the one with the same attributes.
        let (_, prompt): (Path, Path) =
            self.call(collection.as_str(), "Collection", "CreateItem", (properties, secret, true).to_variant()).await?;
        self.follow(&prompt).await
    }

    async fn remove(&self, key: &str) -> Result<(), String> {
        for item in self.find(key).await? {
            let (prompt,): (Path,) = self.call(item.as_str(), "Item", "Delete", ().to_variant()).await?;
            self.follow(&prompt).await?;
        }
        Ok(())
    }
}
