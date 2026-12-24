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
    Promise.resolve()
      .then(() => module[functionName](JSON.parse(argumentsText), call))
      .then((value) => events || answer(value), fail);
    return () => cancelled();
  },
};
