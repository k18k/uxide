// For: UxideTesting
// The native half of ../mod.rs, only for `uxide test`.
uxide.modules.UxideTesting = {
  clear() {
    localStorage.clear();
    sessionStorage.clear();
  },

  ready() {},

  look() {
    const isField = (element) => element.matches("textarea, select") || (element.matches("input") && !["checkbox", "radio", "button"].includes(element.type));
    const own = (element) => [...element.childNodes].filter((node) => node.nodeType === Node.TEXT_NODE).map((node) => node.data).join("");
    const rows = [];
    this.elements = [];
    // Under the splash screen nothing can be touched yet.
    if (document.querySelector("#splash:not(.gone)")) return rows;
    for (const element of document.body.querySelectorAll("*")) {
      // The parts of a text belong to it, except for those that can be tapped.
      if (element.matches("script, style, .uxide-text > span") || !element.checkVisibility({ opacityProperty: true, visibilityProperty: true })) continue;
      const field = isField(element);
      const placeholder = element.placeholder ?? "";
      const text = field ? element.value || placeholder : (element.matches(".uxide-text") ? element.textContent : own(element)).trim();
      const label = element.ariaLabel || (field ? placeholder : "");
      if (!text && !label && !field) continue;
      // A link can go on in the next line: the middle of both would be beside it.
      const { x, y, width, height } = element.getClientRects()[0] ?? element.getBoundingClientRect();
      const [middleX, middleY] = [x + width / 2, y + height / 2];
      const hit = document.elementFromPoint(middleX, middleY);
      this.elements.push(element);
      rows.push({
        text, label: label === text ? "" : label, field, width, height, x: middleX, y: middleY,
        // Something that lies over it does not count as "not shown": the touch finds out.
        shown: middleX >= 0 && middleY >= 0 && middleX < innerWidth && middleY < innerHeight && hit !== null && !this.isCut(element, middleX, middleY),
      });
    }
    return rows;
  },

  /** Whether a scrolling parent hides this place. */
  isCut(element, x, y) {
    for (let parent = element.parentElement; parent && parent !== document.body; parent = parent.parentElement) {
      if (getComputedStyle(parent).overflow === "visible") continue;
      const box = parent.getBoundingClientRect();
      if (x < box.left || x > box.right || y < box.top || y > box.bottom) return true;
    }
    return false;
  },

  show({ index }) {
    this.elements?.[index]?.scrollIntoView({ block: "center", behavior: "instant" });
  },

  typeText({ text }) {
    const field = document.activeElement;
    field.select?.();
    if (!text) return void document.execCommand("delete");
    for (const letter of text) document.execCommand("insertText", false, letter);
  },

  /** What a browser does for a finger, at whatever lies there. */
  async touch({ what, x, y }) {
    if (what === "back") return history.back();
    if (what === "return") {
      const field = document.activeElement;
      const key = { key: "Enter", code: "Enter", keyCode: 13, bubbles: true, cancelable: true };
      if (field.dispatchEvent(new KeyboardEvent("keydown", key))) field.form?.requestSubmit?.();
      return void field.dispatchEvent(new KeyboardEvent("keyup", key));
    }
    const target = document.elementFromPoint(x, y);
    if (!target) return;
    const at = { bubbles: true, cancelable: true, composed: true, clientX: x, clientY: y, pointerId: 1, pointerType: "touch", isPrimary: true, button: 0 };
    target.dispatchEvent(new PointerEvent("pointerdown", { ...at, buttons: 1 }));
    if (what === "press") await new Promise((done) => setTimeout(done, 900));
    target.dispatchEvent(new PointerEvent("pointerup", at));
    target.closest("input, textarea, select, button, a, [tabindex]")?.focus();
    // A drawing has no `click()`.
    if (target.click) target.click();
    else target.dispatchEvent(new MouseEvent("click", at));
  },

  pick({ x, y, option }) {
    const select = document.elementFromPoint(x, y)?.closest("select");
    const found = [...(select?.options ?? [])].find(({ text }) => text === option);
    if (!found) return false;
    select.value = found.value;
    for (const type of ["input", "change"]) select.dispatchEvent(new Event(type, { bubbles: true }));
    return true;
  },

  pressKey({ key, ctrl, shift, alt }) {
    const isApple = /Mac|iPhone|iPad/.test(navigator.platform);
    const names = { Up: "ArrowUp", Down: "ArrowDown", Left: "ArrowLeft", Right: "ArrowRight" };
    const code = /^[a-z]$/i.test(key) ? `Key${key.toUpperCase()}` : /^[0-9]$/.test(key) ? `Digit${key}` : key;
    const event = {
      key: names[key] ?? (key.length === 1 && shift ? key.toUpperCase() : key), code, shiftKey: shift, altKey: alt,
      ctrlKey: ctrl && !isApple, metaKey: ctrl && isApple, bubbles: true, cancelable: true,
    };
    const target = document.activeElement ?? document.body;
    for (const type of ["keydown", "keyup"]) target.dispatchEvent(new KeyboardEvent(type, event));
  },

  failed({ message }) {
    fetch(uxideEnv.UXIDE_TEST_SERVER, { method: "POST", body: JSON.stringify({ failed: message }), keepalive: true });
  },
};
