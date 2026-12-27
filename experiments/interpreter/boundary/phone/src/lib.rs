//! The base on real views. `uxide test ios` (or `android`) goes through the same steps with
//! the screens compiled in and with the same screens from a package, and leaves a picture
//! of each. `compare.py` looks for differences between the pictures.

use base::Base;
use uxide::prelude::*;

static APP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/app.wasm"));
static TOUR: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/tour_screens.wasm"));

/// The test that runs says what to show.
#[component]
fn App() -> impl IntoView {
    let test = env("UXIDE_TEST_NAME").unwrap_or_default();
    let is_package = !test.starts_with("compiled");
    let from = |package: &'static [u8]| Base::load(package).expect("the package fits");
    if test.contains("tour") {
        if test.contains("known") {
            storage::set("user", "ada@example.com");
        }
        if !is_package {
            return tour_screens::shell(tour_screens::compiled).into_view();
        }
        let base = from(TOUR);
        return tour_screens::shell(move |name| base.mount(name, Default::default())).into_view();
    }
    let name = if test.contains("more") { "More" } else { "App" };
    let screen = match (is_package, name) {
        (true, name) => from(APP).mount(name, Default::default()),
        (false, "More") => app::More().into_view(),
        (false, _) => app::App().into_view(),
    };
    ux! { Stack { title: name, { screen } } }.into_view()
}

#[uxide::main]
fn main() {
    uxide::launch(App);
}

#[uxide::tests]
mod tests {
    use uxide::testing::Driver;

    const API: &str = "https://jsonplaceholder.typicode.com";
    const POSTS: &str = r#"[{"id": 1, "title": "First post", "body": "Body one"},
        {"id": 2, "title": "Second post", "body": "Body two"}]"#;
    const COMMENTS: &str = r#"[{"name": "Ada", "body": "Nice"}]"#;

    async fn compiled_tour(app: Driver) {
        tour(app, "compiled").await;
    }

    async fn package_tour(app: Driver) {
        tour(app, "package").await;
    }

    async fn compiled_tour_known(app: Driver) {
        known(app, "compiled").await;
    }

    async fn package_tour_known(app: Driver) {
        known(app, "package").await;
    }

    async fn compiled_counter(app: Driver) {
        counter(app, "compiled").await;
    }

    async fn package_counter(app: Driver) {
        counter(app, "package").await;
    }

    async fn compiled_more(app: Driver) {
        more(app, "compiled").await;
    }

    async fn package_more(app: Driver) {
        more(app, "package").await;
    }

    /// Waits until nothing moves, and takes a picture.
    async fn look(app: &Driver, kind: &str, name: &str) {
        uxide::sleep(900).await;
        app.screenshot(&format!("{kind}-{name}")).await;
    }

    async fn tour(app: Driver, kind: &str) {
        if app.headless().is_some() {
            return;
        }
        look(&app, kind, "tour-01-loading").await;
        app.respond(&format!("{API}/posts"), Err("No connection")).await;
        app.see("Try again").await;
        look(&app, kind, "tour-02-failed").await;
        app.tap("Try again").await;
        app.respond(&format!("{API}/posts"), Ok((200, POSTS))).await;
        app.see("First post").await;
        look(&app, kind, "tour-03-posts").await;
        app.tap("Second post").await;
        app.respond(&format!("{API}/posts/2/comments"), Ok((200, COMMENTS))).await;
        app.see("Nice").await;
        look(&app, kind, "tour-04-post").await;
        app.back().await;
        app.see("First post").await;
        look(&app, kind, "tour-05-back").await;
        app.tap("Account").await;
        look(&app, kind, "tour-06-account").await;
        app.type_into("Email", "ada@example.com").await;
        // Not sent: iOS would ask whether to keep the password, over the app.
        look(&app, kind, "tour-07-typed").await;
        // Takes the keyboard away, which covers the tabs.
        app.submit("Email").await;
        app.tap("Counter").await;
        for _ in 0..5 {
            app.tap("Increment").await;
        }
        look(&app, kind, "tour-08-counter").await;
        app.tap("Reset").await;
        look(&app, kind, "tour-09-reset").await;
        app.tap("Posts").await;
        look(&app, kind, "tour-10-end").await;
    }

    /// Somebody who has signed in before.
    async fn known(app: Driver, kind: &str) {
        if app.headless().is_some() {
            return;
        }
        app.tap("Account").await;
        app.see("Sign out").await;
        look(&app, kind, "known-1").await;
        app.tap("About").await;
        app.see("Close").await;
        look(&app, kind, "known-2-sheet").await;
        app.tap("Close").await;
        app.see_no("Close").await;
        // On Android the window of the sheet takes the touches until it has faded away.
        uxide::sleep(600).await;
        app.tap("Sign out").await;
        look(&app, kind, "known-3-dialog").await;
        app.tap("OK").await;
        app.see("Password").await;
        look(&app, kind, "known-4-signed-out").await;
    }

    async fn counter(app: Driver, kind: &str) {
        if app.headless().is_some() {
            return;
        }
        look(&app, kind, "counter-1").await;
        for _ in 0..3 {
            app.tap("Add").await;
        }
        app.see("Row 2").await;
        look(&app, kind, "counter-2").await;
        app.tap("Like (0)").await;
        app.see("Like (1)").await;
        app.tap("Later").await;
        app.see("It said wait").await;
        app.see("It said done").await;
        look(&app, kind, "counter-3").await;
        app.tap("Reset").await;
        app.see("Not enough").await;
        look(&app, kind, "counter-4").await;
    }

    async fn more(app: Driver, kind: &str) {
        if app.headless().is_some() {
            return;
        }
        look(&app, kind, "more-01").await;
        app.tap("Do Bread").await;
        app.tap("Turn around").await;
        app.tap("Add jam").await;
        app.see("Did Bread").await;
        look(&app, kind, "more-02-rows").await;
        app.long_press("Drag me").await;
        app.see("Said: held").await;
        app.tap("Tap me").await;
        app.see("Said: tapped").await;
        look(&app, kind, "more-03-touched").await;
        app.type_into("Name", "Ada").await;
        look(&app, kind, "more-04-typed").await;
        app.submit("Name").await;
        app.tap("Down").await;
        look(&app, kind, "more-05-down").await;
        app.tap("Ask").await;
        app.see("Enough").await;
        look(&app, kind, "more-06-sheet").await;
        app.tap("Enough").await;
        app.see("Said: closed ByApp").await;
        uxide::sleep(600).await;
        app.tap("Open").await;
        app.see("Detail").await;
        app.tap("New").await;
        app.tap("New").await;
        app.see("6 tasks").await;
        look(&app, kind, "more-07-title-bar").await;
        app.tap("Leave").await;
        app.see_no("Detail").await;
        look(&app, kind, "more-08-end").await;
    }
}
