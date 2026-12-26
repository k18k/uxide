// For: UxideNowPlaying
{
  /** The player on the lock screen. */
  let shown;

  const on = (name, run) => {
    try {
      navigator.mediaSession?.setActionHandler(name, run);
    } catch {
      // Not every browser knows all of them.
    }
  };

  /** A browser shows a button only if there is a function for it. */
  const showButtons = () => {
    for (const [name, action] of [["next", "nexttrack"], ["previous", "previoustrack"]]) {
      const listening = shown?.buttons?.[name] ?? [];
      // The app may load another title at once, which changes the list.
      on(action, listening.length ? () => [...listening].forEach((call) => call.reply(null)) : null);
    }
  };

  uxide.modules.UxideNowPlaying = {
    show({ id, title, artist }) {
      const media = uxide.modules.UxidePlayers.get(id);
      // Browsers go on with sounds by themselves; this is for the lock screen.
      if (!media || !navigator.mediaSession) return;
      shown = media;
      navigator.mediaSession.metadata = new MediaMetadata({ title, artist });
      const skip = (seconds) => () => { media.currentTime = Math.max(0, media.currentTime + seconds); };
      on("play", () => media.play());
      on("pause", () => media.pause());
      on("seekbackward", skip(-15));
      on("seekforward", skip(15));
      on("seekto", ({ seekTime }) => { media.currentTime = seekTime; });
      showButtons();
    },

    button({ id, name }, call) {
      const media = uxide.modules.UxidePlayers.get(id);
      if (!media) return;
      media.buttons ??= { next: [], previous: [] };
      media.buttons[name].push(call);
      showButtons();
      call.onCancel(() => {
        media.buttons[name] = media.buttons[name].filter((other) => other !== call);
        showButtons();
      });
    },
  };
}
