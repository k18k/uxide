// For: UxideMenus
{
  document.head.append(Object.assign(document.createElement("style"), { textContent: `
.uxide-menu { margin: 0; padding: 4px; border: 1px solid var(--separator); border-radius: 12px; background: var(--background); color: var(--text);
  box-shadow: 0 8px 30px rgb(0 0 0 / .2); min-width: 160px; max-width: min(320px, calc(100vw - 16px)); position: fixed; inset: auto; }
.uxide-menu button { display: flex; gap: 10px; align-items: center; width: 100%; font: inherit; text-align: start; color: inherit; background: none;
  border: 0; border-radius: 8px; padding: 10px 12px; cursor: pointer; }
.uxide-menu button:is(:hover, :focus-visible) { background: var(--surface); outline: none; }
.uxide-menu button[data-destructive] { color: var(--danger); }
.uxide-menu button:disabled { opacity: .4; cursor: default; background: none; }
.uxide-menu button span { flex: 1; }
.uxide-menu button i { width: 1em; font-style: normal; }
` }));

  /** Opens it at a place in the window, or under `view`. */
  function unfold(view, items, at, pick) {
    const menu = Object.assign(document.createElement("div"), { className: "uxide-menu", role: "menu", popover: "auto" });
    const hasChecks = items.some((item) => item.checked);
    items.forEach((item, index) => {
      const entry = Object.assign(document.createElement("button"), { type: "button", disabled: item.disabled });
      entry.role = hasChecks ? "menuitemcheckbox" : "menuitem";
      if (hasChecks) entry.ariaChecked = item.checked;
      entry.toggleAttribute("data-destructive", item.destructive);
      entry.append(Object.assign(document.createElement("span"), { textContent: item.title }));
      if (hasChecks) entry.prepend(Object.assign(document.createElement("i"), { textContent: item.checked ? "✓" : "", ariaHidden: true }));
      entry.addEventListener("click", () => {
        menu.hidePopover();
        pick(index);
      });
      menu.append(entry);
    });
    menu.addEventListener("keydown", (event) => {
      const by = { ArrowDown: 1, ArrowUp: -1 }[event.key];
      if (!by) return;
      event.preventDefault();
      const all = [...menu.querySelectorAll("button:enabled")];
      all[(all.indexOf(document.activeElement) + by + all.length) % all.length]?.focus();
    });
    menu.addEventListener("toggle", ({ newState }) => newState === "closed" && menu.remove());
    // Beside an open sheet everything else is out of reach.
    (view.closest("dialog") ?? document.body).append(menu);
    menu.showPopover();
    const box = view.getBoundingClientRect();
    const place = at ?? { x: getComputedStyle(view).direction === "rtl" ? box.right - menu.offsetWidth : box.left, y: box.bottom + 4 };
    const y = place.y + menu.offsetHeight > innerHeight - 8 ? (at ? place.y - menu.offsetHeight : box.top - 4 - menu.offsetHeight) : place.y;
    menu.style.left = `${Math.max(8, Math.min(place.x, innerWidth - menu.offsetWidth - 8))}px`;
    menu.style.top = `${Math.max(8, y)}px`;
    menu.querySelector("button:enabled")?.focus();
  }

  uxide.modules.UxideMenus = {
    attach({ view, items, tap }, call) {
      if (!view) return;
      const ended = new AbortController();
      const { signal } = ended;
      call.onCancel(() => ended.abort());
      const show = (at) => items.length && unfold(view, items, at, call.reply);
      if (tap) {
        if (!view.matches("button, a")) Object.assign(view, { role: "button", tabIndex: 0 });
        view.ariaHasPopup = "menu";
        view.style.cursor = "pointer";
        // A tap belongs to the innermost element that wants it, as on the phones.
        view.addEventListener("click", (event) => { event.stopPropagation(); show(); }, { signal });
        view.addEventListener("keydown", (event) => {
          if (event.target !== view || view.matches("button, a") || !["Enter", " "].includes(event.key)) return;
          event.preventDefault();
          show();
        }, { signal });
        return;
      }
      view.addEventListener("contextmenu", (event) => {
        event.preventDefault();
        event.stopPropagation();
        show({ x: event.clientX, y: event.clientY });
      }, { signal });
      // Safari on a phone has no such event for a long press.
      let press;
      let isOpen = false;
      view.style.webkitTouchCallout = "none";
      view.addEventListener("pointerdown", (event) => {
        isOpen = false;
        if (event.pointerType !== "touch" || !/iPhone|iPad|Macintosh/.test(navigator.userAgent)) return;
        const { clientX: x, clientY: y } = event;
        press = setTimeout(() => {
          isOpen = true;
          show({ x, y });
        }, 500);
      }, { signal });
      for (const end of ["pointerup", "pointercancel", "pointermove"]) {
        view.addEventListener(end, (event) => {
          if (end !== "pointermove" || Math.hypot(event.movementX, event.movementY) > 4) clearTimeout(press);
        }, { signal });
      }
      // The finger that opened the menu does not also tap.
      view.addEventListener("click", (event) => { if (isOpen) { isOpen = false; event.stopImmediatePropagation(); } }, { signal, capture: true });
    },
  };
}
