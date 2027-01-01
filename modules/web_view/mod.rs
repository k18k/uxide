//! A web page inside the app.

use std::rc::Rc;

use uxide_macros::native_module;
use uxv::{Json, json};

use crate::context::Context;
use crate::module::{ElementRef, element_ref};
use crate::prop::IntoProp;
use crate::view::{Appear, Frame, IntoView, Native, Node, Prop, frame_methods, frame_number};

#[cfg(uxide_gtk)]
mod gtk;
#[cfg(uxide_windows)]
mod windows;

#[native_module(ios = "UxideWebViews", android = "dev.uxide.WebViews", web = "UxideWebViews", gtk = gtk, windows = windows, mac)]
trait WebViews {
    fn run(view: ElementRef, script: String);
    fn post(view: ElementRef, text: String);
    fn back(view: ElementRef);
    fn reload(view: ElementRef);
    /// Whether the page may go where it wanted to.
    fn decide(view: ElementRef, id: u32, go: bool);
}

type Decide = Rc<dyn Fn(&str) -> bool>;

/// A script, and the name of the Kotlin that can run it in time. Only `WebView::before` names that, so an app has it
/// and its library only with a call of it.
type Before = (String, &'static str);

/// The name of the native element, also in tests.
pub(crate) const NAME: &str = "WebView";

/// Shows a web page: terms, a help page, a payment step, a map, or a page that
/// is part of the app. It fills the space it gets, so give it `grow` or a
/// `height`.
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn Pay() -> impl IntoView {
///     let status = signal("");
///     ux! {
///         View {
///             grow: 1,
///             Text { text: status }
///             WebView {
///                 source: "https://pay.example.com/order/7",
///                 grow: 1,
///                 on_navigate: move |url: &str| {
///                     let done = url.starts_with("https://example.com/done");
///                     if done { status.set("Paid") }
///                     !done // `false` keeps the page where it is
///                 },
///             }
///         }
///     }
/// }
/// # let app = uxide::headless::Headless::mount(Pay);
/// # assert_eq!(app.web_navigate("https://example.com/done?id=7"), Some(false));
/// # assert_eq!(app.texts(), ["Paid"]);
/// ```
///
/// A page and the app talk with texts: in the page `uxide.post("text")` runs
/// `on_message`, and [`WebPage::post`] arrives as the event `uxide` of its
/// `window`, with the text in `detail`. Only do that with pages you trust.
#[derive(Default)]
pub struct WebView {
    source: Option<Prop<String>>,
    html: Option<Prop<String>>,
    page: Option<WebPage>,
    before: Option<Before>,
    media: bool,
    on_load: Option<Rc<dyn Fn()>>,
    on_error: Option<Rc<dyn Fn(String)>>,
    on_message: Option<Rc<dyn Fn(String)>>,
    on_navigate: Option<Decide>,
    frame: Frame,
}

impl WebView {
    pub fn new() -> Self {
        Self::default()
    }

    /// The address of the page, also one from [`asset`](crate::asset).
    pub fn source<M>(mut self, source: impl IntoProp<String, M>) -> Self {
        self.source = Some(source.into_prop());
        self
    }

    pub fn source_with<S: Into<String>>(self, source: impl Fn() -> S + 'static) -> Self {
        self.source(source)
    }

    /// The page itself, instead of an address. It cannot read the app's data.
    pub fn html<M>(mut self, html: impl IntoProp<String, M>) -> Self {
        self.html = Some(html.into_prop());
        self
    }

    pub fn html_with<S: Into<String>>(self, html: impl Fn() -> S + 'static) -> Self {
        self.html(html)
    }

    /// A handle to act on the page; see [`web_page`].
    pub fn page(mut self, page: WebPage) -> Self {
        self.page = Some(page);
        self
    }

    /// JavaScript that runs in each page this shows, before the scripts of the page: for settings that it
    /// asks for at its start. Put what the page should find on `window`.
    ///
    /// ```
    /// # use uxide::prelude::*;
    /// # #[component]
    /// # fn Board() -> impl IntoView {
    /// ux! { WebView { source: "https://example.com/board", before: "window.settings = { theme: 'dark' }", grow: 1 } }
    /// # }
    /// # let app = uxide::headless::Headless::mount(Board);
    /// # assert!(app.native_data("WebView").unwrap()["before"].as_text().unwrap().contains("window.settings"));
    /// ```
    ///
    /// It also runs where a link leads. Look at `location.origin` in it before you hand over a secret. It stays as it
    /// was when the view was made. In a browser it works for your own pages only: those given as `html` or as an asset.
    #[inline]
    pub fn before(mut self, script: impl Into<String>) -> Self {
        // In braces, so that a `const` in it is not one of the page, the same everywhere.
        self.before = Some((format!("{{\n{}\n}}", script.into()), "dev.uxide.PageStart"));
        self
    }

    /// Whether the page may use the camera and the microphone, and play sounds
    /// by itself. The app needs the permissions for that too. In a browser this
    /// also lets a page given as `html` or as an asset read the app's data, so use
    /// it only for pages you wrote.
    pub fn media(mut self, media: bool) -> Self {
        self.media = media;
        self
    }

    /// Runs when a page is loaded.
    pub fn on_load(mut self, handler: impl Fn() + 'static) -> Self {
        self.on_load = Some(Rc::new(Context::bind(handler)));
        self
    }

    /// Runs with the reason when a page cannot be loaded. A browser does not
    /// tell, so it never runs there.
    pub fn on_error(mut self, handler: impl Fn(String) + 'static) -> Self {
        self.on_error = Some(Rc::new(Context::bind_with(handler)));
        self
    }

    /// Runs with every text that the page gives to `uxide.post`. In a browser a
    /// page from another server has no `uxide`; there it calls
    /// `parent.postMessage({ uxide: "text" }, "*")`.
    pub fn on_message(mut self, handler: impl Fn(String) + 'static) -> Self {
        self.on_message = Some(Rc::new(Context::bind_with(handler)));
        self
    }

    /// Runs when the page wants to go to another address, which only happens if
    /// this returns `true`. In a browser that works for your own pages only: those
    /// given as `html` or as an asset.
    pub fn on_navigate(mut self, handler: impl Fn(&str) -> bool + 'static) -> Self {
        let context = Context::current();
        self.on_navigate = Some(Rc::new(move |url| context.run(|| handler(url))));
        self
    }

    frame_methods!();
}

impl IntoView for WebView {
    fn into_view(self) -> Node {
        let WebView { source, html, page, before, media, on_load, on_error, on_message, on_navigate, mut frame } = self;
        let element = page.map(|page| page.element).or(frame.element_ref).unwrap_or_else(element_ref);
        frame.element_ref = Some(element);
        let (talks, asks) = (on_message.is_some(), on_navigate.is_some());
        #[cfg(any(uxide_gtk, uxide_windows))]
        let first = before.as_ref().map(|(script, _)| script.clone());
        #[cfg(any(uxide_gtk, uxide_windows))]
        let wanted = {
            let (source, html) = (source.clone(), html.clone());
            move || (source.as_ref().map(Prop::current), html.as_ref().map(Prop::current))
        };
        // "load", or an object with one of the others.
        let hear = move |event: Json<'static>| {
            if let (Some(url), Some(id)) =
                (event["navigate"]["url"].as_text(), event["navigate"]["id"].as_number::<u64>())
            {
                let go = on_navigate.as_ref().is_none_or(|decide| decide(url));
                WebViews::decide(element, id as u32, go).run();
            } else if let (Some(text), Some(run)) = (event["message"].as_text(), &on_message) {
                run(text.to_string());
            } else if let (Some(reason), Some(run)) = (event["error"].as_text(), &on_error) {
                run(reason.to_string());
            } else if let (Some("load"), Some(run)) = (event.as_text(), &on_load) {
                run();
            }
        };
        let hear = Rc::new(hear);
        let mut native = Native::new(NAME)
            .swift("UxideWebView")
            .kotlin("dev.uxide.WebPageView")
            .js("uxide-web-view")
            // `talks`: the page can send messages. `asks`: it asks before it goes
            // elsewhere.
            .data_with(move || {
                json!({
                    "source": source.as_ref().map(Prop::current),
                    "html": html.as_ref().map(Prop::current),
                    "before": before.as_ref().map(|(script, _)| script),
                    "starter": before.as_ref().map(|(_, starter)| starter),
                    "media": media,
                    "talks": talks,
                    "asks": asks,
                })
            })
            .on_event({
                let hear = hear.clone();
                move |event: Json<'static>| hear(event)
            });
        #[cfg(uxide_gtk)]
        {
            native = native.widget(move || gtk::page(element, first, (media, asks), wanted, hear));
        }
        #[cfg(uxide_windows)]
        {
            native = native.widget(move || windows::page(element, first, (media, asks), wanted, hear));
        }
        native.frame = frame;
        native.into_view()
    }
}

/// Acts on the page in a [`WebView`]. Made by [`web_page`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WebPage {
    element: ElementRef,
}

/// A handle to give to one [`WebView`]:
///
/// ```
/// use uxide::prelude::*;
///
/// const PAGE: &str = r#"<button onclick="uxide.post('tapped')">Tap</button>
/// <script>window.addEventListener("uxide", (event) => document.title = event.detail)</script>"#;
///
/// #[component]
/// fn Board() -> impl IntoView {
///     let (page, taps) = (web_page(), signal(0));
///     ux! {
///         View {
///             grow: 1,
///             WebView { page: page, html: PAGE, grow: 1, on_message: move |_| taps.update(|n| *n += 1) }
///             Button { on_click: move || page.post("Hello"), "Greet the page" }
///             Text { "{taps} taps" }
///         }
///     }
/// }
/// # let app = uxide::headless::Headless::mount(Board);
/// # app.web_message("tapped");
/// # app.click("Greet the page");
/// # assert_eq!(app.texts(), ["1 taps"]);
/// # assert!(app.native_calls()[0].starts_with("WebViews.post("));
/// ```
pub fn web_page() -> WebPage {
    WebPage { element: element_ref() }
}

impl WebPage {
    /// Runs JavaScript in the page. In a browser that works for your own pages
    /// only.
    pub fn run(self, script: &str) {
        WebViews::run(self.element, script.to_string()).run();
    }

    /// Sends a text to the page, which gets it as the event `uxide`.
    pub fn post(self, text: &str) {
        WebViews::post(self.element, text.to_string()).run();
    }

    /// Goes back to the page before, if there is one.
    pub fn back(self) {
        WebViews::back(self.element).run();
    }

    pub fn reload(self) {
        WebViews::reload(self.element).run();
    }
}
