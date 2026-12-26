// For: UxideSegments
customElements.define("uxide-segments", class extends uxide.Control {
  make() {
    const group = document.createElement("div");
    group.role = "radiogroup";
    // As with other radio buttons: one stop for Tab, and the arrows choose.
    group.addEventListener("keydown", (event) => {
      const by = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[event.key];
      if (!by) return;
      event.preventDefault();
      const all = [...group.children];
      const turned = getComputedStyle(group).direction === "rtl" && event.key.match(/Left|Right/) ? -by : by;
      const next = all[(all.indexOf(document.activeElement) + turned + all.length) % all.length];
      next?.focus();
      next?.click();
    });
    return group;
  }

  show(group, { titles, picked, disabled }) {
    while (group.children.length > titles.length) group.lastChild.remove();
    titles.forEach((title, index) => {
      let button = group.children[index];
      if (!button) {
        button = Object.assign(document.createElement("button"), { type: "button", role: "radio" });
        button.addEventListener("click", () => this.tell({ picked: index }));
        group.append(button);
      }
      button.textContent = title;
      button.disabled = disabled;
      button.ariaChecked = index === picked;
      button.tabIndex = index === (picked ?? 0) ? 0 : -1;
    });
  }
});
