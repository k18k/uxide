// For: UxideAccess
uxide.modules.UxideAccess = {
  async access({ ask, name }) {
    // Choosing a photo is the permission; a browser has no contacts.
    if (name === "photos") return "granted";
    // No browser asks this.
    if (name === "tracking") return "granted";
    if (name === "contacts") return "restricted";
    if (ask) await this.ask(name);
    if (name === "notifications") {
      return { granted: "granted", denied: "denied" }[globalThis.Notification?.permission] ?? "notAsked";
    }
    try {
      const { state } = await navigator.permissions.query({ name });
      if (state !== "prompt") return state;
    } catch {
      // Not every browser tells; then the answer to the question counts.
    }
    return this.answers?.[name] ?? "notAsked";
  },
  async ask(name) {
    let granted = true;
    try {
      if (name === "notifications") return void (await Notification.requestPermission());
      if (name === "geolocation") {
        await new Promise((done, fail) => navigator.geolocation.getCurrentPosition(done, (error) => (error.code === 1 ? fail(error) : done())));
      } else {
        const stream = await navigator.mediaDevices.getUserMedia(name === "camera" ? { video: true } : { audio: true });
        stream.getTracks().forEach((track) => track.stop());
      }
    } catch (error) {
      // Without a camera there is nothing to allow, and nobody has said no.
      if (error.name !== "NotAllowedError" && error.code !== 1) return;
      granted = false;
    }
    (this.answers ??= {})[name] = granted ? "granted" : "denied";
  },
};
