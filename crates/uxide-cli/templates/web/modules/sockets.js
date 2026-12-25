// For: UxideSockets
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
