// For: UxidePush
// The native half of `Notifications::register` in ../mod.rs. What arrives while the page is closed is the work of
// uxide-push.worker.js.
uxide.modules.UxidePush = {
  tokenListeners: new Set(),
  messageListeners: new Set(),
  linkListeners: new Set(),
  worker: new URL("uxide-push.worker.js", document.baseURI).href,
  // A folder that has no pages: the worker does not come between the app and the network, and the app can have a
  // service worker of its own.
  scope: new URL("uxide-push/", document.baseURI).href,

  async register() {
    if (!navigator.serviceWorker || !globalThis.PushManager || !globalThis.Notification) {
      throw new Error("this browser takes no messages here. On an iPhone it does once the app is on the home screen");
    }
    if (!uxide.pushKey) {
      throw new Error("the app has no key for messages: put the public one into `push_key` under [web] in uxide.toml");
    }
    // Before anything else, since a browser asks only during a click.
    if ((await Notification.requestPermission()) !== "granted") throw new Error("the user does not allow notifications");
    return this.subscribe();
  },

  async unregister() {
    const registration = await navigator.serviceWorker?.getRegistration(this.scope);
    this.token = undefined;
    if (registration?.scope !== this.scope) return;
    await (await registration.pushManager.getSubscription())?.unsubscribe();
    await registration.unregister();
  },

  tokens(_, call) {
    this.tokenListeners.add(call);
    call.onCancel(() => this.tokenListeners.delete(call));
    if (this.token) call.reply(this.token);
    // Offline there is nothing new to tell.
    else this.again().catch((error) => console.warn("No token for messages:", error));
  },

  messages(_, call) {
    this.messageListeners.add(call);
    call.onCancel(() => this.messageListeners.delete(call));
  },

  links(_, call) {
    this.linkListeners.add(call);
    call.onCancel(() => this.linkListeners.delete(call));
  },

  quiet() {
    this.isQuiet = true;
  },

  /** The token of an earlier visit, if the user still allows it. */
  async again() {
    const registration = await navigator.serviceWorker?.getRegistration(this.scope);
    if (registration?.scope === this.scope && globalThis.Notification?.permission === "granted" && uxide.pushKey) {
      await this.subscribe();
    }
  },

  async subscribe() {
    const registration = await navigator.serviceWorker.register(this.worker, { scope: this.scope });
    await this.active(registration);
    const key = Uint8Array.from(atob(uxide.pushKey.replaceAll("-", "+").replaceAll("_", "/")), (letter) => letter.charCodeAt(0));
    let subscription = await registration.pushManager.getSubscription();
    const own = subscription && new Uint8Array(subscription.options.applicationServerKey ?? []);
    if (subscription && String(own) !== String(key)) {
      // The app has another key now, and a server with that one could not use it.
      await subscription.unsubscribe();
      subscription = null;
    }
    subscription ??= await registration.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: key });
    const token = { service: "web", token: JSON.stringify(subscription) };
    const isNew = token.token !== this.token?.token;
    this.token = token;
    if (isNew) for (const call of this.tokenListeners) call.reply(token);
    return token;
  },

  /** `navigator.serviceWorker.ready` waits only for a worker of this page. */
  active(registration) {
    const worker = registration.installing ?? registration.waiting ?? registration.active;
    return new Promise((done, fail) => {
      const look = () => {
        if (worker.state === "activated") done();
        else if (worker.state === "redundant") fail(new Error("the service worker for messages did not start"));
      };
      worker.addEventListener("statechange", look);
      look();
    });
  },

  /** What the worker has to say while the page is open. */
  heard({ data, ports }) {
    if (data?.uxidePush === "message") {
      this.isQuiet = false;
      // Rust has heard of it, and may have called `quiet`, when `reply` returns.
      for (const call of this.messageListeners) call.reply(data.message);
      ports[0].postMessage(!this.isQuiet);
    } else if (data?.uxidePush === "open") {
      const [call] = this.linkListeners;
      // From the slash on: the app may be in a folder of its host.
      if (call) call.reply(data.address.slice(new URL(document.baseURI).href.length - 1));
      // An app that does not listen just now, for example since it is still loading.
      else location.assign(data.address);
    } else if (data?.uxidePush === "token") {
      this.again().catch(() => {});
    }
  },
};
navigator.serviceWorker?.addEventListener("message", (event) => uxide.modules.UxidePush.heard(event));
navigator.serviceWorker?.startMessages();
