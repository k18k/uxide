// For: UxideSlider
customElements.define("uxide-slider", class extends uxide.Control {
  make() {
    const input = Object.assign(document.createElement("input"), { type: "range" });
    // The arrows of a keyboard change it too, and say so when they are let go.
    input.addEventListener("input", (event) => { event.stopPropagation(); this.tell({ value: input.valueAsNumber }); });
    input.addEventListener("change", () => this.tell({ released: input.valueAsNumber }));
    return input;
  }

  show(input, { value, min, max, step, disabled }) {
    Object.assign(input, { min, max, step: step || "any", disabled });
    if (input.valueAsNumber !== value) input.value = value;
  }
});
