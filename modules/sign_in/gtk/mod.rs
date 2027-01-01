//! Signing in with the user's own browser, as <https://www.rfc-editor.org/rfc/rfc8252> wants it. The
//! page comes back to a small server in the app (`http://127.0.0.1/…`) or as a link of the app.

use std::cell::RefCell;
use std::io::Read;
use std::rc::Rc;

use uxide::gtk::gtk4;

use gtk4::glib;
use gtk4::prelude::*;
use soup::prelude::*;
use uxv::{Json, json};

use crate::module::Reply;
use crate::platform::{guard, platform};
use crate::router::encode;

type Answer = Reply<Result<Json<'static>, String>>;

/// One that waits for the browser. The server and the window go with it.
struct Waiting {
    window: gtk4::Window,
    server: Option<soup::Server>,
}

impl Drop for Waiting {
    fn drop(&mut self) {
        crate::gtk::wait_for_link(None);
        self.window.destroy();
        if let Some(server) = self.server.take() {
            // After the page that it is sending.
            glib::timeout_add_local_once(std::time::Duration::from_secs(1), move || ServerExt::disconnect(&server));
        }
    }
}

thread_local! {
    static WAITING: RefCell<Option<(Waiting, Answer)>> = const { RefCell::new(None) };
}

fn end(answer: Result<Json<'static>, String>) {
    let Some((waiting, reply)) = WAITING.take() else { return };
    drop(waiting);
    crate::gtk::app_window().iter().for_each(gtk4::prelude::GtkWindowExt::present);
    reply(answer);
}

/// Base64 that fits into an address.
fn text(bytes: &[u8]) -> String {
    glib::base64_encode(bytes).replace('+', "-").replace('/', "_").replace('=', "")
}

fn random() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    let mut source = std::fs::File::open("/dev/urandom").map_err(|error| error.to_string())?;
    source.read_exact(&mut bytes).map_err(|error| error.to_string())?;
    Ok(text(&bytes))
}

/// Listens at the port of the address, or at a free one if it names none, and gives the address
/// with it.
fn listen(redirect: &str, came: impl Fn(String) + 'static) -> Result<(soup::Server, String), String> {
    let wanted = glib::Uri::parse(redirect, glib::UriFlags::NONE).map_err(|error| error.message().to_string())?;
    let server = soup::Server::builder().build();
    let (path, port) = (wanted.path().to_string(), wanted.port().max(0) as u32);
    let options = if wanted.host().is_some_and(|host| host.starts_with('[')) {
        soup::ServerListenOptions::IPV6_ONLY
    } else {
        soup::ServerListenOptions::IPV4_ONLY
    };
    server.listen_local(port, options).map_err(|error| error.message().to_string())?;
    let port = server.uris().first().map_or(port as i32, glib::Uri::port);
    let own = format!("http://{}:{port}{path}", wanted.host().unwrap_or_default());
    let here = own.clone();
    server.add_handler(None, move |_, message, asked, _| {
        // A browser asks for the icon of the page too.
        if asked != path && !(path.is_empty() && asked == "/") {
            return message.set_status(404, None);
        }
        let query = message.uri().and_then(|uri| uri.query()).unwrap_or_default();
        let page = "<!doctype html><meta charset=utf-8><title>✓</title>\
                    <body style='font:40px system-ui;display:grid;place-items:center;height:90vh'>✓</body>";
        message.set_status(200, None);
        message.set_response(Some("text/html"), soup::MemoryUse::Copy, page.as_bytes());
        let link = format!("{here}?{query}");
        guard(|| came(link));
    });
    Ok((server, own))
}

pub(super) fn open(url: String, redirect: String, _fresh: bool, plain: bool, reply: Answer) {
    // The one before is given up.
    end(Ok(Json::Null));
    match begin(&url, redirect, plain) {
        Ok((address, waiting)) => {
            waiting.window.present();
            WAITING.set(Some((waiting, reply)));
            platform().open_url(&address);
        }
        Err(reason) => reply(Err(reason)),
    }
}

fn begin(url: &str, mut redirect: String, plain: bool) -> Result<(String, Waiting), String> {
    if redirect.is_empty() {
        return Err("say where the provider sends the user back to, such as `.redirect(\"notes://signed-in\")`".into());
    }
    let (state, verifier) = (random()?, random()?);
    let came = {
        let (state, verifier) = (state.clone(), verifier.clone());
        move |url: String, redirect: &str| {
            end(Ok(json!({ "url": url, "redirect": redirect, "state": state, "verifier": verifier })));
        }
    };
    let mut server = None;
    if ["http://127.0.0.1", "http://localhost", "http://[::1]"].iter().any(|own| redirect.starts_with(own)) {
        let own = Rc::new(RefCell::new(String::new()));
        let known = own.clone();
        let (made, address) = listen(&redirect, move |url| came(url, &known.borrow()))?;
        own.replace(address.clone());
        (server, redirect) = (Some(made), address);
    } else {
        let own = redirect.clone();
        crate::gtk::wait_for_link(Some((redirect.clone(), Rc::new(move |url| came(url, &own)))));
    }

    let mut hash = glib::Checksum::new(glib::ChecksumType::Sha256).ok_or("no SHA-256 here")?;
    hash.update(verifier.as_bytes());
    let challenge = text(&hash.digest());
    let more = format!(
        "&redirect_uri={}&state={state}&code_challenge={challenge}&code_challenge_method=S256",
        encode(&redirect)
    );
    let address = if plain { url.to_string() } else { format!("{url}{more}") };

    // Nobody can see that the user has closed the page, so they say it here.
    let cancel = gtk4::Button::with_label(&crate::reactive::untrack(crate::language::words).cancel);
    cancel.connect_clicked(|_| guard(|| end(Ok(Json::Null))));
    let content = gtk4::Box::new(gtk4::Orientation::Vertical, 24);
    for side in [
        gtk4::Box::set_margin_top,
        gtk4::Box::set_margin_bottom,
        gtk4::Box::set_margin_start,
        gtk4::Box::set_margin_end,
    ] {
        side(&content, 32);
    }
    content.append(&gtk4::Spinner::builder().spinning(true).width_request(32).height_request(32).build());
    content.append(&cancel);
    let window = gtk4::Window::builder().modal(true).resizable(false).child(&content).build();
    window.set_transient_for(crate::gtk::app_window().as_ref());
    window.connect_close_request(|_| {
        guard(|| end(Ok(Json::Null)));
        glib::Propagation::Stop
    });
    Ok((address, Waiting { window, server }))
}
