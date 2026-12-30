//! `uxide run windows --hot`. Windows does not let a program change while it runs, so the new version
//! starts in the place of the old one and goes on with its state, as a page in a browser does.
//!
//! `UXIDE_HOT` names the file for the state. The command asks for it with a line, and waits for the
//! end of the program.

use std::io::BufRead;

use serde_json::{Value, json};

use super::{app_window, call_home, keep_size};
use crate::reactive::hot;

fn file() -> Option<std::path::PathBuf> {
    // In a released app nothing asks for this.
    if cfg!(debug_assertions) { std::env::var_os("UXIDE_HOT").map(Into::into) } else { None }
}

/// Takes over what the version before has left, and says where its window was.
pub(super) fn resume() -> Option<(i32, i32)> {
    let file = file()?;
    std::thread::spawn(|| {
        if std::io::stdin().lock().lines().map_while(Result::ok).any(|line| line == "save") {
            call_home(save);
        }
    });
    let saved = std::fs::read_to_string(&file).ok()?;
    let _ = std::fs::remove_file(&file);
    let saved: Value = serde_json::from_str(&saved).ok()?;
    hot::resume(saved["app"].as_str()?)?;
    serde_json::from_value(saved["place"].clone()).ok()
}

/// Leaves the state for the next version, and ends without asking anybody.
fn save() {
    let place = app_window().and_then(|window| window.Position().ok()).map_or((0, 0), |place| (place.x, place.y));
    let saved = json!({ "app": hot::save(), "place": place }).to_string();
    if let Some(file) = file() {
        let _ = std::fs::write(file, saved);
    }
    keep_size();
    std::process::exit(0);
}
