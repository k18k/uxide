// For: UxideSecrets
// A key that no script can read out encrypts the values before the browser
// stores them. Stolen files are useless without it; a script that runs in the
// page can still ask for a secret.
uxide.modules.UxideSecrets = {
  /** Does one thing with one of the two tables. */
  async table(name, mode, work) {
    this.opened ??= new Promise((done, fail) => {
      const opening = indexedDB.open("uxide.secrets", 1);
      opening.onupgradeneeded = () => ["keys", "values"].forEach((table) => opening.result.createObjectStore(table));
      opening.onsuccess = () => done(opening.result);
      opening.onerror = () => fail(opening.error);
    });
    const database = await this.opened;
    return new Promise((done, fail) => {
      const transaction = database.transaction(name, mode);
      const request = work(transaction.objectStore(name));
      transaction.oncomplete = () => done(request.result);
      transaction.onerror = transaction.onabort = () => fail(transaction.error);
    });
  },
  async key() {
    if (!globalThis.crypto?.subtle) throw new Error("a browser keeps secrets only for pages with HTTPS");
    const read = () => this.table("keys", "readonly", (table) => table.get("key"));
    const known = await read();
    if (known) return known;
    const fresh = await crypto.subtle.generateKey({ name: "AES-GCM", length: 256 }, false, ["encrypt", "decrypt"]);
    // Another tab may have been faster: `add` fails then, and its key counts.
    await this.table("keys", "readwrite", (table) => table.add(fresh, "key")).catch(() => {});
    return read();
  },
  async get({ key }) {
    const saved = await this.table("values", "readonly", (table) => table.get(key));
    if (!saved) return null;
    try {
      const { iv, data } = saved;
      return new TextDecoder().decode(await crypto.subtle.decrypt({ name: "AES-GCM", iv }, await this.key(), data));
    } catch {
      return null;
    }
  },
  async set({ key, value }) {
    const iv = crypto.getRandomValues(new Uint8Array(12));
    const data = await crypto.subtle.encrypt({ name: "AES-GCM", iv }, await this.key(), new TextEncoder().encode(value));
    await this.table("values", "readwrite", (table) => table.put({ iv, data }, key));
  },
  async remove({ key }) {
    await this.table("values", "readwrite", (table) => table.delete(key));
  },
};
