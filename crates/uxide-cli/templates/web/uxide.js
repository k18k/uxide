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
    new Promise((done) => done(module[functionName](JSON.parse(argumentsText), call)))
      .then((value) => events || answer(value), fail);
    return () => cancelled();
  },
};

// The web half of crates/uxide/src/device.rs. A page has no safe place for
// secrets and shows no notifications while it is closed, so only
// files and dates.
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
  async share(wanted) {
    const file = this.file(wanted);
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
