// For: UxideSlider UxideSelect UxideSegments UxideRadioGroup UxideCheckbox UxideProgressBar
// What the controls share: a real control of the browser inside, which has the name for screen readers.
uxide.Control = class extends HTMLElement {
  static observedAttributes = ["aria-label"];

  /** Makes the control inside, once. */
  get inside() {
    if (!this.made) {
      this.made = this.make();
      this.append(this.made);
      // A tap on it is not one on a row or a container around it.
      this.addEventListener("click", (event) => event.stopPropagation());
      this.attributeChangedCallback();
    }
    return this.made;
  }

  attributeChangedCallback() {
    const label = this.getAttribute("aria-label");
    if (this.made && label) this.made.setAttribute("aria-label", label);
  }

  set data(data) {
    this.show(this.inside, data);
    // Inside, since the element itself has the `opacity` that the app gives it.
    this.made.style.opacity = data.disabled ? 0.4 : "";
  }

  tell(event) { this.dispatchEvent(new CustomEvent("uxide", { detail: event })); }
};

document.head.append(Object.assign(document.createElement("style"), { textContent: `
uxide-slider, uxide-select, uxide-segments, uxide-radio-group, uxide-checkbox, uxide-progress-bar { display: block; box-sizing: border-box; }
uxide-slider input { width: 100%; margin: 0; height: 32px; accent-color: var(--accent); cursor: pointer; display: block; }
uxide-select select { font: inherit; color: var(--text); background: var(--surface); border: 1px solid var(--separator); border-radius: 8px;
  padding: 10px 12px; width: 100%; cursor: pointer; }
uxide-segments > div { display: flex; background: var(--surface); border-radius: 10px; padding: 2px; }
uxide-segments button { flex: 1 1 0; min-width: 0; font: inherit; font-size: .9375rem; color: var(--text); background: none; border: 0; border-radius: 8px;
  padding: 8px 6px; cursor: pointer; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
uxide-segments button[aria-checked=true] { background: var(--accent); color: var(--on-accent); }
uxide-radio-group label, uxide-checkbox label { display: flex; align-items: center; gap: 10px; min-height: 40px; cursor: pointer; }
uxide-radio-group input, uxide-checkbox input { width: 20px; height: 20px; margin: 0; flex: none; accent-color: var(--accent); cursor: inherit; }
uxide-slider :disabled, uxide-select :disabled, uxide-segments :disabled, uxide-checkbox :disabled, uxide-radio-group :disabled { cursor: default; opacity: 1; }
uxide-progress-bar progress { width: 100%; height: 6px; display: block; accent-color: var(--accent); }
` }));
