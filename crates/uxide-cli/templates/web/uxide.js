// The modules come after this in the same script. Without it a `function open` in the braces of one of them would
// take the place of `window.open` for the whole page.
"use strict";

// Native modules in JavaScript. A module adds itself in a file in web/:
//
//   uxide.modules.Clock = {
//     zone() { return Intl.DateTimeFormat().resolvedOptions().timeZone; },
//     ticks(arguments, call) {
//       const timer = setInterval(() => call.reply(Date.now()), 1000);
//       call.onCancel(() => clearInterval(timer));
//     },
//   };
//
// A function gets its arguments by name. It returns its answer, or a promise
// of it; one that returns `Events` in Rust uses `call.reply` instead.
globalThis.uxide = {
  modules: {},

  /** The elements with an `element_ref`, by number. A module gets the element itself. */
  elements: new Map(),

  /** Called from Rust. Returns a function that cancels the call. */
  call(name, functionName, argumentsText, events, reply) {
    let cancelled = () => {};
    const answer = (value) => reply(JSON.stringify({ Ok: value === undefined ? null : value }));
    const fail = (error) => reply(JSON.stringify({ Err: String(error?.message ?? error) }));
    const module = this.modules[name];
    if (typeof module?.[functionName] !== "function") {
      const missing = module ? `uxide.modules.${name} has no function ${functionName}` : `there is no uxide.modules.${name}`;
      setTimeout(() => fail(missing));
      return cancelled;
    }
    const call = { reply: answer, fail, onCancel: (stop) => (cancelled = stop) };
    // Called at once, since a browser opens a file dialog only during a click.
    const values = JSON.parse(argumentsText, (_, value) => value?.$element ? this.elements.get(value.$element) : value);
    try {
      const value = module[functionName](values, call);
      // A plain answer comes at once, as from Swift and Kotlin.
      if (typeof value?.then === "function") value.then((value) => events || answer(value), fail);
      else if (!events) answer(value);
    } catch (error) {
      fail(error);
    }
    return () => cancelled();
  },
};

// What is seen until the app is there.
uxide.splash = {
  element: () => document.getElementById("splash"),
  /** Whether the app wants it to stay, see `keep_splash_while`. */
  isKept: false,
  progress(part) {
    this.element()?.style.setProperty("--progress", Math.min(part, 1));
    this.element()?.setAttribute("aria-valuenow", Math.round(Math.min(part, 1) * 100));
  },
  appIsThere() { if (!this.isKept) this.end(); },
  end() {
    const splash = this.element();
    if (!splash) return;
    splash.classList.add("gone");
    setTimeout(() => splash.remove(), 200);
  },
  offerAnotherTry() {
    const button = document.createElement("button");
    button.textContent = "↻";
    button.ariaLabel = "Reload";
    button.onclick = () => location.reload();
    this.element()?.replaceChildren(button);
  },
};

// Where something scrolls to: for `stick_to_end` and `scroll_handle`.
uxide.scrolling = {
  atEnd: (element) => element.scrollTop + element.clientHeight >= element.scrollHeight - 2,
  stick(element) {
    let atEnd = true;
    const follow = () => { if (atEnd) element.scrollTop = element.scrollHeight; };
    element.addEventListener("scroll", () => { atEnd = this.atEnd(element); });
    new ResizeObserver(follow).observe(element);
    new MutationObserver(follow).observe(element, {
      // The rows of a `List` that are out of sight are a height in a style.
      childList: true, subtree: true, characterData: true, attributes: true, attributeFilter: ["style"],
    });
    // A picture gets its size when it is loaded, long after it was added.
    element.addEventListener("load", follow, true);
  },
  to(element, points) {
    // Once the changes of this moment are on the page.
    setTimeout(() => element.scrollTo({
      top: points ?? element.scrollHeight,
      behavior: document.hidden || matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth",
    }));
  },
};

// Below are the modules of Uxide that this app calls.

{{web_modules}}