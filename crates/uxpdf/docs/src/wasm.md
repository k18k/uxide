# Browser and Node

`uxpdf build wasm` puts three files into `dist`: the module, a JavaScript file with a function for each document, and its types for
TypeScript.

```bash
uxpdf build wasm
```

```js
import { invoice } from "./dist/my-invoice.js";

const pdf = await invoice({ number: "17", items: [] }); // a Uint8Array
```

An object becomes JSON. A string and bytes are passed as they are. Data that does not fit rejects the promise with the message.

In a browser, show or save it:

```js
const address = URL.createObjectURL(new Blob([pdf], { type: "application/pdf" }));
window.open(address);
```

The data never leaves the browser. In Node, write the bytes to a file or send them:

```js
await fs.writeFile("invoice.pdf", await invoice(data));
```

- The module is loaded at the first call, from beside the JavaScript file. Bundlers such as Vite find it there.
- Where files are loaded in a special way, as in Cloudflare Workers, give the module to `init` first: `await init(module)`.
- It is about 2 MB, less than half of that when the server compresses it. The fonts are the largest part.

Tested are Node and the engines of Chrome, Firefox and Safari.
