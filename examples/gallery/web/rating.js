// Five stars to tap, as a custom element. Uxide creates <gallery-rating>,
// sets its `value` when the signal changes and listens for `input`.
class Rating extends HTMLElement {
  #value = 0;

  connectedCallback() {
    this.style.cssText = "display: flex; gap: 6px; font-size: 32px; color: #f5c542; cursor: pointer";
    this.draw();
  }

  get value() {
    return this.#value;
  }

  set value(stars) {
    this.#value = Number(stars);
    this.draw();
  }

  draw() {
    const stars = [1, 2, 3, 4, 5].map((number) => {
      const star = document.createElement("span");
      star.textContent = number <= this.#value ? "★" : "☆";
      star.onclick = () => {
        this.value = number;
        this.dispatchEvent(new Event("input"));
      };
      return star;
    });
    this.replaceChildren(...stars);
  }
}

customElements.define("gallery-rating", Rating);
