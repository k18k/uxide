// For: UxideDates
uxide.modules.UxideDates = {
  pick(type, start) {
    return new Promise((done) => {
      const dialog = document.createElement("dialog");
      dialog.className = "uxide-dialog";
      dialog.innerHTML =
        '<form method="dialog" style="margin:0;flex-wrap:wrap"><input class="uxide-input" style="flex:1 0 100%" required>' +
        '<button class="uxide-button" value="" formnovalidate>Cancel</button><button class="uxide-button" value="ok">OK</button></form>';
      const input = dialog.querySelector("input");
      input.type = type;
      input.value = start;
      dialog.onclose = () => {
        dialog.remove();
        done(dialog.returnValue === "ok" && input.value ? input.value : null);
      };
      document.body.append(dialog);
      dialog.showModal();
    });
  },
  pickDate({ start }) { return this.pick("date", start); },
  pickTime({ start }) { return this.pick("time", start); },
};
