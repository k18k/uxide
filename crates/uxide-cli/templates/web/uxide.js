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
// secrets and shows no notifications while it is closed, so only files.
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
