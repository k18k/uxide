// For: UxideWebViews
// What a page of the app gets, so that it is the same as on phones.
uxide.pageScript = (asks) => `
window.uxide = { post(text) { parent.postMessage({ uxide: String(text) }, "*"); } };
addEventListener("message", (event) => {
  if (event.source !== parent) return;
  if (typeof event.data?.uxidePost === "string") dispatchEvent(new CustomEvent("uxide", { detail: event.data.uxidePost }));
  if (typeof event.data?.uxideRun === "string") (0, eval)(event.data.uxideRun);
});
if (${asks}) document.addEventListener("click", (event) => {
  const link = event.target.closest?.("a[href]");
  if (!link || link.getAttribute("href").startsWith("#")) return;
  event.preventDefault();
  parent.postMessage({ uxideNavigate: link.href }, "*");
});`;

customElements.define("uxide-web-view", class extends HTMLElement {
  constructor() {
    super();
    this.frame = document.createElement("iframe");
    this.frame.style.cssText = "border:0;width:100%;height:100%;display:block";
    this.frame.onload = () => this.shown && this.report("load");
    this.listen = ({ source, data }) => {
      if (source !== this.frame.contentWindow) return;
      if (typeof data?.uxide === "string" && this.wanted.talks) this.report({ message: data.uxide });
      if (typeof data?.uxideNavigate === "string") this.report({ navigate: { id: this.keep(data.uxideNavigate), url: data.uxideNavigate } });
    };
  }

  connectedCallback() {
    this.style.overflow = "hidden";
    this.append(this.frame);
    addEventListener("message", this.listen);
  }

  disconnectedCallback() {
    removeEventListener("message", this.listen);
  }

  report(event) {
    this.dispatchEvent(new CustomEvent("uxide", { detail: event }));
  }

  keep(url) {
    this.questions ??= [];
    return this.questions.push(url) - 1;
  }

  set data(wanted) {
    if (JSON.stringify(wanted) === JSON.stringify(this.wanted)) return;
    this.wanted = wanted;
    if (wanted.media) this.frame.allow = "camera *; microphone *; autoplay *; fullscreen *";
    if (wanted.html !== null) return this.showOwn(wanted.html);
    if (wanted.source === null) return;
    const url = new URL(wanted.source, document.baseURI);
    if (url.origin !== location.origin) return this.go(url.href);
    fetch(url).then((answer) => (answer.ok ? answer.text() : Promise.reject(new Error("status " + answer.status)))).then(
      (html) => this.wanted === wanted && this.showOwn(html, url.href),
      (error) => this.report({ error: String(error.message ?? error) }),
    );
  }

  /** A page of the app. Without `media` it has no origin, so it cannot read the app's data. */
  showOwn(html, base) {
    this.shown = true;
    // Browsers give the camera only to a page with a real origin: that of the app.
    const media = this.wanted.media ? " allow-same-origin" : "";
    this.frame.sandbox = "allow-scripts allow-forms allow-popups allow-modals allow-downloads" + media;
    const start = base ? `<base href="${base.replaceAll('"', "%22")}">` : "";
    // Apart from the other one, which a mistake in it must not stop.
    const before = this.wanted.before ? `<script>${this.wanted.before.replace(/<\/script/gi, "<\\/script")}</${"script"}>` : "";
    this.frame.srcdoc = `<!doctype html>${start}<script>${uxide.pageScript(this.wanted.asks)}</${"script"}>${before}` + html;
  }

  go(url) {
    this.shown = true;
    this.frame.removeAttribute("sandbox");
    this.frame.removeAttribute("srcdoc");
    this.frame.src = url;
  }

  send(message) {
    this.frame.contentWindow?.postMessage(message, "*");
  }
});

uxide.modules.UxideWebViews = {
  run: ({ view, script }) => view?.send({ uxideRun: script }),
  post: ({ view, text }) => view?.send({ uxidePost: text }),
  // The browser does not let the app into the history of another site.
  back: ({ view }) => { try { view?.frame.contentWindow.history.back(); } catch {} },
  reload({ view }) {
    if (!view) return;
    if (view.frame.srcdoc) view.frame.srcdoc = view.frame.srcdoc;
    else view.frame.src = view.frame.src;
  },
  decide({ view, id, go }) { if (go) view?.go(view.questions[id]); },
};
