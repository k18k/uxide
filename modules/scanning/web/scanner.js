// For: UxideScanner
uxide.modules.UxideScanner = {
  async scan({ hint }) {
    const kinds = (await globalThis.BarcodeDetector?.getSupportedFormats?.()) ?? [];
    if (kinds.length === 0) throw new Error("This browser cannot read codes");
    let stream;
    try {
      stream = await navigator.mediaDevices.getUserMedia({ video: { facingMode: "environment" } });
    } catch (error) {
      throw new Error(error.name === "NotAllowedError" ? "The app may not use the camera" : `The camera does not answer: ${error.message}`);
    }
    // Over everything, and the page below it stands still.
    const screen = document.createElement("dialog");
    screen.setAttribute("aria-label", hint);
    screen.style.cssText = "border:0;padding:0;margin:0;width:100vw;height:100dvh;max-width:none;max-height:none;background:#000";
    const video = Object.assign(document.createElement("video"), { srcObject: stream, muted: true, playsInline: true });
    video.style.cssText = "width:100%;height:100%;object-fit:cover;display:block";
    const text = Object.assign(document.createElement("div"), { textContent: hint });
    text.style.cssText = "position:absolute;inset:auto 24px calc(32px + env(safe-area-inset-bottom));color:#fff;text-align:center;text-shadow:0 1px 3px #000";
    const close = Object.assign(document.createElement("button"), { textContent: "✕" });
    close.setAttribute("aria-label", "Close");
    close.style.cssText = "position:absolute;top:calc(12px + env(safe-area-inset-top));right:16px;width:44px;height:44px;border:0;border-radius:22px;background:#0008;color:#fff;font-size:18px";
    screen.append(video, text, close);
    document.body.append(screen);
    screen.showModal();
    try {
      await video.play();
      const detector = new BarcodeDetector({ formats: kinds.filter((kind) => kind !== "unknown") });
      let isOpen = true;
      close.onclick = () => (isOpen = false);
      screen.oncancel = () => (isOpen = false);
      while (isOpen) {
        const [code] = await detector.detect(video).catch(() => []);
        // The same code as an EAN with a 0 in front, which is what an iPhone reads.
        const zero = code?.format === "upc_a" && code.rawValue.length === 12 ? "0" : "";
        if (code) return { text: zero + code.rawValue, kind: code.format.replaceAll("_", "").replace("qrcode", "qr").replace("upca", "ean13") };
        await new Promise((next) => setTimeout(next, 120));
      }
      return null;
    } finally {
      stream.getTracks().forEach((track) => track.stop());
      screen.remove();
    }
  },
};
