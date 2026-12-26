// For: UxidePlayers
{
  const all = new Map();
  const seconds = (value) => (Number.isFinite(value) && value > 0 ? value : null);

  uxide.modules.UxidePlayers = {
    /** The element that plays, for the other files of this module. */
    get: (id) => all.get(id),

    open({ id, url }, call) {
      // It plays sounds as well, and can be shown later.
      const media = document.createElement("video");
      media.playsInline = true;
      media.preload = "auto";
      media.style.cssText = "width:100%;height:100%;display:block";
      let last = "";
      const report = () => {
        if (media.error) return call.reply({ error: media.error.message || "This cannot be played" });
        const state = media.ended ? "ended"
          : media.readyState < 3 && (!media.paused || media.readyState < 1) ? "loading"
          : media.paused ? "paused" : "playing";
        const now = { state, position: media.currentTime, duration: seconds(media.duration) };
        if (JSON.stringify(now) === last) return;
        last = JSON.stringify(now);
        call.reply(now);
      };
      for (const name of ["loadedmetadata", "canplay", "playing", "pause", "waiting", "ended", "timeupdate", "seeked", "durationchange", "error"]) {
        media.addEventListener(name, report);
      }
      media.src = url;
      all.set(id, media);
      call.onCancel(() => {
        media.pause();
        media.removeAttribute("src");
        media.load();
        if (all.get(id) === media) all.delete(id);
      });
    },

    async act({ id, what, value }) {
      const media = all.get(id);
      if (!media) return;
      if (what === "pause") media.pause();
      if (what === "seek") media.currentTime = value;
      if (what === "volume") { media.volume = value; media.muted = value === 0; }
      if (what === "rate") { media.defaultPlaybackRate = value; media.playbackRate = value; }
      if (what === "repeat") media.loop = value > 0;
      if (what === "full") this.full(media);
      if (what !== "play") return;
      try {
        await media.play();
      } catch (error) {
        // Paused again before it began, or the page was not tapped yet: the
        // state says that it does not play.
        if (!["AbortError", "NotAllowedError", "NotSupportedError"].includes(error.name)) throw error;
      }
    },

    full(media) {
      const hadControls = media.controls;
      const isLoose = !media.isConnected;
      if (isLoose) {
        media.style.position = "fixed";
        document.body.append(media);
      }
      media.controls = true;
      const back = () => {
        if (document.fullscreenElement === media) return;
        document.removeEventListener("fullscreenchange", back);
        media.removeEventListener("webkitendfullscreen", back);
        media.controls = hadControls;
        if (isLoose) { media.style.position = ""; media.remove(); }
      };
      document.addEventListener("fullscreenchange", back);
      // An iPhone has a way of its own, and an event of its own at the end.
      media.addEventListener("webkitendfullscreen", back);
      if (media.requestFullscreen) media.requestFullscreen().catch(back);
      else media.webkitEnterFullscreen?.();
    },

    sound({ url }) {
      new Audio(url).play().catch(() => {});
    },
  };

  customElements.define("uxide-video", class extends HTMLElement {
    set data({ player, controls, cover }) {
      this.wanted = { player, controls, cover };
      if (this.isConnected) this.show();
    }

    connectedCallback() {
      this.style.overflow = "hidden";
      if (this.wanted) this.show();
    }

    show() {
      const media = all.get(this.wanted.player);
      if (!media) return;
      media.controls = this.wanted.controls;
      media.style.objectFit = this.wanted.cover ? "cover" : "contain";
      if (media.parentElement !== this) this.replaceChildren(media);
    }
  });
}
