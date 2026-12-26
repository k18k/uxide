use std::cell::RefCell;
use serde::{Deserialize, Serialize};
use uxide::prelude::*;

#[cfg(target_arch = "wasm32")]
mod host {
    #[link(wasm_import_module = "host")]
    unsafe extern "C" {
        pub safe fn set_number(id: u32, property: u32, value: f64);
        fn set_text(id: u32, text: *const u8, length: usize);
        fn apply(bytes: *const u8, length: usize);
    }
    pub fn text(id: u32, text: &str) { unsafe { set_text(id, text.as_ptr(), text.len()) } }
    pub fn all(bytes: &[u8]) { unsafe { apply(bytes.as_ptr(), bytes.len()) } }
}
/// The same work without a boundary; never inlined, like a call of UIKit.
#[cfg(not(target_arch = "wasm32"))]
pub mod host {
    use std::cell::Cell;
    thread_local! { pub static SUM: Cell<f64> = const { Cell::new(0.0) }; }
    #[inline(never)] pub fn set_number(id: u32, property: u32, value: f64) { SUM.set(SUM.get() + value + f64::from(id ^ property)); }
    #[inline(never)] pub fn text(id: u32, text: &str) { SUM.set(SUM.get() + text.len() as f64 + f64::from(id)); }
    #[inline(never)] pub fn all(bytes: &[u8]) { SUM.set(SUM.get() + super::read_all(bytes)); }
}

/// The base's half of the large call: 16 bytes for each operation.
pub fn read_all(bytes: &[u8]) -> f64 {
    let mut sum = 0.0;
    for operation in bytes.chunks_exact(16) {
        let id = u32::from_le_bytes(operation[..4].try_into().unwrap());
        let property = u32::from_le_bytes(operation[4..8].try_into().unwrap());
        sum += f64::from_le_bytes(operation[8..].try_into().unwrap()) + f64::from(id ^ property);
    }
    sum
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Order { id: u32, customer: String, email: String, city: String, amount: f64, paid: bool, tags: Vec<String>, created: String }

fn orders(count: u32) -> Vec<Order> {
    let mut seed = 12345_u32;
    let mut next = || { seed = seed.wrapping_mul(1664525).wrapping_add(1013904223); seed >> 8 };
    (0..count).map(|id| {
        let number = next();
        Order { id, customer: format!("Customer {}", next() % 100000), email: format!("user{number}@example.com"),
            city: ["Warszawa", "Kraków", "Berlin", "New York"][(next() % 4) as usize].into(), amount: f64::from(next() % 100000) / 100.0,
            paid: next() % 2 == 0, tags: vec!["new".into(), format!("t{}", next() % 50)], created: format!("2026-{:02}-{:02}T10:05:00Z", next() % 12 + 1, next() % 28 + 1) }
    }).collect()
}

#[derive(Default)]
struct State { json: Vec<u8>, many: Vec<Order>, count: Option<Signal<u32>>, scope: Option<uxide::Scope>, app: Option<uxide::headless::Headless> }
thread_local! { static STATE: RefCell<State> = RefCell::default(); }

#[unsafe(no_mangle)] pub extern "C" fn prepare() -> u32 {
    let json = serde_json::to_vec(&orders(3000)).unwrap();
    let length = json.len() as u32;
    let app = uxide::headless::Headless::mount(|| "");
    let (count, scope) = uxide::Scope::run(|| {
        let count = signal(0_u32);
        effect(move || host::text(7, &format!("Count: {}", count.get())));
        count
    });
    STATE.with_borrow_mut(|state| *state = State { json, many: orders(10_000), count: Some(count), scope: Some(scope), app: Some(app) });
    length
}
/// 3,000 records of 8 fields.
#[unsafe(no_mangle)] pub extern "C" fn decode_json() -> u32 {
    STATE.with_borrow(|state| {
        let orders: Vec<Order> = serde_json::from_slice(&state.json).unwrap();
        orders.iter().fold(0, |sum: u32, order| sum.wrapping_add(order.id ^ order.email.len() as u32))
    })
}
/// 10,000 records: half are left, sorted by a text and then by a number.
#[unsafe(no_mangle)] pub extern "C" fn sort_filter() -> u32 {
    STATE.with_borrow(|state| {
        let mut left: Vec<&Order> = state.many.iter().collect();
        left.sort_by(|a, b| a.customer.cmp(&b.customer).then(a.amount.total_cmp(&b.amount)));
        left.retain(|order| order.paid && order.customer.contains('1'));
        left.iter().enumerate().fold(left.len() as u32, |sum, (at, order)| sum.wrapping_mul(31).wrapping_add(order.id ^ at as u32))
    })
}
#[unsafe(no_mangle)] pub extern "C" fn effects(times: u32) -> u32 {
    let count = STATE.with_borrow(|state| state.count.unwrap());
    for _ in 0..times { count.update(|count| *count = count.wrapping_add(1)); }
    count.get_untracked()
}
#[unsafe(no_mangle)] pub extern "C" fn small_calls(times: u32) -> u32 {
    for id in 0..times { host::set_number(id, 3, 1.5); }
    times
}
#[unsafe(no_mangle)] pub extern "C" fn large_call(times: u32) -> u32 {
    let mut bytes = Vec::with_capacity(times as usize * 16);
    for id in 0..times {
        bytes.extend_from_slice(&id.to_le_bytes()); bytes.extend_from_slice(&3_u32.to_le_bytes()); bytes.extend_from_slice(&1.5_f64.to_le_bytes());
    }
    host::all(&bytes);
    times
}

#[component]
fn Line(number: u32, picked: Signal<u32>) -> impl IntoView {
    ux! { Row { padding: 12, gap: 8, align: Align::Center, background: move || if picked.get() == number { Color::Accent } else { Color::Surface },
        Text { grow: 1, "Order {number}" } Text { font_size: 13, color: Color::SecondaryText, "{picked}" } Button { on_click: move || picked.set(number), "Pick" } } }
}
#[component]
fn Screen() -> impl IntoView {
    let picked = signal(0_u32);
    ux! { ScrollView { padding: 16, gap: 12, for number in 0..50_u32 { Line { number, picked } } } }
}
/// A screen of 200 elements and 100 effects, in the headless backend.
#[unsafe(no_mangle)] pub extern "C" fn build_screen() -> u32 {
    let app = uxide::headless::Headless::mount(Screen);
    let count = app.texts().len() as u32;
    count
}
