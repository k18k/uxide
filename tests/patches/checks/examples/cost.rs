//! What a package costs: how long it takes to load, to show a component and to be
//! swapped, and how much memory it has. Takes the paths of builds of `shop`.

use std::time::Instant;

use std::rc::Rc;

use shop::{Offer, Price};
use uxide::headless::Headless;
use uxide::patches::Base;
use uxide::prelude::*;

fn main() {
    for path in std::env::args().skip(1) {
        let package = std::fs::read(&path).expect("the package is there");
        let mut times = [const { Vec::new() }; 4];
        let mut memory = 0;
        for _ in 0..40 {
            let clock = Instant::now();
            let base = Base::load(&package).expect("it fits");
            times[0].push(clock.elapsed());
            let base = uxide::patches::install("offer", &package).unwrap_or(base);
            let clock = Instant::now();
            let app = Headless::mount(|| {
                let price = Price { cents: 450 };
                let on_buy: Rc<dyn Fn(u32)> = Rc::new(|_| ());
                ux! { Offer { name: "tea".to_string(), price, count: signal(1_u32), on_buy } }
            });
            times[1].push(clock.elapsed());
            let clock = Instant::now();
            assert!(app.click("One more tea"));
            times[2].push(clock.elapsed());
            memory = base.memory();
            let clock = Instant::now();
            base.swap(&package).expect("it fits");
            times[3].push(clock.elapsed());
            assert_eq!(app.texts()[0], "tea, 2 pieces for 4.5 each");
        }
        println!("{path}: {} kB, memory {} kB", package.len() / 1000, memory / 1000);
        for (name, mut times) in ["load", "first screen", "tap", "swap"].into_iter().zip(times) {
            times.sort();
            println!("  {name}: {:.3} ms", times[times.len() / 2].as_secs_f64() * 1000.0);
        }
    }
}
