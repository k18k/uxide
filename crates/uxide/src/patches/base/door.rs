//! The interpreter, and the functions that a package can call.

use std::fmt::Display;
use std::rc::Rc;

use super::Preview;
use crate::patches::protocol::{Change, Event, Reply, Wanted};
use wasmi::{Caller, Config, Engine, Error, ExternType, Instance, Linker, Memory, Module, Store, TypedFunc, Val};

#[derive(Default)]
struct Host {
    memory: Option<Memory>,
    changes: Vec<u8>,
    reply: Vec<u8>,
    /// What the package has printed, for the message of a panic.
    printed: Vec<u8>,
    is_on_top: Option<Box<dyn Fn(u32) -> bool>>,
    preview: Option<Rc<Preview>>,
}

/// The components of a package, and those of the app that it uses, with their properties.
#[derive(Clone, Default)]
pub struct Shapes {
    pub has: Vec<(String, String)>,
    pub needs: Vec<(String, String)>,
}

pub struct Door {
    store: Store<Host>,
    instance: Instance,
    memory: Memory,
    pub shapes: Shapes,
    room: TypedFunc<u32, u32>,
    event: TypedFunc<(), ()>,
}

fn text(error: impl Display) -> String {
    error.to_string()
}

impl Door {
    pub fn open(package: &[u8]) -> Result<Door, String> {
        let engine = Engine::new(&Config::default());
        let module = Module::new(&engine, package).map_err(|error| format!("this is no package: {error}"))?;
        let mut store = Store::new(&engine, Host::default());
        let instance = linker(&engine, &module)?.instantiate_and_start(&mut store, &module).map_err(text)?;
        let memory = instance.get_memory(&store, "memory").ok_or("the package has no memory")?;
        store.data_mut().memory = Some(memory);
        let version = function::<(), u32>(&instance, &store, "uxide_boundary")?.call(&mut store, ()).map_err(text)?;
        if version != crate::patches::protocol::VERSION {
            return Err(format!(
                "the package is for version {version} of the boundary, and this is {}",
                crate::patches::protocol::VERSION
            ));
        }
        if let Ok(start) = function::<(), ()>(&instance, &store, "_initialize") {
            start.call(&mut store, ()).map_err(text)?;
        }
        let mut shapes = Shapes::default();
        for export in module.exports() {
            let lists = [("uxide_shape_", &mut shapes.has), ("uxide_needs_", &mut shapes.needs)];
            for (prefix, list) in lists {
                let Some(name) = export.name().strip_prefix(prefix) else { continue };
                function::<(), ()>(&instance, &store, export.name())?.call(&mut store, ()).map_err(text)?;
                let shape = std::mem::take(&mut store.data_mut().changes);
                list.push((name.to_string(), String::from_utf8(shape).map_err(text)?));
            }
        }
        Ok(Door {
            instance,
            shapes,
            room: function(&instance, &store, "uxide_room")?,
            event: function(&instance, &store, "uxide_event")?,
            memory,
            store,
        })
    }

    pub fn is_on_top(&mut self, is_on_top: impl Fn(u32) -> bool + 'static) {
        self.store.data_mut().is_on_top = Some(Box::new(is_on_top));
    }

    /// What the package asks for is that of another app.
    pub fn is_of(&mut self, preview: Rc<Preview>) {
        self.store.data_mut().preview = Some(preview);
    }

    pub fn components(&self) -> Vec<String> {
        self.shapes.has.iter().map(|(name, _)| name.clone()).collect()
    }

    pub fn memory(&self) -> usize {
        self.memory.data_size(&self.store)
    }

    /// Hands one event to the package and returns what it wants to change, or why it
    /// has ended.
    pub fn send(&mut self, event: &Event) -> Result<Vec<Change>, String> {
        let bytes = crate::patches::protocol::write(event);
        // A package is entered at the component that it shall build.
        let enter = match event {
            Event::Mount { component, .. } => {
                function(&self.instance, &self.store, &format!("uxide_component_{component}"))?
            }
            _ => self.event,
        };
        self.store.data_mut().printed.clear();
        let outcome = self.room.call(&mut self.store, bytes.len() as u32).and_then(|room| {
            self.memory.write(&mut self.store, room as usize, &bytes).map_err(|error| Error::new(text(error)))?;
            enter.call(&mut self.store, ())
        });
        let host = self.store.data_mut();
        match outcome {
            Ok(()) => crate::patches::protocol::read(&std::mem::take(&mut host.changes)),
            Err(error) => {
                let printed = String::from_utf8_lossy(&host.printed).trim().to_string();
                Err(if printed.is_empty() { text(error) } else { printed })
            }
        }
    }
}

fn function<P: wasmi::WasmParams, R: wasmi::WasmResults>(
    instance: &Instance,
    store: &Store<Host>,
    name: &str,
) -> Result<TypedFunc<P, R>, String> {
    instance.get_typed_func(store, name).map_err(|_| format!("the package has no `{name}`"))
}

/// Bytes of the package. It names their place, so that can be wrong.
fn bytes(caller: &Caller<'_, Host>, at: u32, length: u32) -> Result<Vec<u8>, Error> {
    let memory = caller.data().memory.ok_or_else(|| Error::new("the package is not ready"))?;
    let (at, length) = (at as usize, length as usize);
    let found = memory.data(caller).get(at..).and_then(|rest| rest.get(..length));
    found.map(<[u8]>::to_vec).ok_or_else(|| Error::new("the package named a place outside of its memory"))
}

fn put(caller: &mut Caller<'_, Host>, at: u32, bytes: &[u8]) -> Result<(), Error> {
    let memory = caller.data().memory.ok_or_else(|| Error::new("the package is not ready"))?;
    memory.write(caller, at as usize, bytes).map_err(|error| Error::new(text(error)))
}

/// The app has the environment and the assets of its own project, and what it stores must not
/// meet that of another one.
fn answer_for(preview: &Preview, wanted: Wanted) -> Reply {
    let own = |key: String| format!("{}/{key}", preview.id);
    match wanted {
        Wanted::Env(name) => Reply::Text(preview.env.get(&name).cloned()),
        Wanted::Asset(path) => Reply::Text(Some(format!("{}{path}", preview.assets))),
        Wanted::Load(key) => answer(Wanted::Load(own(key))),
        Wanted::Save(key, value) => answer(Wanted::Save(own(key), value)),
        wanted => answer(wanted),
    }
}

fn answer(wanted: Wanted) -> Reply {
    let platform = crate::patches::inside::platform();
    match wanted {
        Wanted::Now => Reply::Number(platform.now()),
        Wanted::Timestamp => Reply::Number(platform.timestamp()),
        Wanted::Locale => Reply::Text(Some(platform.locale())),
        Wanted::LocalTime(at) => Reply::Text(Some(platform.local_time(at))),
        Wanted::TextSize(text, size, weight, font) => {
            let weight = super::element::WEIGHTS.get(usize::from(weight)).copied().unwrap_or(crate::Weight::Regular);
            let (width, above, height) = crate::canvas::measure(&text, size, weight, font.as_deref());
            Reply::Size(width, above, height)
        }
        Wanted::Env(name) => Reply::Text(platform.env(&name)),
        Wanted::Asset(path) => Reply::Text(Some(platform.asset(&path))),
        Wanted::HasModule(name) => Reply::Number(f64::from(platform.has_module(&name))),
        Wanted::OnTop(_) => Reply::Nothing,
        Wanted::Load(key) => Reply::Text(platform.storage_get(&key)),
        Wanted::Save(key, value) => {
            platform.storage_set(&key, value.as_deref());
            Reply::Nothing
        }
    }
}

/// The numbers of WASI for "done", "no such file" and "not here".
const DONE: i32 = 0;
const NO_FILE: i32 = 8;
const NOT_HERE: i32 = 52;

/// What `linker` has a function for.
const KNOWN: [(&str, &str); 9] = [
    ("uxide", "changes"),
    ("uxide", "ask"),
    ("uxide", "answer"),
    ("wasi_snapshot_preview1", "fd_write"),
    ("wasi_snapshot_preview1", "random_get"),
    ("wasi_snapshot_preview1", "clock_time_get"),
    ("wasi_snapshot_preview1", "environ_sizes_get"),
    ("wasi_snapshot_preview1", "environ_get"),
    ("wasi_snapshot_preview1", "proc_exit"),
];

fn linker(engine: &Engine, module: &Module) -> Result<Linker<Host>, String> {
    let mut linker = Linker::<Host>::new(engine);
    let mut add = || -> Result<(), wasmi::errors::LinkerError> {
        linker.func_wrap("uxide", "changes", |mut caller: Caller<'_, Host>, at: u32, length: u32| {
            let changes = bytes(&caller, at, length)?;
            caller.data_mut().changes = changes;
            Ok::<_, Error>(())
        })?;
        linker.func_wrap("uxide", "ask", |mut caller: Caller<'_, Host>, at: u32, length: u32| {
            let wanted = crate::patches::protocol::read(&bytes(&caller, at, length)?).map_err(Error::new)?;
            let reply = match wanted {
                Wanted::OnTop(id) => {
                    let is_on_top = caller.data().is_on_top.as_ref().is_none_or(|is_on_top| is_on_top(id));
                    Reply::Number(f64::from(is_on_top))
                }
                wanted => match caller.data().preview.clone() {
                    Some(preview) => answer_for(&preview, wanted),
                    None => answer(wanted),
                },
            };
            let reply = crate::patches::protocol::write(&reply);
            let length = reply.len() as u32;
            caller.data_mut().reply = reply;
            Ok::<_, Error>(length)
        })?;
        linker.func_wrap("uxide", "answer", |mut caller: Caller<'_, Host>, at: u32| {
            let reply = std::mem::take(&mut caller.data_mut().reply);
            put(&mut caller, at, &reply)
        })?;
        let wasi = "wasi_snapshot_preview1";
        linker.func_wrap(
            wasi,
            "fd_write",
            |mut caller: Caller<'_, Host>, _file: u32, parts: u32, count: u32, written: u32| {
                let mut all = Vec::new();
                for part in bytes(&caller, parts, count.saturating_mul(8))?.as_chunks::<8>().0 {
                    let [a, b, c, d, e, f, g, h] = *part;
                    all.extend(bytes(&caller, u32::from_le_bytes([a, b, c, d]), u32::from_le_bytes([e, f, g, h]))?);
                }
                put(&mut caller, written, &(all.len() as u32).to_le_bytes())?;
                caller.data_mut().printed.extend(all);
                Ok::<_, Error>(DONE)
            },
        )?;
        linker.func_wrap(wasi, "random_get", |mut caller: Caller<'_, Host>, at: u32, length: u32| {
            // Only for the order of a `HashMap`; a real base asks the system.
            use std::hash::{BuildHasher, RandomState};
            let random: Vec<u8> = (0..length).map(|at| RandomState::new().hash_one(at) as u8).collect();
            put(&mut caller, at, &random)?;
            Ok::<_, Error>(DONE)
        })?;
        linker.func_wrap(wasi, "clock_time_get", |mut caller: Caller<'_, Host>, clock: u32, _: u64, at: u32| {
            let milliseconds = if clock == 0 { crate::timestamp() } else { crate::now() };
            put(&mut caller, at, &((milliseconds * 1e6) as u64).to_le_bytes())?;
            Ok::<_, Error>(DONE)
        })?;
        linker.func_wrap(wasi, "environ_sizes_get", |mut caller: Caller<'_, Host>, count: u32, size: u32| {
            put(&mut caller, count, &[0; 4])?;
            put(&mut caller, size, &[0; 4])?;
            Ok::<_, Error>(DONE)
        })?;
        linker.func_wrap(wasi, "environ_get", |_: Caller<'_, Host>, _: u32, _: u32| DONE)?;
        linker.func_wrap(wasi, "proc_exit", |_: Caller<'_, Host>, _: u32| {
            Err::<(), _>(Error::new("the app has ended itself"))
        })?;
        Ok(())
    };
    add().map_err(text)?;
    for import in module.imports() {
        let (from, name) = (import.module(), import.name());
        let ExternType::Func(kind) = import.ty() else {
            return Err(format!("the package needs `{from}.{name}`, which this app does not have"));
        };
        if KNOWN.contains(&(from, name)) {
            continue;
        }
        // It has no folder yet, so there is no file. Everything else must be there.
        let number = match name {
            _ if from != "wasi_snapshot_preview1" => None,
            _ if name.starts_with("fd_") || name.starts_with("path_") => Some(NO_FILE),
            "sched_yield" | "poll_oneoff" => Some(NOT_HERE),
            _ => None,
        };
        let number = number.ok_or(format!("the package needs `{from}.{name}`, which this app does not have"))?;
        linker
            .func_new(from, name, kind.clone(), move |_, _, results| {
                results.iter_mut().for_each(|result| *result = Val::I32(number));
                Ok(())
            })
            .map_err(text)?;
    }
    Ok(linker)
}
