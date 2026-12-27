//! The same work compiled and in `wasmi`, to compare with `bench.c`. Takes the package.

use std::time::Instant;
use wasmi::*;
fn bench(name: &str, mut run: impl FnMut() -> u32) {
    let mut t = Vec::new();
    let mut r = 0;
    for _ in 0..60 {
        let s = Instant::now();
        r = run();
        t.push(s.elapsed().as_secs_f64() * 1e3);
    }
    t.sort_by(f64::total_cmp);
    println!("{name:<8} {:.3} ms  ({r})", t[30]);
}
fn main() {
    println!("native");
    guest::prepare();
    bench("json", || guest::decode_json());
    bench("sort", || guest::sort_filter());
    bench("effects", || guest::effects(1000));
    bench("screen", || guest::build_screen());
    println!("wasmi");
    let bytes = std::fs::read(std::env::args().nth(1).expect("the path of guest.wasm")).unwrap();
    let engine = Engine::default();
    let s = Instant::now();
    let module = Module::new(&engine, &bytes[..]).unwrap();
    let mut store = Store::new(&engine, ());
    let mut linker = Linker::new(&engine);
    for import in module.imports() {
        let ExternType::Func(kind) = import.ty() else { continue };
        let name = import.name().to_string();
        let host = import.module() == "host";
        linker
            .func_new(import.module(), import.name(), kind.clone(), move |mut c: Caller<'_, ()>, p, r| {
                if host {
                    if name == "set_number" {
                        std::hint::black_box(p);
                    }
                    return Ok(());
                }
                let m = c.get_export("memory").unwrap().into_memory().unwrap();
                let at = |i: usize| p[i].i32().unwrap() as u32 as usize;
                let mut code = 0;
                match name.as_str() {
                    "random_get" => m.data_mut(&mut c)[at(0)..at(0) + at(1)].fill(7),
                    "clock_time_get" => m.write(&mut c, at(2), &1767000000000000000u64.to_le_bytes()).unwrap(),
                    "environ_sizes_get" => {
                        m.write(&mut c, at(0), &[0; 4]).unwrap();
                        m.write(&mut c, at(1), &[0; 4]).unwrap();
                    }
                    "environ_get" => {}
                    _ => code = 8,
                }
                if let Some(r) = r.first_mut() {
                    *r = Val::I32(code);
                }
                Ok(())
            })
            .unwrap();
    }
    let i = linker.instantiate_and_start(&mut store, &module).unwrap();
    i.get_typed_func::<(), ()>(&store, "_initialize").unwrap().call(&mut store, ()).unwrap();
    println!("start    {:.3} ms", s.elapsed().as_secs_f64() * 1e3);
    i.get_typed_func::<(), u32>(&store, "prepare").unwrap().call(&mut store, ()).unwrap();
    for (n, f) in [("json", "decode_json"), ("sort", "sort_filter"), ("screen", "build_screen")] {
        let f = i.get_typed_func::<(), u32>(&store, f).unwrap();
        bench(n, || f.call(&mut store, ()).unwrap());
    }
    let f = i.get_typed_func::<u32, u32>(&store, "effects").unwrap();
    bench("effects", || f.call(&mut store, 1000).unwrap());
}
