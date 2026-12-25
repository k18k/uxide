// For: UxideInspecting
// The native half of crates/uxide/src/inspect.rs, for debug builds.
uxide.modules.UxideInspecting = {
  pick() {
    const glass = document.createElement("div");
    glass.style.cssText = "position:fixed;inset:0;z-index:2147483647;background:#007aff14;cursor:crosshair";
    (document.querySelector("dialog[open]") ?? document.body).append(glass);
    return new Promise((done) => {
      glass.onclick = ({ clientX, clientY }) => {
        glass.remove();
        // What is seen there, from the inside out.
        const seen = new Set();
        for (let element = document.elementFromPoint(clientX, clientY); element; element = element.parentElement) seen.add(element);
        const found = [...uxide.elements].filter(([, element]) => {
          if (!element.checkVisibility()) return false;
          const box = element.getBoundingClientRect();
          const inside = clientX >= box.left && clientX < box.right && clientY >= box.top && clientY < box.bottom;
          return inside && (seen.has(element) || [...seen].some((other) => other.contains(element) && other !== document.body && other !== document.documentElement));
        });
        const size = (element) => element.offsetWidth * element.offsetHeight;
        // Of two that are the same size the later one is inside.
        found.sort(([a, one], [b, two]) => size(one) - size(two) || a - b);
        if (found.length) this.mark({ id: found[0][0] });
        done(found.map(([id]) => id));
      };
    });
  },
  mark({ id }) {
    const element = uxide.elements.get(id);
    if (!element) return;
    const { left, top, width, height } = element.getBoundingClientRect();
    const frame = document.createElement("div");
    frame.style.cssText = `position:fixed;left:${left - 2}px;top:${top - 2}px;width:${width}px;height:${height}px;border:2px solid #ff2d55;z-index:2147483647;pointer-events:none`;
    (element.closest("dialog") ?? document.body).append(frame);
    setTimeout(() => frame.remove(), 1400);
  },
};
