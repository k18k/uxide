// For: UxideSockets
uxide.modules.UxideSockets = {
  open: new Map(),
  connect({ id, url }, call) {
    const socket = new WebSocket(url);
    socket.binaryType = "arraybuffer";
    this.open.set(id, socket);
    socket.onopen = () => call.reply({ open: true });
    socket.onmessage = ({ data }) => {
      if (typeof data === "string") return call.reply({ text: data });
      const letters = Array.from(new Uint8Array(data), (byte) => String.fromCharCode(byte));
      call.reply({ bytes: btoa(letters.join("")) });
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
  sendBytes({ id, bytes }) {
    this.open.get(id)?.send(Uint8Array.from(atob(bytes), (letter) => letter.charCodeAt(0)));
  },
};
