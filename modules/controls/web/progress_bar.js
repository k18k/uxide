// For: UxideProgressBar
customElements.define("uxide-progress-bar", class extends uxide.Control {
  make() { return Object.assign(document.createElement("progress"), { max: 1 }); }

  show(progress, { value }) {
    if (value === null) progress.removeAttribute("value");
    else progress.value = value;
  }
});
