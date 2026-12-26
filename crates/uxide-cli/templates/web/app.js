// Loads the app, compiled from Rust to WebAssembly into pkg/.
import init from "./{{web_glue}}";

const address = new URL("./{{web_code}}", import.meta.url);
const size = {{web_size}};

/** Follows the code while it arrives. */
async function count(body) {
  let arrived = 0;
  for (const reader = body.getReader(); ; ) {
    const { done, value } = await reader.read();
    if (done) return;
    arrived += value.length;
    uxide.splash.progress(arrived / size);
  }
}

try {
  const response = await fetch(address);
  if (!response.ok) throw new Error(`${address} answered with ${response.status}`);
  // A copy, since the browser keeps what it has compiled only for the first one.
  if (response.body) count(response.clone().body).catch(() => {});
  const isNamed = response.headers.get("Content-Type")?.startsWith("application/wasm");
  // Some hosts give it out as any file; then it is compiled once it is all there.
  const code = await (isNamed ? WebAssembly.compileStreaming(response) : response.arrayBuffer().then(WebAssembly.compile));
  // A worker of the app starts the same code.
  uxide.app = { url: new URL("./{{web_glue}}", import.meta.url).href, code };
  await init({ module_or_path: code });
  uxide.splash.appIsThere();
} catch (error) {
  // An app that stopped has said why; without the code there is nobody to say it.
  if (error instanceof WebAssembly.RuntimeError) uxide.splash.end();
  else uxide.splash.offerAnotherTry();
  throw error;
}
