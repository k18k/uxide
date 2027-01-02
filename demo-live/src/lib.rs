//! The app of the tour on uxide.dev, step by step. It starts with the list of the steps, and the tests at the end
//! go through them on a phone and take the pictures for the page.

pub mod steps;

use steps::*;
use uxide::prelude::*;

const STEPS: &[(u32, &str)] = &[
    (3, "Run it"),
    (4, "Change it while it runs"),
    (5, "Keep the list"),
    (8, "Call it from the app"),
    (9, "Say once what is right"),
    (10, "Make it live"),
    (11, "Open a second screen"),
    (12, "Add tabs"),
    (13, "Use the camera"),
    (14, "Scan a code"),
    (15, "Pick a contact"),
    (16, "Lock it with Face ID"),
    (17, "Remind the user"),
    (18, "Reach the user from a server"),
    (19, "Keep records offline"),
    (20, "Set the theme"),
    (21, "Make it your own"),
    (25, "Call it from Rust"),
    (26, "Fall back in Rust"),
];

#[component]
fn App() -> impl IntoView {
    // `uxide test` starts the app once for each test, so the app begins with the step that the test is about.
    let named = [env("STEP"), env("UXIDE_TEST_NAME")].into_iter().flatten();
    let open = signal(named.filter_map(|name| name.trim_start_matches('s').parse().ok()).next().unwrap_or(0));
    ux! {
        match open.get() {
            3 => { {s02::show()} }
            4 => { {s04::show()} }
            5 => { {s05::show()} }
            8 => { {s08::show()} }
            9 => { {s09::show()} }
            10 => { {s10::show()} }
            11 => { {s11::show()} }
            12 => { {s12::show()} }
            13 => { {s13::show()} }
            14 => { {s14::show()} }
            15 => { {s15::show()} }
            16 => { {s16::show()} }
            17 => { {s17::show()} }
            18 => { {s18::show()} }
            19 => { {s19::show()} }
            20 => { {s20::show()} }
            21 => { {s21::show()} }
            25 => { {s25::show()} }
            26 => { {s26::show()} }
            _ => {
                ScrollView {
                    for (step, title) in STEPS.iter().copied() {
                        Button { on_click: move || open.set(step), "{step} {title}" }
                    }
                }
            }
        }
    }
}

#[uxide::main(ios, android)]
fn main() {
    http::set_base_url(&env("API_URL").unwrap_or("http://127.0.0.1:8080".into()));
    s18::wake();
    uxide::launch(App);
}

/// Goes through the steps with real touches. Each picture is one that uxide.dev shows: see README.md.
#[uxide::tests]
mod tests {
    use uxide::testing::Driver;

    const LIST: &str = "http://127.0.0.1:8080/rpc/todos.list";
    const ADD: &str = "http://127.0.0.1:8080/rpc/todos.add";
    const TWO: &str = r#"[{"id":1,"title":"Buy milk"},{"id":2,"title":"Call Ada"}]"#;
    const THREE: &str = r#"[{"id":1,"title":"Buy milk"},{"id":2,"title":"Call Ada"},{"id":3,"title":"Ship 0.11"}]"#;

    const FOUR: &str = r#"[{"id":1,"title":"Buy milk"},{"id":2,"title":"Call Ada"},{"id":3,"title":"Ship 0.11"},{"id":4,"title":"Water plants"}]"#;

    async fn picture(app: &Driver, name: &str) {
        // What moves has to come to rest.
        uxide::sleep(900).await;
        app.screenshot(name).await;
        // The films go a little beyond the picture.
        uxide::sleep(500).await;
    }

    /// Without a phone there is the list of the steps first.
    async fn open(app: &Driver, step: &str) {
        if app.headless().is_some() {
            app.tap(step).await;
        }
    }

    /// Opens a step whose app begins with the list of the server.
    async fn with_three(app: &Driver, step: &str) {
        open(app, step).await;
        app.respond(LIST, Ok((200, THREE))).await;
        app.see("Ship 0.11").await;
    }

    async fn add(app: &Driver, todo: &str) {
        app.type_into("New todo", todo).await;
        app.tap("Add").await;
    }

    /// iOS asks for the camera once. shots.sh lets it ask before the films, which are not about this.
    async fn allows_the_camera(app: Driver) {
        if cfg!(target_os = "ios") {
            app.tap("14 Scan a code").await;
            app.respond(LIST, Ok((200, THREE))).await;
            app.tap("Scan").await;
            app.tap_system(&["Allow"]).await;
            uxide::sleep(1500).await;
        }
    }

    async fn s03(app: Driver) {
        open(&app, "3 Run it").await;
        picture(&app, "03-1").await;
        add(&app, "Buy milk").await;
        picture(&app, "03-2").await;
        add(&app, "Call Ada").await;
        picture(&app, "03-3").await;
    }

    async fn s04(app: Driver) {
        open(&app, "4 Change it while it runs").await;
        add(&app, "Buy milk").await;
        add(&app, "Call Ada").await;
        app.see("2 to do").await;
        picture(&app, "04-1").await;
        add(&app, "Ship 0.11").await;
        app.see("3 to do").await;
        picture(&app, "04-2").await;
    }

    async fn s05(app: Driver) {
        open(&app, "5 Keep the list").await;
        for todo in ["Buy milk", "Call Ada", "Ship 0.11"] {
            add(&app, todo).await;
        }
        app.see("3 to do").await;
        picture(&app, "05-1").await;
    }

    async fn s08(app: Driver) {
        open(&app, "8 Call it from the app").await;
        picture(&app, "08-1").await;
        app.respond(LIST, Ok((200, TWO))).await;
        picture(&app, "08-2").await;
        add(&app, "Ship 0.11").await;
        app.respond(ADD, Ok((200, r#"{"id":3,"title":"Ship 0.11"}"#))).await;
        app.respond(LIST, Ok((200, THREE))).await;
        picture(&app, "08-3").await;
    }

    async fn s09(app: Driver) {
        with_three(&app, "9 Say once what is right").await;
        picture(&app, "09-1").await;
        app.tap("Add").await;
        app.see("Fill this in").await;
        picture(&app, "09-2").await;
    }

    async fn s10(app: Driver) {
        with_three(&app, "10 Make it live").await;
        picture(&app, "10-1").await;
        // What the subscription does when somebody else has added one: a test has no server that could.
        uxide::prelude::invalidate(crate::steps::s10::api::todos::list);
        app.respond(LIST, Ok((200, FOUR))).await;
        picture(&app, "10-2").await;
    }

    async fn s11(app: Driver) {
        with_three(&app, "11 Open a second screen").await;
        picture(&app, "11-1").await;
        app.tap("Open").await;
        picture(&app, "11-2").await;
    }

    async fn s12(app: Driver) {
        with_three(&app, "12 Add tabs").await;
        picture(&app, "12-1").await;
        app.tap("Settings").await;
        picture(&app, "12-2").await;
        app.tap("Todos").await;
        picture(&app, "12-3").await;
    }

    async fn s13(app: Driver) {
        open(&app, "13 Use the camera").await;
        picture(&app, "13-1").await;
        if app.headless().is_none() {
            app.tap("Add a photo").await;
            uxide::sleep(1500).await;
            app.tap_system(&["Take Picture", "Shutter", "Take photo"]).await;
            app.tap_system(&["Use Photo", "Done"]).await;
            uxide::sleep(1000).await;
            picture(&app, "13-2").await;
        }
    }

    async fn s14(app: Driver) {
        with_three(&app, "14 Scan a code").await;
        picture(&app, "14-1").await;
        if app.headless().is_none() {
            app.tap("Scan").await;
            uxide::sleep(2500).await;
            picture(&app, "14-2").await;
        }
    }

    async fn s15(app: Driver) {
        with_three(&app, "15 Pick a contact").await;
        picture(&app, "15-1").await;
        if app.headless().is_none() {
            app.tap("Choose from contacts").await;
            uxide::sleep(1500).await;
            app.tap_system(&["Anna Haro", "Ada Lovelace"]).await;
            app.tap_system(&["home", "Done"]).await;
            uxide::sleep(1000).await;
            picture(&app, "15-2").await;
        }
    }

    async fn s16(app: Driver) {
        open(&app, "16 Lock it with Face ID").await;
        picture(&app, "16-1").await;
        if app.headless().is_none() {
            app.tap("Unlock").await;
            uxide::sleep(1000).await;
            picture(&app, "16-2").await;
            // shots.sh shows a face or a finger once there is this picture.
            app.respond(LIST, Ok((200, THREE))).await;
            uxide::sleep(1000).await;
            picture(&app, "16-3").await;
        }
    }

    async fn s17(app: Driver) {
        open(&app, "17 Remind the user").await;
        picture(&app, "17-1").await;
        if app.headless().is_none() {
            app.tap("Remind me").await;
            uxide::sleep(1000).await;
            picture(&app, "17-2").await;
            app.tap_system(&["Allow"]).await;
            // On Android shots.sh pulls down what stands at the top.
            uxide::sleep(if cfg!(target_os = "ios") { 4200 } else { 9000 }).await;
            picture(&app, "17-3").await;
        }
    }

    async fn s18(app: Driver) {
        with_three(&app, "18 Reach the user from a server").await;
        picture(&app, "18-1").await;
        if app.headless().is_none() {
            // The user leaves the app. shots.sh sends the message then, as the service of the system would.
            app.leave_and_tap(&["Ada shared a todo", "Water plants"]).await;
            app.see("Water plants").await;
            picture(&app, "18-2").await;
        }
    }

    async fn s19(app: Driver) {
        if app.headless().is_none() {
            add(&app, "Buy milk").await;
            app.see("Buy milk").await;
            add(&app, "Call Ada").await;
            app.see("Call Ada").await;
            picture(&app, "19-1").await;
            add(&app, "Ship 0.11").await;
            app.see("Ship 0.11").await;
            picture(&app, "19-2").await;
        }
    }

    async fn s20(app: Driver) {
        with_three(&app, "20 Set the theme").await;
        picture(&app, "20-1").await;
        uxide::prelude::set_theme_mode(uxide::prelude::Mode::Dark);
        picture(&app, "20-2").await;
        uxide::prelude::set_theme_mode(uxide::prelude::Mode::Light);
        picture(&app, "20-3").await;
    }

    async fn s21(app: Driver) {
        open(&app, "21 Make it your own").await;
        app.respond(LIST, Ok((200, THREE))).await;
        app.see("0 of 3 done").await;
        picture(&app, "21-1").await;
        for (title, number) in [("Buy milk", 2), ("Call Ada", 3), ("Ship 0.11", 4)] {
            app.tap(title).await;
            picture(&app, &format!("21-{number}")).await;
        }
        app.see("3 of 3 done").await;
        app.tap("Add").await;
        app.see("3 of 4 done").await;
        picture(&app, "21-5").await;
    }

    async fn s25(app: Driver) {
        with_three(&app, "25 Call it from Rust").await;
        picture(&app, "25-1").await;
        if app.headless().is_none() {
            app.tap("Read").await;
            picture(&app, "25-2").await;
        }
    }
}
