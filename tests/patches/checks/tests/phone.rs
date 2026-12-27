//! What only phones have works from a package as it does without one.

use uxide::headless::Headless;

fn package() -> Vec<u8> {
    checks::package("app", "app", "")
}

fn run(app: &Headless, file: &str) -> (Vec<String>, Vec<String>, Vec<String>) {
    let answer = |call: &str, answer: serde_json::Value| assert!(app.reply_native(call, answer), "{call}");
    for button in ["Rate", "Store", "Contact", "Database", "Remind", "File", "Add up"] {
        assert!(app.click(button), "{button}");
    }
    answer("Contacts.pickPhone", serde_json::Value::Null);
    answer("Database.run", serde_json::json!([]));
    answer(
        "Files.pickFile",
        serde_json::json!({ "url": format!("file://{file}"), "name": "a.txt", "mime": "", "size": 3 }),
    );
    app.advance(100);
    (app.texts(), app.native_calls(), app.errors())
}

#[test]
fn what_only_phones_have_works_from_a_package() {
    let file = std::env::temp_dir().join(format!("uxide a file {}.txt", std::process::id()));
    std::fs::write(&file, "tea").unwrap();
    let file = file.display().to_string().replace(' ', "%20");
    let compiled = run(&Headless::mount(app::Phone), &file);
    assert!(compiled.0[0].contains("file: Ok(Ok(\"tea\"))"), "{:?}", compiled.0);
    assert!(compiled.0[0].contains("sum: Some(6)") && compiled.0[0].contains("asked: true"), "{:?}", compiled.0);
    uxide::patches::install("app", &package()).unwrap();
    assert_eq!(run(&Headless::mount(app::Phone), &file), compiled);
}
