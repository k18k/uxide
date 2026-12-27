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
