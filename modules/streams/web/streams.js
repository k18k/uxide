// For: UxideStreams
uxide.modules.UxideStreams = {
  // Not an `EventSource`, which can neither send headers nor a `POST`.
  async open({ url, headers, body }, call) {
    const control = new AbortController();
    let isStopped = false;
    let silence;
    call.onCancel(() => {
      isStopped = true;
      clearTimeout(silence);
      control.abort();
    });
    // The server says something at least every 15 seconds.
    const listen = () => {
      clearTimeout(silence);
      silence = setTimeout(() => control.abort(), 45000);
    };
    let end = { closed: "ended by the server" };
    try {
      listen();
      const answer = await fetch(url, { method: "POST", headers, body, cache: "no-store", signal: control.signal });
      if (answer.status !== 200) {
        end = { refused: answer.status, body: await answer.text() };
      } else {
        if (!isStopped) call.reply({ open: true });
        const parts = answer.body.pipeThrough(new TextDecoderStream()).getReader();
        for (;;) {
          const { done, value } = await parts.read();
          if (done || isStopped) break;
          listen();
          call.reply({ text: value });
        }
      }
    } catch (error) {
      end = { closed: String(error) };
    }
    clearTimeout(silence);
    if (!isStopped) call.reply(end);
  },
};
