// The button "Copy as Markdown", see scripts/docs.py.
for (const button of document.querySelectorAll("button[data-markdown]")) {
  button.addEventListener("click", async () => {
    const usual = button.textContent;
    const load = async () => {
      const answer = await fetch(button.dataset.markdown);
      if (!answer.ok) throw new Error(answer.status);
      return answer.text();
    };
    try {
      // Safari lets a page write only at once, so it gets a promise.
      if (globalThis.ClipboardItem) {
        const text = load().then((text) => new Blob([text], { type: "text/plain" }));
        await navigator.clipboard.write([new ClipboardItem({ "text/plain": text })]);
      } else {
        await navigator.clipboard.writeText(await load());
      }
      button.textContent = "Copied";
    } catch {
      location.href = button.dataset.markdown;
      return;
    }
    setTimeout(() => (button.textContent = usual), 2000);
  });
}

// The colors on the page about what works where: each cell tells uxide.css what it says.
const states = { "✓": "yes", "◐": "partly", "…": "planned", "–": "no", "✕": "impossible" };
const ways = ["device", "simulator, emulator, browser", "tests", "not tried"];
for (const cell of document.querySelectorAll(".uxide-support td")) {
  const text = cell.textContent.trim();
  const state = /^[✓◐…–✕] /.test(text) ? states[text[0]] : ways.includes(text) ? "yes" : undefined;
  if (!state) continue;
  cell.dataset.state = state;
  cell.dataset.tried = text.split(", ").pop();
}
