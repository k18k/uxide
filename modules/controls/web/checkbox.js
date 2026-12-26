// For: UxideCheckbox
customElements.define("uxide-checkbox", class extends uxide.Control {
  make() {
    const label = document.createElement("label");
    const input = Object.assign(document.createElement("input"), { type: "checkbox" });
    input.addEventListener("change", () => this.tell({ checked: input.checked }));
    label.append(input, document.createElement("span"));
    return label;
  }

  attributeChangedCallback() {
    const label = this.getAttribute("aria-label");
    if (this.made && label) this.made.firstChild.setAttribute("aria-label", label);
  }

  show({ children: [input, text] }, { checked, title, disabled }) {
    text.textContent = title;
    Object.assign(input, { checked, disabled });
  }
});
