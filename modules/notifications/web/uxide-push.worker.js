// For: UxidePush
// The service worker that takes messages of a server, also while no page of the app is open. It does nothing else.
const app = new URL("..", registration.scope);

addEventListener("install", () => skipWaiting());
addEventListener("push", (event) => event.waitUntil(arrived(event.data)));
addEventListener("notificationclick", (event) => event.waitUntil(open(event.notification)));
addEventListener("pushsubscriptionchange", (event) => event.waitUntil(changed(event.oldSubscription)));

/** The open pages of this app; there may be others at the same address. */
async function pages() {
  const all = await clients.matchAll({ type: "window", includeUncontrolled: true });
  return all.filter((page) => page.url.startsWith(app.href));
}

async function arrived(data) {
  let sent;
  try {
    sent = data?.json() ?? {};
  } catch {
    // Not JSON, so the text itself is the message.
    sent = { body: data.text() };
  }
  if (typeof sent !== "object" || sent === null) sent = { body: String(sent) };
  const { title = "", body = "", link, tag, data: rest = {} } = sent;
  const message = { title, text: body, link, data: rest };
  const front = (await pages()).filter((page) => page.focused);
  const answers = await Promise.all(front.map((page) => ask(page, message)));
  if (answers.includes(false)) return;
  await registration.showNotification(title || body, {
    body: title ? body : "",
    icon: new URL("icons/icon-192.png", app).href,
    data: { address: address(link) },
    ...(tag && { tag }),
  });
}

/** Hands a message to a page in front, which says whether it is shown. */
function ask(page, message) {
  return new Promise((done) => {
    const { port1, port2 } = new MessageChannel();
    port1.onmessage = ({ data }) => done(data);
    // A page that is still loading does not answer.
    setTimeout(() => done(true), 1000);
    page.postMessage({ uxidePush: "message", message }, [port2]);
  });
}

/** Where a link leads: `/orders/7` is inside of the app, wherever the app is on its host. */
function address(link) {
  if (!link) return app.href;
  if (/^https?:/.test(link)) return link;
  // One with the scheme that the app has on phones.
  return new URL(link.replace(/^[a-z][a-z0-9+.-]*:\/\//, "").replace(/^\/+/, ""), app).href;
}

async function open(notification) {
  notification.close();
  const { address } = notification.data;
  const all = await pages();
  const page = all.find((page) => page.visibilityState === "visible") ?? all[0];
  if (!page || !address.startsWith(app.href)) return clients.openWindow(address);
  await page.focus().catch(() => {});
  page.postMessage({ uxidePush: "open", address });
}

async function changed(old) {
  if (old) await registration.pushManager.subscribe(old.options);
  for (const page of await pages()) page.postMessage({ uxidePush: "token" });
}
