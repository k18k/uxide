// For: UxideLottieView
{
  // Loaded with the first animation, so that no first screen waits for it.
  let library;
  const load = () => library ??= new Promise((done, failed) => {
    const script = document.createElement("script");
    script.src = "file:lottie_light.min.js";
    script.onload = () => done(globalThis.lottie);
    script.onerror = () => {
      library = undefined;
      failed(new Error("the code that plays it could not be loaded"));
    };
    document.head.append(script);
  });

  /** The files in a `.lottie` file, which is a ZIP archive: how to get each by its name. */
  const unzip = (bytes) => {
    const view = new DataView(bytes.buffer);
    let end = bytes.length - 22;
    while (end >= 0 && view.getUint32(end, true) !== 0x06054b50) end -= 1;
    if (end < 0) throw new Error("the file is not complete");
    const files = new Map();
    let at = view.getUint32(end + 16, true);
    for (let left = view.getUint16(end + 10, true); left > 0; left -= 1) {
      const isPacked = view.getUint16(at + 10, true) !== 0;
      const size = view.getUint32(at + 20, true);
      const place = view.getUint32(at + 42, true);
      const nameEnd = at + 46 + view.getUint16(at + 28, true);
      const name = new TextDecoder().decode(bytes.subarray(at + 46, nameEnd));
      const start = place + 30 + view.getUint16(place + 26, true) + view.getUint16(place + 28, true);
      const content = new Blob([bytes.subarray(start, start + size)]);
      files.set(name, () => isPacked ? new Response(content.stream().pipeThrough(new DecompressionStream("deflate-raw"))).blob() : content);
      at = nameEnd + view.getUint16(at + 30, true) + view.getUint16(at + 32, true);
    }
    return files;
  };

  /** Of several animations in one file the active one, or the first. */
  const chosen = async (files) => {
    const manifest = JSON.parse(await (await files.get("manifest.json")?.())?.text() ?? "{}");
    const id = manifest.activeAnimationId ?? manifest.initial?.animation ?? manifest.animations?.[0]?.id;
    const animation = files.get(`animations/${id}.json`) ?? files.get(`a/${id}.json`);
    if (!animation) throw new Error("there is no animation in the file");
    return animation();
  };

  const address = (picture, name) => new Promise((done, failed) => {
    const ending = name.split(".").pop().toLowerCase();
    const kind = { jpg: "jpeg", svg: "svg+xml" }[ending] ?? ending;
    const reader = new FileReader();
    reader.onload = () => done(reader.result);
    reader.onerror = () => failed(reader.error);
    reader.readAsDataURL(picture.slice(0, picture.size, `image/${kind}`));
  });

  const read = async (source) => {
    const answer = await fetch(source);
    if (!answer.ok) throw new Error(`status ${answer.status}`);
    const bytes = new Uint8Array(await answer.arrayBuffer());
    const files = bytes[0] === 0x50 && bytes[1] === 0x4b ? unzip(bytes) : new Map();
    const text = await (files.size ? await chosen(files) : new Blob([bytes])).text();
    let animation;
    try {
      animation = JSON.parse(text);
    } catch {
      // Below.
    }
    if (!Array.isArray(animation?.layers) || !animation.w) throw new Error("it is not a Lottie file");
    for (const asset of animation.assets ?? []) {
      // Without a width it is a sound or a part of the animation.
      if (typeof asset.p !== "string" || !asset.w || asset.p.startsWith("data:")) continue;
      const picture = files.get(`images/${asset.p}`) ?? files.get(`i/${asset.p}`);
      if (!picture) {
        throw new Error(`it needs the picture ${asset.p}, which is not in the file. Export it with its pictures inside, or as .lottie`);
      }
      Object.assign(asset, { p: await address(await picture(), asset.p), u: "", e: 1 });
    }
    // The player would fetch fonts from other servers. Those of the app are here.
    for (const font of animation.fonts?.list ?? []) Object.assign(font, { fPath: "", origin: 0, fFamily: `${font.fFamily}, system-ui` });
    return animation;
  };

  const calm = matchMedia("(prefers-reduced-motion: reduce)");

  customElements.define("uxide-lottie", class extends HTMLElement {
    static observedAttributes = ["aria-label"];

    connectedCallback() {
      this.style.overflow = "hidden";
      this.attributeChangedCallback();
      calm.addEventListener("change", this.follow);
      if (this.wanted && !this.opening) this.open();
    }

    disconnectedCallback() {
      // Or it was only moved to another place.
      queueMicrotask(() => {
        if (this.isConnected) return;
        calm.removeEventListener("change", this.follow);
        this.close();
      });
    }

    /** Without a name it is decoration. */
    attributeChangedCallback() {
      if (this.getAttribute("aria-label")) {
        this.setAttribute("role", "img");
        this.removeAttribute("aria-hidden");
      } else {
        this.setAttribute("aria-hidden", "true");
      }
    }

    set data(wanted) {
      const before = this.wanted;
      this.wanted = wanted;
      if (!this.isConnected) return;
      if (before?.source !== wanted.source) return this.open();
      if (!this.player) return;
      if (wanted.progress !== null && wanted.progress !== before.progress) this.jump(wanted.progress);
      if (wanted.playing && !before.playing && this.hasEnded) this.jump(0);
      this.follow();
    }

    async open() {
      const { source, repeat, cover } = this.wanted;
      this.close();
      if (!source) return;
      // One that comes back to the page goes on from where it was.
      const last = this.last?.source === source ? this.last : null;
      const opening = this.opening = {};
      try {
        const [lottie, animationData] = await Promise.all([load(), read(source)]);
        if (this.opening !== opening) return;
        this.player = lottie.loadAnimation({
          container: this, renderer: "svg", loop: repeat, autoplay: false, animationData,
          rendererSettings: { preserveAspectRatio: cover ? "xMidYMid slice" : "xMidYMid meet" },
        });
        this.shown = source;
        this.player.addEventListener("complete", () => {
          this.jump(1);
          this.end();
        });
        this.player.addEventListener("error", ({ nativeError }) => {
          if (this.opening !== opening) return;
          this.close();
          this.report({ error: String(nativeError?.message ?? nativeError) });
        });
        this.jump(last?.place ?? this.wanted.progress ?? 0);
        this.hasEnded = last?.hasEnded ?? false;
        this.follow();
      } catch (error) {
        if (this.opening === opening) this.report({ error: String(error?.message ?? error) });
      }
    }

    close() {
      this.opening = null;
      if (!this.player) return;
      this.last = { source: this.shown, place: this.player.currentFrame / this.player.totalFrames, hasEnded: this.hasEnded };
      this.player.destroy();
      this.player = null;
    }

    jump(place) {
      const { player } = this;
      this.hasEnded = false;
      // At its very last moment the layers are already gone.
      player.goToAndStop(Math.min(place * player.totalFrames, player.totalFrames - 0.01), true);
    }

    follow = () => {
      const { player, wanted } = this;
      if (!player) return;
      player.setSpeed(wanted.speed);
      if (!wanted.playing || this.hasEnded) return player.pause();
      if (!calm.matches || wanted.moves) return player.play();
      this.jump(wanted.still);
      if (!wanted.repeat) this.end();
    };

    end() {
      this.hasEnded = true;
      this.report({ ended: true });
    }

    report(event) {
      this.dispatchEvent(new CustomEvent("uxide", { detail: event }));
    }
  });
}
