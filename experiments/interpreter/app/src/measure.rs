use std::hint::black_box;
use std::time::Instant;
use wasmi::*;

pub const WORK: [(&str, u32, &str); 6] = [
    ("decode_json", 0, "Decode 3,000 records"),
    ("sort_filter", 0, "Sort 10,000 records"),
    ("effects", 1000, "1,000 signal updates"),
    ("small_calls", 1000, "1,000 host calls"),
    ("large_call", 1000, "The same in one call"),
    ("build_screen", 0, "Screen of 200 elements"),
];

fn median(mut run: impl FnMut()) -> f64 {
    run();
    let (begin, mut times) = (Instant::now(), Vec::new());
    while times.len() < 5 || (begin.elapsed().as_millis() < 700 && times.len() < 2000) {
        let start = Instant::now();
        run();
        times.push(start.elapsed().as_secs_f64() * 1e3);
    }
    times.sort_by(f64::total_cmp);
    times[times.len() / 2]
}

/// Milliseconds and the answer, to see that both did the same.
pub fn native() -> Vec<(f64, u32)> {
    guest::prepare();
    WORK.iter()
        .map(|(name, times, _)| {
            let run = || match *name {
                "decode_json" => guest::decode_json(),
                "sort_filter" => guest::sort_filter(),
                "effects" => guest::effects(*times),
                "small_calls" => guest::small_calls(*times),
                "large_call" => guest::large_call(*times),
                _ => guest::build_screen(),
            };
            (median(|| { black_box(run()); }), if *name == "effects" { 0 } else { run() })
        })
        .collect()
}

fn linker(engine: &Engine, module: &Module) -> Result<Linker<f64>, String> {
    let mut linker = Linker::<f64>::new(engine);
    let text = |error: wasmi::errors::LinkerError| error.to_string();
    for import in module.imports() {
        let ExternType::Func(kind) = import.ty() else { continue };
        if import.module() != "host" {
            let name = import.name().to_string();
            linker.func_new(import.module(), import.name(), kind.clone(), move |_, _, _| Err(Error::new(format!("no {name}")))).map_err(text)?;
        }
    }
    linker.func_wrap("host", "set_number", |mut caller: Caller<f64>, id: u32, property: u32, value: f64| *caller.data_mut() += value + f64::from(id ^ property)).map_err(text)?;
    linker.func_wrap("host", "set_text", |mut caller: Caller<f64>, id: u32, at: u32, length: u32| {
        let memory = caller.get_export("memory").and_then(Extern::into_memory).unwrap();
        let (bytes, sum) = memory.data_and_store_mut(&mut caller);
        *sum += std::str::from_utf8(&bytes[at as usize..][..length as usize]).unwrap().len() as f64 + f64::from(id);
    }).map_err(text)?;
    linker.func_wrap("host", "apply", |mut caller: Caller<f64>, at: u32, length: u32| {
        let memory = caller.get_export("memory").and_then(Extern::into_memory).unwrap();
        let (bytes, sum) = memory.data_and_store_mut(&mut caller);
        *sum += guest::read_all(&bytes[at as usize..][..length as usize]);
    }).map_err(text)?;
    Ok(linker)
}

const PACKAGE: &[u8] = include_bytes!("../../guest/target/wasm32-unknown-unknown/release/guest.wasm");

fn engine(lazy: bool) -> Engine {
    let mut config = Config::default();
    config.compilation_mode(if lazy { CompilationMode::Lazy } else { CompilationMode::Eager });
    Engine::new(&config)
}

pub fn interpreted() -> Result<Vec<(f64, u32)>, String> {
    let text = |error: Error| error.to_string();
    let engine = engine(false);
    let module = Module::new(&engine, PACKAGE).map_err(text)?;
    let mut store = Store::new(&engine, 0.0);
    let instance = linker(&engine, &module)?.instantiate_and_start(&mut store, &module).map_err(text)?;
    instance.get_typed_func::<(), u32>(&store, "prepare").map_err(text)?.call(&mut store, ()).map_err(text)?;
    let mut all = Vec::new();
    for (name, times, _) in WORK {
        let mut run = || match times {
            0 => instance.get_typed_func::<(), u32>(&store, name).unwrap().call(&mut store, ()).unwrap(),
            times => instance.get_typed_func::<u32, u32>(&store, name).unwrap().call(&mut store, times).unwrap(),
        };
        all.push((median(|| { black_box(run()); }), if name == "effects" { 0 } else { run() }));
    }
    Ok(all)
}

/// Loading the package lazily, a second instance, and loading up to the first screen.
pub fn start() -> Result<[f64; 3], String> {
    let load = median(|| { black_box(Module::new(&engine(true), PACKAGE).unwrap()); });
    let shared = engine(true);
    let module = Module::new(&shared, PACKAGE).map_err(|error| error.to_string())?;
    let ready = linker(&shared, &module)?;
    let again = median(|| { let mut store = Store::new(&shared, 0.0); black_box(ready.instantiate_and_start(&mut store, &module).unwrap()); });
    let first = median(|| {
        let engine = engine(true);
        let module = Module::new(&engine, PACKAGE).unwrap();
        let mut store = Store::new(&engine, 0.0);
        let instance = linker(&engine, &module).unwrap().instantiate_and_start(&mut store, &module).unwrap();
        instance.get_typed_func::<(), u32>(&store, "build_screen").unwrap().call(&mut store, ()).unwrap();
    });
    Ok([load, again, first])
}
