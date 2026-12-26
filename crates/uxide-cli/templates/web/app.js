// Loads the app, compiled from Rust to WebAssembly into pkg/.
import init from "./pkg/{{lib}}.js";

// A worker of the app starts the same code.
uxide.app = { init, url: new URL("./pkg/{{lib}}.js", import.meta.url).href };
init();
