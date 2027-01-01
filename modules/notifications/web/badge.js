// For: UxideBadge
uxide.modules.UxideBadge = {
  // Not every browser has it, and some refuse while the app is not installed.
  set: async ({ count }) => {
    await navigator.setAppBadge?.(count).catch(() => {});
  },
};
