# Hosting a web app

This page says what to set at the host of a web app: where unknown addresses go, what browsers may keep, and compression. `uxide build web` makes a folder of files, and any host for static files can serve it. Uxide does not render pages on a server, and does not plan to.

## Unknown addresses

A link like `/orders/7` names a screen, not a file. The host should answer every address without a file with `index.html`. For hosts that cannot, there is a `404.html` with the same contents.

If the app is not at the top of its domain, say so before you build: `base = "/app/"` under `[web]` in `uxide.toml`.

## Caching

Everything in `pkg/` has a fingerprint in its name, such as `pkg/shop_bg.8075bd639461951c.wasm`. When the app changes, the name does, so a browser may keep these files for ever and never has to ask. Since 0.2. Everything else keeps its name, and the browser should ask each time:

| Files | `Cache-Control` |
|---|---|
| `pkg/*` | `public, max-age=31536000, immutable` |
| the rest, above all `index.html` | `no-cache` |

`no-cache` lets the browser keep a file, but it asks whether there is a newer one. Without it some visitors would see the old version for hours.

**Netlify and Cloudflare Pages** read the file `_headers`, which the build has written. The rest is what they do by themselves.

**nginx:**

```nginx
location /pkg/ {
    add_header Cache-Control "public, max-age=31536000, immutable";
    gzip on;
    gzip_types text/javascript application/javascript application/wasm;
}
location / {
    add_header Cache-Control "no-cache";
    try_files $uri /index.html;
}
```

**Caddy:**

```caddy
root * /srv/shop
encode zstd gzip
header Cache-Control "no-cache"
header /pkg/* Cache-Control "public, max-age=31536000, immutable"
try_files {path} /index.html
file_server
```

**Vercel**, in `vercel.json` next to the files:

```json
{
  "rewrites": [{ "source": "/(.*)", "destination": "/index.html" }],
  "headers": [{
    "source": "/pkg/(.*)",
    "headers": [{ "key": "Cache-Control", "value": "public, max-age=31536000, immutable" }]
  }]
}
```

**GitHub Pages** has no settings for this: it keeps everything for ten minutes. That works, only not as well.

Upload a new version in this order if your host does not switch all files at once: first `pkg/`, then the rest. Leave the files of the last version in `pkg/` for a while, for pages that are being opened at that moment.

## Compression

WebAssembly gets three times smaller on its way, but only if the host does it. Look at the `.wasm` file in the network tab of your browser: `Content-Encoding` should say `br`, `zstd` or `gzip`.

If `brotli` is installed on your computer, `uxide build web` writes a `.br` file next to each file in `pkg/`, with the strongest compression, which takes too long for a host to do on request. Since 0.2. nginx gives them out with [`brotli_static`](https://github.com/google/ngx_brotli), Caddy with `file_server { precompressed br }`.

## Only the difference

After a small change most of the code is the same as before. With [Compression Dictionary Transport](https://developer.mozilla.org/en-US/docs/Web/HTTP/Guides/Compression_dictionary_transport) a browser uses the version it has as a dictionary and downloads only what is new. An update of a few kilobytes is possible that way.

This is an extra and never something the app needs: at the end of 2026 only browsers made from Chromium do it, and the host has to take part:

1. The answer for the module carries `Use-As-Dictionary: match="/pkg/shop_bg.*"`. That line is in `_headers` already.
2. On the next visit the browser asks for the new module with `Available-Dictionary`, the SHA-256 of the one it has, and `dcb` or `dcz` in `Accept-Encoding`.
3. The host answers with the module compressed against that version, with `Content-Encoding: dcb` or `dcz` and `Vary: Accept-Encoding, Available-Dictionary`. For any other browser it sends the usual file.

To make such a file for the last version by hand: `brotli --dictionary=old.wasm new.wasm`, or `zstd --patch-from=old.wasm new.wasm`; the format puts a short header with the hash of the dictionary in front.

Without a host that does this, the `Use-As-Dictionary` line does nothing.
