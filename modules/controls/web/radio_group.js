// For: UxideRadioGroup
{
  let groups = 0;

  customElements.define("uxide-radio-group", class extends uxide.Control {
    make() {
      this.name = `uxide-radio-${++groups}`;
      const group = document.createElement("div");
      group.role = "radiogroup";
      return group;
    }

    show(group, { titles, picked, disabled }) {
      while (group.children.length > titles.length) group.lastChild.remove();
      titles.forEach((title, index) => {
        let label = group.children[index];
        if (!label) {
          label = document.createElement("label");
          const input = Object.assign(document.createElement("input"), { type: "radio", name: this.name });
          input.addEventListener("change", () => this.tell({ picked: index }));
          label.append(input, document.createElement("span"));
          group.append(label);
        }
        const [input, text] = label.children;
        text.textContent = title;
        Object.assign(input, { disabled, checked: index === picked });
      });
    }
  });
}
