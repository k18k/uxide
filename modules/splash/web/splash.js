// For: UxideSplash
uxide.modules.UxideSplash = {
  keep() { uxide.splash.isKept = true; },
  hide() { uxide.splash.isKept = false; uxide.splash.end(); },
};
