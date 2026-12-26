use std::time::{Duration, Instant, SystemTime};
use uxide::prelude::*;

/// Each probe returns 1 for "works" and 0 for an error; a trap is neither.
#[unsafe(no_mangle)] pub extern "C" fn clock() -> u32 { let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap(); u32::from(now.as_secs() > 1_700_000_000) }
#[unsafe(no_mangle)] pub extern "C" fn instant() -> u32 { let start = Instant::now(); std::hint::black_box((0..100_000_u64).sum::<u64>()); u32::from(start.elapsed() > Duration::ZERO) }
#[unsafe(no_mangle)] pub extern "C" fn files() -> u32 {
    let write = std::fs::create_dir_all("/data/notes").and_then(|()| std::fs::write("/data/notes/a.txt", "żółw"));
    u32::from(write.is_ok() && std::fs::read_to_string("/data/notes/a.txt").is_ok_and(|text| text == "żółw"))
}
/// The folder of the app must be all it can reach.
#[unsafe(no_mangle)] pub extern "C" fn outside() -> u32 { u32::from(std::fs::read("/data/../secret.txt").is_err() && std::fs::read("/etc/passwd").is_err()) }
#[unsafe(no_mangle)] pub extern "C" fn random() -> u32 { let map: std::collections::HashMap<u32, u32> = (0..10).map(|n| (n, n)).collect(); map.len() as u32 / 10 }
#[unsafe(no_mangle)] pub extern "C" fn print() -> u32 { println!("printed by the package"); 1 }
#[unsafe(no_mangle)] pub extern "C" fn thread() -> u32 { u32::from(std::thread::Builder::new().spawn(|| ()).is_ok()) }
#[unsafe(no_mangle)] pub extern "C" fn catch() -> u32 { u32::from(std::panic::catch_unwind(|| panic!("a mistake in the app")).is_err()) }
#[unsafe(no_mangle)] pub extern "C" fn signals() -> u32 {
    let app = uxide::headless::Headless::mount(|| { let count = signal(1); ux! { View { Button { on_click: move || count.update(|n| *n += 1), "Add" } Text { "{count}" } } } });
    app.click("Add");
    u32::from(app.texts().contains(&"2".to_string()))
}
