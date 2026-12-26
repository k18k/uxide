// For: UxideNowPlaying
uxide.modules.UxideNowPlaying = {
  show({ id, title, artist }) {
    const media = uxide.modules.UxidePlayers.get(id);
    // Browsers go on with sounds by themselves; this is for the lock screen.
    if (!media || !navigator.mediaSession) return;
    navigator.mediaSession.metadata = new MediaMetadata({ title, artist });
    const skip = (seconds) => () => { media.currentTime = Math.max(0, media.currentTime + seconds); };
    const actions = {
      play: () => media.play(),
      pause: () => media.pause(),
      seekbackward: skip(-15),
      seekforward: skip(15),
      seekto: ({ seekTime }) => { media.currentTime = seekTime; },
    };
    for (const [name, run] of Object.entries(actions)) {
      try {
        navigator.mediaSession.setActionHandler(name, run);
      } catch {
        // Not every browser knows all of them.
      }
    }
  },
};
