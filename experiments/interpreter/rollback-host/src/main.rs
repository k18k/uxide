//! What is left after a panic: carrying on as it is, or going back to a copy of
//! the memory from before the event.
use std::time::Instant;
use wasmi::*;
use wasmi_wasi::{WasiCtx, WasiCtxBuilder};

struct Package { store: Store<WasiCtx>, instance: Instance }

impl Package {
    fn new(engine: &Engine, module: &Module) -> Self {
        let mut store = Store::new(engine, WasiCtxBuilder::new().build());
        let mut linker = Linker::new(engine);
        wasmi_wasi::add_to_linker(&mut linker, |ctx| ctx).unwrap();
        for import in module.imports() {
            if let (false, ExternType::Func(kind)) = (import.module().starts_with("wasi"), import.ty()) {
                let name = import.name().to_string();
                linker.func_new(import.module(), import.name(), kind.clone(), move |_, _, _| Err(Error::new(format!("no {name}")))).unwrap();
            }
        }
        let instance = linker.instantiate_and_start(&mut store, module).unwrap();
        if let Ok(begin) = instance.get_typed_func::<(), ()>(&store, "_initialize") { begin.call(&mut store, ()).unwrap(); }
        instance.get_typed_func::<(), ()>(&store, "start").unwrap().call(&mut store, ()).unwrap();
        Package { store, instance }
    }
    fn tap(&mut self, which: u32) -> bool { self.instance.get_typed_func::<u32, ()>(&self.store, "tap").unwrap().call(&mut self.store, which).is_ok() }
    fn shown(&mut self) -> Option<u32> { self.instance.get_typed_func::<(), u32>(&self.store, "shown").unwrap().call(&mut self.store, ()).ok() }
    fn stack(&self) -> Global { self.instance.get_global(&self.store, "__stack_pointer").expect("exported") }
    fn copy(&self, into: &mut Vec<u8>) -> Val {
        let data = self.instance.get_memory(&self.store, "memory").unwrap().data(&self.store);
        into.resize(data.len(), 0);
        into.copy_from_slice(data);
        self.stack().get(&self.store)
    }
    fn go_back(&mut self, copy: &[u8], stack: Val) {
        let memory = self.instance.get_memory(&self.store, "memory").unwrap();
        let data = memory.data_mut(&mut self.store);
        // Memory only grows: what is new since the copy is free for the copy's allocator.
        data[..copy.len()].copy_from_slice(copy);
        data[copy.len()..].fill(0);
        self.stack().set(&mut self.store, stack).unwrap();
    }
}

fn main() {
    let bytes = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let engine = Engine::default();
    let module = Module::new(&engine, &bytes[..]).unwrap();
    for (which, name) in [(1, "handler"), (2, "update"), (3, "effect")] {
        for back in [false, true] {
            let mut package = Package::new(&engine, &module);
            assert!(package.tap(0) && package.shown() == Some(2));
            let (mut copy, stack) = (Vec::new(), package.stack().get(&package.store));
            package.copy(&mut copy);
            assert!(!package.tap(which), "it should panic");
            if back { package.go_back(&copy, stack) } else { let stack = stack.clone(); package.stack().set(&mut package.store, stack).unwrap() }
            let (seen, taps) = (package.shown(), (0..3).filter(|_| package.tap(0)).count());
            println!("panic in {name:8} {}: shows {seen:?} (2 before), then {taps} of 3 taps work, shows {:?}", if back { "go back " } else { "carry on" }, package.shown());
        }
    }
    let mut package = Package::new(&engine, &module);
    let mut copy = Vec::new();
    package.copy(&mut copy);
    let median = |mut run: Box<dyn FnMut() + '_>| { let mut all: Vec<f64> = (0..301).map(|_| { let start = Instant::now(); run(); start.elapsed().as_secs_f64() * 1e6 }).collect(); all.sort_by(f64::total_cmp); all[150] };
    let used = copy.iter().rposition(|byte| *byte != 0).unwrap_or(0);
    println!("memory {:.1} MB, used up to {:.1} MB", copy.len() as f64 / 1e6, used as f64 / 1e6);
    println!("copy {:.0} us", median(Box::new(|| { package.copy(&mut copy); })));
    for size in [16, 64, 256] {
        let (from, mut to) = (vec![1_u8; size << 20], vec![0_u8; size << 20]);
        println!("copy of {size} MB: {:.2} ms", median(Box::new(|| to.copy_from_slice(std::hint::black_box(&from)))) / 1e3);
    }
    println!("tap  {:.0} us", median(Box::new(|| { package.tap(0); })));
    println!("restart {:.0} us", median(Box::new(|| { Package::new(&engine, &module); })));
}
