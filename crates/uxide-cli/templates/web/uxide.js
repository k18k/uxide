// Native modules in JavaScript. A module adds itself in a file in web/:
//
//   uxide.modules.Clock = {
//     zone() { return Intl.DateTimeFormat().resolvedOptions().timeZone; },
//     ticks(arguments, call) {
//       const timer = setInterval(() => call.reply(Date.now()), 1000);
//       call.onCancel(() => clearInterval(timer));
//     },
//   };
//
// A function gets its arguments by name. It returns its answer, or a promise
// of it; one that returns `Events` in Rust uses `call.reply` instead.
globalThis.uxide = {
  modules: {},

  /** The elements with an `element_ref`, by number. A module gets the element itself. */
  elements: new Map(),

  /** Called from Rust. Returns a function that cancels the call. */
  call(name, functionName, argumentsText, events, reply) {
    let cancelled = () => {};
    const answer = (value) => reply(JSON.stringify({ Ok: value === undefined ? null : value }));
    const fail = (error) => reply(JSON.stringify({ Err: String(error?.message ?? error) }));
    const module = this.modules[name];
    if (typeof module?.[functionName] !== "function") {
      const missing = module ? `uxide.modules.${name} has no function ${functionName}` : `there is no uxide.modules.${name}`;
      setTimeout(() => fail(missing));
      return cancelled;
    }
    const call = { reply: answer, fail, onCancel: (stop) => (cancelled = stop) };
    // Called at once, since a browser opens a file dialog only during a click.
    new Promise((done) => done(module[functionName](JSON.parse(argumentsText, (_, value) => value?.$element ? this.elements.get(value.$element) : value), call)))
      .then((value) => events || answer(value), fail);
    return () => cancelled();
  },
};

// The web half of crates/uxide/src/device.rs. A page has no safe place for
// secrets and shows no notifications while it is closed, so only
// files and dates. Sockets and transfers are the web half of network.rs.
uxide.modules.UxideFiles = {
  pick(accept, capture) {
    return new Promise((done) => {
      const input = document.createElement("input");
      input.type = "file";
      input.accept = accept;
      if (capture) input.setAttribute("capture", "environment");
      input.onchange = () => {
        const file = input.files[0];
        done(file && { url: URL.createObjectURL(file), name: file.name, mime: file.type, size: file.size });
      };
      input.oncancel = () => done(null);
      input.click();
    });
  },
  pickPhoto() { return this.pick("image/*", false); },
  takePhoto() { return this.pick("image/*", true); },
  pickFile() { return this.pick("", false); },
};

uxide.modules.UxideExports = {
  file({ name, mime, data }) {
    return new File([Uint8Array.from(atob(data), (letter) => letter.charCodeAt(0))], name, { type: mime });
  },
  download(file) {
    const link = document.createElement("a");
    link.href = URL.createObjectURL(file);
    link.download = file.name;
    link.click();
    setTimeout(() => URL.revokeObjectURL(link.href), 60_000);
  },
  async fileAt({ url, name, mime }) {
    const contents = await (await fetch(url)).blob();
    return new File([contents], name, { type: mime });
  },
  share(wanted) { return this.hand(this.file(wanted)); },
  async shareFile(wanted) { return this.hand(await this.fileAt(wanted)); },
  async saveFile(wanted) {
    this.download(await this.fileAt(wanted));
    return true;
  },
  async hand(file) {
    if (!navigator.canShare?.({ files: [file] })) return this.download(file);
    // Closing the share dialog is not a mistake.
    await navigator.share({ files: [file] }).catch((error) => {
      if (error.name !== "AbortError") throw error;
    });
  },
  save(wanted) {
    this.download(this.file(wanted));
    return true;
  },
};

uxide.modules.UxideDates = {
  pick(type, start) {
    return new Promise((done) => {
      const dialog = document.createElement("dialog");
      dialog.className = "uxide-dialog";
      dialog.innerHTML =
        '<form method="dialog" style="margin:0;flex-wrap:wrap"><input class="uxide-input" style="flex:1 0 100%" required>' +
        '<button class="uxide-button" value="" formnovalidate>Cancel</button><button class="uxide-button" value="ok">OK</button></form>';
      const input = dialog.querySelector("input");
      input.type = type;
      input.value = start;
      dialog.onclose = () => {
        dialog.remove();
        done(dialog.returnValue === "ok" && input.value ? input.value : null);
      };
      document.body.append(dialog);
      dialog.showModal();
    });
  },
  pickDate({ start }) { return this.pick("date", start); },
  pickTime({ start }) { return this.pick("time", start); },
};

uxide.modules.UxideSockets = {
  open: new Map(),
  connect({ id, url }, call) {
    const socket = new WebSocket(url);
    this.open.set(id, socket);
    socket.onopen = () => call.reply({ open: true });
    socket.onmessage = ({ data }) => {
      // Bytes have no way to Rust.
      if (typeof data === "string") call.reply({ text: data });
    };
    socket.onclose = ({ reason }) => call.reply({ closed: reason || "the connection was lost" });
    call.onCancel(() => {
      socket.onopen = socket.onmessage = socket.onclose = null;
      socket.close();
      if (this.open.get(id) === socket) this.open.delete(id);
    });
  },
  send({ id, text }) {
    this.open.get(id)?.send(text);
  },
};

uxide.modules.UxideTransfers = {
  // XMLHttpRequest, since `fetch` does not tell how much it has sent.
  request({ url, method, headers }, call, part) {
    const request = new XMLHttpRequest();
    request.open(method, url);
    for (const [name, value] of headers) request.setRequestHeader(name, value);
    let last = 0;
    part(request).onprogress = ({ loaded, total, lengthComputable }) => {
      if (performance.now() - last < 100 && loaded !== total) return;
      last = performance.now();
      call.reply({ bytes: loaded, total: lengthComputable ? total : null });
    };
    request.onerror = () => call.reply({ error: "The connection was lost" });
    call.onCancel(() => request.abort());
    return request;
  },
  download(wanted, call) {
    const request = this.request(wanted, call, (request) => request);
    request.responseType = "blob";
    request.onload = () => {
      if (request.status < 200 || request.status > 299) return call.reply({ status: request.status, body: "" });
      const contents = request.response;
      call.reply({ file: { url: URL.createObjectURL(contents), name: wanted.name, mime: contents.type, size: contents.size } });
    };
    request.send();
  },
  async upload(wanted, call) {
    const request = this.request(wanted, call, (request) => request.upload);
    request.onload = () => call.reply({ status: request.status, body: request.responseText });
    request.send(await (await fetch(wanted.file)).blob());
  },
};

// Where something scrolls to: for `stick_to_end` and `scroll_handle`.
uxide.scrolling = {
  atEnd: (element) => element.scrollTop + element.clientHeight >= element.scrollHeight - 2,
  stick(element) {
    let atEnd = true;
    const follow = () => { if (atEnd) element.scrollTop = element.scrollHeight; };
    element.addEventListener("scroll", () => { atEnd = this.atEnd(element); });
    new ResizeObserver(follow).observe(element);
    new MutationObserver(follow).observe(element, {
      // The rows of a `List` that are out of sight are a height in a style.
      childList: true, subtree: true, characterData: true, attributes: true, attributeFilter: ["style"],
    });
    // A picture gets its size when it is loaded, long after it was added.
    element.addEventListener("load", follow, true);
  },
  to(element, points) {
    // Once the changes of this moment are on the page.
    setTimeout(() => element.scrollTo({
      top: points ?? element.scrollHeight,
      behavior: document.hidden || matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth",
    }));
  },
};
