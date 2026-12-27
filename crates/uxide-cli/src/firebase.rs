//! The Firebase project of an Android app, for messages of a server. Google's
//! Gradle plugin makes resources out of `google-services.json`; this makes the
//! same ones without it.

use std::path::Path;

use serde_json::Value;

use crate::project::Project;
use crate::util::{remove, write_if_changed, xml};

/// The module that needs it.
pub const MODULE: &str = "Push.kt";
const RESOURCES: &str = "app/src/main/res/values/uxide_firebase.xml";

/// Writes the values of the app's Firebase project into the Gradle project in
/// `folder`, if the app gets messages of a server.
pub fn write(project: &Project, folder: &Path, is_used: bool) -> Result<(), String> {
    let target = folder.join(RESOURCES);
    let Some(file) = project.config.android.google_services.as_ref().filter(|_| is_used) else {
        if is_used {
            println!(
                "The app registers for messages of a server, but has no Firebase project, so on Android it gets an \
                 error instead of a token: name its google-services.json with `google_services` under [android] in \
                 uxide.toml, see https://k18k.github.io/uxide/guide/push.html#android"
            );
        }
        return remove(&target);
    };
    let path = project.dir.join(file);
    let text = std::fs::read_to_string(&path).map_err(|error| {
        format!("uxide.toml: could not read `android.google_services`, {}: {error}", path.display())
    })?;
    // The app with the tests has an id that no Firebase project knows.
    let id = project.config.android_id();
    let id = if project.is_test { id.trim_end_matches(".uxidetest") } else { id };
    let values = resources(&text, id).map_err(|error| format!("{}: {error}", path.display()))?;
    write_if_changed(&target, values.as_bytes())
}

/// The resources that Firebase looks for, for the app with this id.
fn resources(file: &str, id: &str) -> Result<String, String> {
    let file: Value = serde_json::from_str(file).map_err(|error| error.to_string())?;
    let clients = file["client"].as_array().ok_or("this is not the google-services.json of a Firebase project")?;
    let id_of =
        |client: &Value| client["client_info"]["android_client_info"]["package_name"].as_str().map(str::to_string);
    let Some(client) = clients.iter().find(|client| id_of(client).as_deref() == Some(id)) else {
        let known: Vec<_> = clients.iter().filter_map(id_of).collect();
        return Err(format!(
            "it is for {}, but this app is `{id}`. Add an Android app with this id to the Firebase project and download \
             the file again.",
            if known.is_empty() { "no Android app".to_string() } else { known.join(", ") }
        ));
    };
    let project = &file["project_info"];
    let values = [
        ("google_app_id", &client["client_info"]["mobilesdk_app_id"]),
        ("google_api_key", &client["api_key"][0]["current_key"]),
        ("gcm_defaultSenderId", &project["project_number"]),
        ("project_id", &project["project_id"]),
    ];
    let mut lines = String::new();
    for (name, value) in values {
        let value = value.as_str().ok_or_else(|| format!("it has no value for `{name}`"))?;
        lines.push_str(&format!("    <string name=\"{name}\" translatable=\"false\">{}</string>\n", xml(value)));
    }
    Ok(format!("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<resources>\n{lines}</resources>\n"))
}

#[cfg(test)]
mod tests {
    use super::resources;

    const FILE: &str = r#"{
        "project_info": { "project_number": "123", "project_id": "shop-1", "storage_bucket": "shop-1.appspot.com" },
        "client": [
            {
                "client_info": {
                    "mobilesdk_app_id": "1:123:android:aaa",
                    "android_client_info": { "package_name": "com.example.shop" }
                },
                "api_key": [{ "current_key": "key-a" }]
            },
            {
                "client_info": {
                    "mobilesdk_app_id": "1:123:android:bbb",
                    "android_client_info": { "package_name": "com.example.shop.staging" }
                },
                "api_key": [{ "current_key": "key-b" }]
            }
        ]
    }"#;

    #[test]
    fn a_firebase_project_gives_the_values_of_this_app() {
        let values = resources(FILE, "com.example.shop.staging").unwrap();
        for (name, value) in [
            ("google_app_id", "1:123:android:bbb"),
            ("google_api_key", "key-b"),
            ("gcm_defaultSenderId", "123"),
            ("project_id", "shop-1"),
        ] {
            assert!(
                values.contains(&format!("<string name=\"{name}\" translatable=\"false\">{value}</string>")),
                "{name}"
            );
        }
    }

    #[test]
    fn a_firebase_project_without_this_app_is_an_error_that_says_so() {
        let error = resources(FILE, "com.example.other").unwrap_err();
        assert!(error.contains("com.example.shop, com.example.shop.staging") && error.contains("`com.example.other`"));
        assert!(resources("{}", "com.example.shop").unwrap_err().contains("not the google-services.json"));
    }
}
