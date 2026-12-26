// For: UxideAwake
{
  let wanted = false;
  let lock = null;
  // The browser lets go when another tab is in front.
  const take = async () => {
    if (!wanted || lock || document.visibilityState !== "visible") return;
    try {
      const taken = await navigator.wakeLock?.request("screen");
      if (!taken) return;
      if (!wanted || lock) return void taken.release();
      lock = taken;
      taken.addEventListener("release", () => { if (lock === taken) lock = null; });
    } catch {
      // Not allowed now, such as with a low battery.
    }
  };
  document.addEventListener("visibilitychange", take);
  uxide.modules.UxideAwake = {
    keep({ on }) {
      wanted = on;
      if (on) return void take();
      lock?.release();
      lock = null;
    },
  };
}
