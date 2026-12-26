// For: UxideJobs
uxide.modules.UxideJobs = {
  // Runs a function of the app in a worker, which has the same code and a memory of its own.
  run(work, call) {
    const { init, url } = uxide.app ?? {};
    const source = `import init from ${JSON.stringify(url)};
      onmessage = ({ data }) => {
        postMessage({ ready: true });
        globalThis.uxideJob = data;
        init({ module_or_path: data.code }).catch((error) => postMessage({ error: String(error?.message ?? error) }));
      };`;
    const page = URL.createObjectURL(new Blob([source], { type: "text/javascript" }));
    let worker;
    let isReady = false;
    const stop = () => {
      worker?.terminate();
      URL.revokeObjectURL(page);
    };
    // A page can forbid workers. Then the app does the work itself.
    const give_up = () => {
      stop();
      call.reply({ missing: true });
    };
    call.onCancel(stop);
    if (!url) return give_up();
    try {
      worker = new Worker(page, { type: "module" });
    } catch {
      return give_up();
    }
    worker.onmessage = ({ data }) => {
      if (data.ready) return void (isReady = true);
      if (data.report === undefined) stop();
      call.reply(data);
    };
    worker.onerror = (event) => {
      event.preventDefault();
      if (!isReady) return give_up();
      stop();
      call.reply({ error: event.message ?? "The work in the background failed" });
    };
    // The compiled code goes along, so it is not loaded again and always the same.
    worker.postMessage({ ...work, code: init.__wbindgen_wasm_module });
  },
};
