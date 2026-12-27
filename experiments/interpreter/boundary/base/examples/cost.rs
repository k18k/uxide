//! What a package costs: how long it takes to load, to show a component and to be
//! swapped, and how much memory it has. Takes the paths of builds of `offer`.

use std::time::Instant;

use base::{Base, Props};
use uxide::headless::Headless;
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
            let mounted = base.clone();
            let clock = Instant::now();
            let app = Headless::mount(move || {
                mounted.mount("Offer", Props::default().value(&"tea").signal(signal(1_u32)).callback(|| ()))
            });
            times[1].push(clock.elapsed());
            let clock = Instant::now();
            assert!(app.click("One more tea"));
            times[2].push(clock.elapsed());
            memory = base.memory();
            let clock = Instant::now();
            base.swap(&package).expect("it fits");
            times[3].push(clock.elapsed());
            assert_eq!(app.texts(), ["tea, 2 pieces"]);
        }
        println!("{path}: {} kB, memory {} kB", package.len() / 1000, memory / 1000);
        for (name, mut times) in ["load", "first screen", "tap", "swap"].into_iter().zip(times) {
            times.sort();
            println!("  {name}: {:.3} ms", times[times.len() / 2].as_secs_f64() * 1000.0);
        }
    }
}
