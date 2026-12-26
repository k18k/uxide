// For: UxideKeys
{
  const names = {
    ArrowUp: "Up", ArrowDown: "Down", ArrowLeft: "Left", ArrowRight: "Right",
    ...Object.fromEntries(["Enter", "Backspace", "Delete", "Escape", "Tab", "Home", "End", "PageUp", "PageDown"].map((name) => [name, name])),
  };
  const isApple = /Mac|iPhone|iPad/.test(navigator.platform);
  let isTaken = false;

  uxide.modules.UxideKeys = {
    listen(_, call) {
      const hear = (event) => {
        if (event.defaultPrevented || event.isComposing) return;
        const { target } = event;
        const isIn = (what) => Boolean(target.closest?.(what));
        // What a focused button or switch does with these is for that one.
        const presses = event.key === "Enter" || event.key === " ";
        if (presses && isIn("button, a, summary, [role=button], [role=switch], input[type=checkbox], input[type=radio]")) return;
        if (document.querySelector(".uxide-dialog[open]")) return;
        const [command, other] = isApple ? [event.metaKey, event.ctrlKey] : [event.ctrlKey, event.metaKey];
        // AltGr writes signs, and says that it is Ctrl and Alt.
        const writes = event.getModifierState?.("AltGraph");
        if (other && !writes) return;
        // With Alt a Mac writes other signs.
        const plain = event.altKey && !writes ? event.code.match(/^(?:Key|Digit)(.)$/)?.[1].toLowerCase() : null;
        const key = names[event.key] ?? plain ?? ([...event.key].length === 1 ? event.key : null);
        if (!key) return;
        isTaken = false;
        call.reply({
          key,
          ctrl: command && !writes,
          shift: event.shiftKey,
          alt: event.altKey && !writes,
          field: isIn("textarea, select, [contenteditable], input:not([type=checkbox], [type=radio], [type=button])"),
        });
        if (isTaken) event.preventDefault();
      };
      document.addEventListener("keydown", hear);
      call.onCancel(() => document.removeEventListener("keydown", hear));
    },
    taken() { isTaken = true; },
    show() {},
  };
}
