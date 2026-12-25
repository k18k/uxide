// For: UxideTransfers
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
    request.onload = () => {
      const headers = request.getAllResponseHeaders().trim().split("\r\n").map((line) => line.split(/: (.*)/s).slice(0, 2));
      call.reply({ status: request.status, body: request.responseText, headers });
    };
    request.send(await (await fetch(wanted.file)).blob());
  },
};
