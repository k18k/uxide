// For: UxideSelect
customElements.define("uxide-select", class extends uxide.Control {
  make() {
    const select = document.createElement("select");
    select.addEventListener("change", () => this.tell({ picked: Number(select.value) }));
    return select;
  }

  show(select, { titles, picked, placeholder, disabled }) {
    const options = titles.map((title, index) => new Option(title, index));
    if (picked === null) options.unshift(Object.assign(new Option(placeholder, ""), { disabled: true, hidden: true }));
    select.replaceChildren(...options);
    select.value = picked ?? "";
    select.disabled = disabled || !titles.length;
  }
});
