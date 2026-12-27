// Makes PDF documents. Written by `uxpdf build wasm`: changes are overwritten.
//
//     import { DOCUMENT } from "./MODULE.js";
//     const pdf = await DOCUMENT({ month: "May" }); // a Uint8Array

let module = null;
let instance = null;

/** Loads the module from somewhere else: its bytes, a Response, or a WebAssembly.Module. Not needed otherwise. */
export function init(source) {
  instance = null;
  module = (async () => {
    source = await source;
    if (source instanceof WebAssembly.Module) return source;
    if (typeof Response !== "undefined" && source instanceof Response) source = await source.arrayBuffer();
    return WebAssembly.compile(source);
  })();
  return module.then(() => {});
}

async function load() {
  const address = new URL("./MODULE.wasm", import.meta.url);
  if (address.protocol !== "file:") return init(fetch(address));
  // Node, Deno and Bun do not fetch files.
  const files = "node:fs/promises"; // Not written into the import, where bundlers for the web look for it.
  const { readFile } = await import(/* @vite-ignore */ /* webpackIgnore: true */ files);
  return init(readFile(address));
}

async function make(index, input) {
  if (!module) await load();
  instance ??= await WebAssembly.instantiate(await module);
  const wasm = instance.exports;
  const put = (bytes) => {
    const at = wasm.uxpdf_room(bytes.length);
    new Uint8Array(wasm.memory.buffer, at, bytes.length).set(bytes);
    return at;
  };
  // For documents with a password.
  wasm.uxpdf_seed(put(crypto.getRandomValues(new Uint8Array(32))), 32);
  let bytes = input;
  if (input === undefined) bytes = new Uint8Array();
  else if (typeof input === "string") bytes = new TextEncoder().encode(input);
  else if (input instanceof ArrayBuffer) bytes = new Uint8Array(input);
  else if (!(input instanceof Uint8Array)) bytes = new TextEncoder().encode(JSON.stringify(input));

  const at = put(bytes);
  const answer = () => new Uint8Array(wasm.memory.buffer, wasm.uxpdf_answer(), wasm.uxpdf_length()).slice();
  let failed;
  try {
    failed = wasm.uxpdf_make(index, at, bytes.length);
  } catch (error) {
    // A panic. This instance is broken now; the next call gets a new one.
    instance = null;
    throw new Error(new TextDecoder().decode(answer()) || String(error));
  }
  const result = answer();
  wasm.uxpdf_done();
  if (failed) throw new Error(new TextDecoder().decode(result));
  return result;
}
