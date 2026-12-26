use wasmi::*;
use wasmi_wasi::{WasiCtx, WasiCtxBuilder, sync::{Dir, ambient_authority}};

fn main() {
    let folder = std::env::args().nth(2).unwrap();
    let bytes = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let engine = Engine::default();
    let module = Module::new(&engine, &bytes[..]).unwrap();
    println!("imports: {:?}", module.imports().map(|i| format!("{}.{}", i.module(), i.name())).collect::<Vec<_>>().iter().take(40).collect::<Vec<_>>());
    for probe in ["clock", "instant", "files", "outside", "random", "print", "thread", "catch", "signals"] {
        let data = Dir::open_ambient_dir(&folder, ambient_authority()).unwrap();
        let ctx = WasiCtxBuilder::new().inherit_stdout().inherit_stderr().preopened_dir(data, "/data").unwrap().build();
        let mut store: Store<WasiCtx> = Store::new(&engine, ctx);
        let mut linker = Linker::new(&engine);
        wasmi_wasi::add_to_linker(&mut linker, |ctx| ctx).unwrap();
        for import in module.imports() {
            if let (false, ExternType::Func(kind)) = (import.module().starts_with("wasi"), import.ty()) {
                let name = import.name().to_string();
                linker.func_new(import.module(), import.name(), kind.clone(), move |_, _, _| Err(Error::new(format!("no {name}")))).unwrap();
            }
        }
        let instance = match linker.instantiate_and_start(&mut store, &module) { Ok(i) => i, Err(e) => { println!("{probe}: does not start: {e}"); continue } };
        if let Ok(start) = instance.get_typed_func::<(), ()>(&store, "_initialize") { start.call(&mut store, ()).unwrap(); }
        match instance.get_typed_func::<(), u32>(&store, probe).unwrap().call(&mut store, ()) {
            Ok(1) => println!("{probe}: works"),
            Ok(n) => println!("{probe}: error ({n})"),
            Err(error) => println!("{probe}: the package ends: {}", error.to_string().lines().next().unwrap_or_default()),
        }
    }
}
