// A number from 0 to 5. Uxide sets `value` when the signal changes, and listens for `input`.
class Steps extends HTMLElement {
  #field = Object.assign(document.createElement("input"), { type: "number", min: 0, max: 5, value: 0 });

  connectedCallback() {
    this.#field.setAttribute("aria-label", "Steps");
    this.replaceChildren(this.#field);
  }

  get value() {
    return Number(this.#field.value);
  }

  set value(number) {
    this.#field.value = number;
  }
}

customElements.define("kitchen-steps", Steps);
