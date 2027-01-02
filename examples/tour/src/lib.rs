//! A tour: most of the framework in one small app.
//! Edit this file to change what it shows.

use uxide::prelude::*;
use uxv::Uxv;

const API: &str = "https://jsonplaceholder.typicode.com";

#[derive(Clone, PartialEq, Uxv)]
struct Post {
    id: u32,
    title: String,
    body: String,
}

#[derive(Clone, PartialEq, Uxv)]
struct Comment {
    name: String,
    body: String,
}

#[component]
fn App() -> impl IntoView {
    // The whole app's look: an accent color for light and for dark appearance.
    set_theme(Theme::new().color(Color::Accent, 0xC2410C, 0xFB923C));

    ux! {
        Tabs {
            Tab {
                title: "Posts",
                icon: icons::LIST,
                Stack { title: "Posts", Posts {} }
            }
            Tab {
                title: "Account",
                icon: icons::USER,
                Stack { title: "Account", Account {} }
            }
            Tab {
                title: "Counter",
                icon: icons::PLUS,
                Stack { title: "Counter", Counter {} }
            }
        }
    }
}

// --- Posts: data from the network, a long list, a detail screen -----------

#[component]
fn Posts() -> impl IntoView {
    // Cached under the key "posts": every screen that asks for it shares one
    // request, and coming back shows the cached list at once.
    let posts = query::<Vec<Post>>("posts", || Request::get(format!("{API}/posts")));

    ux! {
        View {
            match posts.get() {
                Load::Loading => {
                    Status { message: "Loading posts…", busy: true }
                }
                Load::Failed(error) => {
                    Status { message: error, busy: false }
                    Button { on_click: move || posts.refetch(), "Try again" }
                }
                Load::Ready(posts) => {
                    PostList { posts: posts }
                }
            }
        }
    }
}

#[component]
fn Status(message: String, busy: bool) -> impl IntoView {
    ux! {
        View {
            padding: 24,
            gap: 12,
            align: Align::Center,

            if busy { Spinner {} }
            Text { color: Color::SecondaryText, align: Align::Center, "{message}" }
        }
    }
}

#[component]
fn PostList(posts: Vec<Post>) -> impl IntoView {
    let posts = signal(posts);
    // Rows are reused while scrolling, so they read "the post at my index".
    let title = move |index: usize| posts.with(|posts| posts.get(index).map(|post| post.title.clone()));
    let body = move |index: usize| posts.with(|posts| posts.get(index).map(|post| post.body.clone()));

    ux! {
        List {
            count: move || posts.with(Vec::len),
            row: move |index: Signal<usize>| ux! {
                View {
                    gap: 4,
                    Text { bold: true, text: move || title(index.get()).unwrap_or_default() }
                    Text {
                        color: Color::SecondaryText,
                        max_lines: 2,
                        text: move || body(index.get()).unwrap_or_default(),
                    }
                }
            },
            on_select: move |index: usize| {
                if let Some(post) = posts.with(|posts| posts.get(index).cloned()) {
                    push("Post", move || ux! { PostDetail { post: post } });
                }
            },
        }
    }
}

#[component]
fn PostDetail(post: Post) -> impl IntoView {
    let id = post.id;
    let comments =
        query::<Vec<Comment>>(format!("comments/{id}"), move || Request::get(format!("{API}/posts/{id}/comments")));
    let picture = format!("https://picsum.photos/seed/post{}/800/400", post.id);
    let link = format!("{API}/posts/{}", post.id);

    ux! {
        ScrollView {
            padding: 20,
            gap: 16,

            Image { source: picture, height: 180, corner_radius: 12 }
            Row {
                gap: 8,
                align: Align::Center,
                Icon { path: icons::FILE, size: 20, color: Color::Accent }
                Text { grow: 1, font_size: 22, weight: Weight::Bold, text: post.title }
            }
            Text { text: post.body }
            Button { on_click: move || open_url(&link), "Open in browser" }

            Text { font_size: 18, bold: true, "Comments" }
            match comments.get() {
                Load::Loading => { Spinner {} }
                Load::Failed(error) => { Text { color: Color::Danger, "{error}" } }
                Load::Ready(comments) => {
                    for comment in comments {
                        View {
                            padding: 12,
                            gap: 4,
                            background: Color::Surface,
                            corner_radius: 10,
                            Text { bold: true, text: comment.name }
                            Text { color: Color::SecondaryText, text: comment.body }
                        }
                    }
                }
            }
        }
    }
}

// --- Account: a form with validation, values kept between launches -------

#[component]
fn Account() -> impl IntoView {
    let user = signal(storage::get("user"));
    let email = signal(String::new());
    let password = signal(String::new());

    let email_ok = memo(move || email.with(|email| email.contains('@') && email.contains('.')));
    let password_ok = memo(move || password.with(|password| password.chars().count() >= 6));
    let sign_in = move || {
        if email_ok.get() && password_ok.get() {
            storage::set("user", &email.get());
            user.set(Some(email.get()));
            password.set(String::new());
        }
    };

    ux! {
        View {
            padding: 24,
            gap: 12,

            if let Some(name) = user.get() {
                Text { font_size: 22, bold: true, "Welcome back" }
                Text { color: Color::SecondaryText, "Signed in as {name}" }
                Button {
                    on_click: || sheet(|| ux! {
                        View {
                            padding: 24,
                            gap: 12,
                            Text { font_size: 20, weight: Weight::Semibold, "About this app" }
                            Text {
                                color: Color::SecondaryText,
                                "A demo of Uxide: one Rust codebase, native views on every platform."
                            }
                            Button { on_click: dismiss, "Close" }
                        }
                    }),
                    "About"
                }
                Button {
                    on_click: move || {
                        confirm("Sign out?", "You will need to sign in again.", move || {
                            storage::remove("user");
                            user.set(None);
                        });
                    },
                    "Sign out"
                }
            } else {
                Text { font_size: 22, bold: true, "Sign in" }
                TextInput { value: email, placeholder: "Email", keyboard: Keyboard::Email, content: ContentType::Email }
                Hint { ok: email_ok, message: "A valid email address" }
                TextInput {
                    value: password,
                    placeholder: "Password",
                    secure: true,
                    content: ContentType::Password,
                    on_submit: sign_in,
                }
                Hint { ok: password_ok, message: "At least 6 characters" }
                Button { disabled: move || !(email_ok.get() && password_ok.get()), on_click: sign_in, "Sign in" }
            }
        }
    }
}

#[component]
fn Hint(ok: Signal<bool>, message: String) -> impl IntoView {
    ux! {
        Text {
            font_size: 13,
            color: move || if ok.get() { Color::Success } else { Color::SecondaryText },
            text: move || format!("{} {message}", if ok.get() { "✓" } else { "•" }),
        }
    }
}

// --- Counter: state, conditions and a list that grows ---------------------

#[component]
fn Counter() -> impl IntoView {
    let count = signal(0);
    let history = signal(true);
    let step = signal(1.0_f64);
    let dark = signal(false);
    // The switch chooses between dark and whatever the device uses.
    effect(move || set_theme_mode(if dark.get() { Mode::Dark } else { Mode::System }));

    ux! {
        View {
            padding: 24,
            gap: 16,

            Text { font_size: 24, "Counter: {count}" }

            Row {
                gap: 12,
                Button { grow: 1, on_click: move || count.update(|n| *n += step.get().round() as i32), "Increment" }
                Button { grow: 1, on_click: move || count.set(0), "Reset" }
            }

            Row {
                align: Align::Center,
                Text { grow: 1, "Show history" }
                Switch { value: history }
            }
            Row {
                align: Align::Center,
                Text { grow: 1, "Dark mode" }
                Switch { value: dark }
            }

            Text { color: Color::SecondaryText, text: move || format!("Step: {:.0}", step.get()) }
            StepSlider {
                value: step,
                min: 1.0,
                max: 1000000.0,
            } else {
                PlainSlider { value: step, min: 1.0, max: 1000000.0 }
            }
            Button {
                on_click: move || {
                    copy_to_clipboard(&count.get().to_string());
                    haptic();
                },
                "Copy the count"
            }

            if count.get() >= 5 {
                Text { color: Color::Accent, "That is a lot of taps!" }
            }

            // A `List` builds only the rows that fit on screen and reuses them,
            // so the history stays smooth even after a million taps.
            if history.get() {
                List {
                    count: move || count.get().max(0) as usize,
                    row: move |index: Signal<usize>| ux! {
                        Text {
                            color: Color::SecondaryText,
                            text: move || format!("Tap #{}", index.get() + 1),
                        }
                    },
                }
            }
        }
    }
}

/// A custom native element: the app declares it once and says what each
/// platform shows. Here iOS gets a real `UISlider`, Android a `SeekBar`
/// (written in Kotlin in `android/`), the web a range input; each is bound
/// both ways to a signal.
#[component(not(gtk, windows))]
fn StepSlider(value: Signal<f64>, min: f64, max: f64) -> impl IntoView {
    let native = Native::new("StepSlider");

    #[cfg(target_os = "ios")]
    let native = native.ios(move |mtm| {
        use uxide::ios::objc2::rc::Retained;
        use uxide::ios::uikit::{UIControlEvents, UISlider};

        let slider = UISlider::new(mtm);
        slider.setMinimumValue(min as f32);
        slider.setMaximumValue(max as f32);
        // Signal -> slider.
        let target = slider.clone();
        effect(move || target.setValue_animated(value.get() as f32, false));
        // Slider -> signal.
        let source = slider.clone();
        uxide::ios::on_event(&slider, UIControlEvents::ValueChanged, mtm, move || {
            value.set(f64::from(source.value()));
        });
        Retained::into_super(Retained::into_super(slider))
    });

    #[cfg(target_os = "android")]
    let native = native.android("com.example.tour.Slider", move |slider| {
        // The Kotlin class works with the position from 0 to 1.
        let target = slider.clone();
        effect(move || uxide::android::set_value(&target, (value.get() - min) / (max - min)));
        uxide::android::on_value(slider, move |position| value.set(min + position * (max - min)));
    });

    // Not `target_arch`: a package for `uxide run --preview` is WebAssembly too.
    #[cfg(all(target_arch = "wasm32", not(target_os = "wasi")))]
    let native = native.web(move |document| {
        use uxide::web::wasm_bindgen::JsCast;
        use uxide::web::web_sys::HtmlInputElement;

        let slider: HtmlInputElement = document.create_element("input").unwrap().unchecked_into();
        slider.set_type("range");
        slider.set_min(&min.to_string());
        slider.set_max(&max.to_string());
        slider.set_step("any");
        // Signal -> slider.
        let target = slider.clone();
        effect(move || target.set_value(&value.get().to_string()));
        // Slider -> signal.
        let source = slider.clone();
        uxide::web::listen(&slider, "input", move |_| {
            value.set(source.value().parse().unwrap_or(min));
        });
        slider.into()
    });

    // Used only by the platform implementations above.
    let _ = (value, min, max);
    native
}

/// The same in Rust: with a widget of GTK in `gtk/plain_slider.rs`, and of WinUI in
/// `windows/plain_slider.rs`.
#[component(gtk, windows)]
fn PlainSlider(value: Signal<f64>, min: f64, max: f64) -> impl IntoView;

#[uxide::main(ios, android, web, gtk, windows, mac)]
fn main() {
    uxide::launch(App);
}

#[cfg(test)]
mod tests {
    use uxide::headless::Headless;
    use uxide::prelude::*;

    use super::{API, Account, App, Counter, Posts};

    const POSTS: &str = r#"[
        {"id": 1, "title": "First post", "body": "Body one"},
        {"id": 2, "title": "Second post", "body": "Body two"}
    ]"#;

    #[test]
    fn the_app_has_three_tabs() {
        let app = Headless::mount(App);
        assert_eq!(app.tabs(), ["Posts", "Account", "Counter"]);
    }

    #[test]
    fn posts_load_and_open_a_detail_screen_with_comments() {
        let app = Headless::mount(Posts);
        assert_eq!(app.texts(), ["Loading posts…"]);

        app.respond(&format!("{API}/posts"), Ok((200, POSTS)));
        assert_eq!(app.list_counts(), [2]);
        assert_eq!(app.texts(), ["First post", "Body one", "Second post", "Body two"]);

        assert!(app.select_row(1));
        assert_eq!(app.pushed_titles(), ["Post"]);
        assert_eq!(app.texts(), ["Second post", "Body two", "Comments"]);
        assert_eq!(app.images(), ["https://picsum.photos/seed/post2/800/400"]);

        let comments = r#"[{"name": "Ada", "body": "Nice"}]"#;
        app.respond(&format!("{API}/posts/2/comments"), Ok((200, comments)));
        assert_eq!(app.texts()[3..], ["Ada", "Nice"]);

        app.click("Open in browser");
        assert_eq!(app.opened_urls(), [format!("{API}/posts/2")]);
    }

    #[test]
    fn a_failed_load_offers_a_retry() {
        let app = Headless::mount(Posts);
        app.respond(&format!("{API}/posts"), Err("The Internet connection appears to be offline."));
        assert_eq!(app.texts(), ["The Internet connection appears to be offline."]);

        assert!(app.click("Try again"));
        assert_eq!(app.texts(), ["Loading posts…"]);
        app.respond(&format!("{API}/posts"), Ok((200, POSTS)));
        assert_eq!(app.list_counts(), [2]);
    }

    #[test]
    fn signing_in_needs_valid_input_and_is_remembered() {
        let app = Headless::mount(Account);
        assert_eq!(app.is_disabled("Sign in"), Some(true));
        assert_eq!(app.texts(), ["Sign in", "• A valid email address", "• At least 6 characters"]);

        app.type_text("Email", "ada@example.com");
        assert_eq!(app.texts()[1], "✓ A valid email address");
        assert_eq!(app.is_disabled("Sign in"), Some(true));

        app.type_text("Password", "secret1");
        assert_eq!(app.is_disabled("Sign in"), Some(false));

        assert!(app.click("Sign in"));
        assert_eq!(app.texts(), ["Welcome back", "Signed in as ada@example.com"]);
        assert_eq!(app.stored("user").as_deref(), Some("ada@example.com"));

        assert!(app.click("About"));
        assert_eq!(app.texts()[0], "About this app");
        assert!(app.click("Close"));
        assert_eq!(app.sheets(), 0);

        assert!(app.click("Sign out"));
        assert_eq!(app.dialogs(), ["Sign out?: You will need to sign in again."]);
        assert!(app.answer_dialog(true));
        assert_eq!(app.stored("user"), None);
        assert_eq!(app.texts()[0], "Sign in");
    }

    #[test]
    fn the_counter_keeps_a_history_that_can_be_hidden() {
        let app = Headless::mount(Counter);
        for _ in 0..5 {
            app.click("Increment");
        }
        let texts = app.texts();
        assert_eq!(texts[0], "Counter: 5");
        assert!(texts.contains(&"That is a lot of taps!".to_string()));
        assert!(texts.contains(&"Tap #5".to_string()));

        assert!(app.toggle(0));
        assert!(!app.texts().contains(&"Tap #5".to_string()));

        app.click("Reset");
        assert_eq!(app.texts(), ["Counter: 0", "Show history", "Dark mode", "Step: 1"]);

        // The second switch turns dark mode on for the whole app.
        assert!(app.toggle(1));
        assert_eq!(theme_mode(), Mode::Dark);

        assert_eq!(app.natives(), ["StepSlider"]);
        app.click("Copy the count");
        assert_eq!(app.clipboard().as_deref(), Some("0"));
        assert_eq!(app.haptics(), 1);
    }

    #[test]
    fn a_stored_user_is_signed_in_at_launch() {
        let app = Headless::mount(|| ux! { Text { "placeholder" } });
        storage::set("user", "grace@example.com");
        // The same app instance keeps the storage; mount the screen in it.
        push("Account", Account);
        assert_eq!(app.texts(), ["Welcome back", "Signed in as grace@example.com"]);
    }
}
