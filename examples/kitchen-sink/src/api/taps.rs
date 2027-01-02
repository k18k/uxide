//! Three counters that everybody shares: a tap on one device is seen on all others at once.

use uxide::rpc;
use uxv::Uxv;

#[rpc::server]
use super::context::App;

#[derive(Debug, Clone, Copy, PartialEq, Uxv)]
pub enum Fruit {
    Apple,
    Banana,
    Cherry,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Uxv)]
pub struct Taps {
    pub apples: u32,
    pub bananas: u32,
    pub cherries: u32,
}

#[rpc::query]
pub async fn all(app: App) -> rpc::Result<Taps> {
    Ok(*app.taps.lock().unwrap())
}

#[rpc::mutation]
pub async fn tap(app: App, fruit: Fruit) -> rpc::Result<Taps> {
    let mut taps = app.taps.lock().unwrap();
    let count = match fruit {
        Fruit::Apple => &mut taps.apples,
        Fruit::Banana => &mut taps.bananas,
        Fruit::Cherry => &mut taps.cherries,
    };
    *count = count.wrapping_add(1);
    app.changed.send(*taps);
    Ok(*taps)
}

#[rpc::subscription]
pub async fn changed(app: App) -> rpc::Result<rpc::Feed<Taps>> {
    Ok(app.changed.feed())
}
