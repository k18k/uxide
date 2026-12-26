// For: UxideTurning
uxide.modules.UxideTurning = {
  async lock({ orientation }) {
    try {
      if (orientation) await screen.orientation.lock(orientation.toLowerCase());
      else screen.orientation.unlock();
    } catch {
      // Only a page that fills the screen may turn it.
    }
  },
};
