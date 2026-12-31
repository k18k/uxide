// For: UxideSignIn
{
  const KEY = "uxide.sign-in";
  const channel = () => new BroadcastChannel(KEY);

  // The provider has sent the popup back to the app: hand the address over.
  const state = new URLSearchParams(location.search).get("state");
  let isPopup = false;
  try {
    const wanted = localStorage.getItem(KEY);
    // An address of somebody else has no state of ours. Then the window is known by its name.
    isPopup = wanted === "" ? window.name === KEY : state !== null && state === wanted;
  } catch {
    // No storage, so no popup of ours either.
  }
  if (isPopup) {
    localStorage.removeItem(KEY);
    channel().postMessage(location.href);
    document.documentElement.style.display = "none";
    setTimeout(() => close(), 50);
  }

  const encode = (bytes) =>
    btoa(String.fromCharCode(...new Uint8Array(bytes))).replaceAll("+", "-").replaceAll("/", "_").replaceAll("=", "");
  const random = () => encode(crypto.getRandomValues(new Uint8Array(32)));

  uxide.modules.UxideSignIn = {
    open({ url, plain }) {
      // At once, since a browser opens a window only during a click.
      const popup = open("", KEY, "popup,width=480,height=720");
      if (!popup) throw new Error("The browser did not open the window for signing in: call `sign_in` when something is tapped");
      return this.follow(url, popup, plain);
    },

    async follow(url, popup, plain) {
      if (!plain && !crypto.subtle) {
        popup.close();
        throw new Error("Signing in needs a page with https");
      }
      const [state, verifier] = [random(), random()];
      const proof = async () => encode(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(verifier)));
      const challenge = plain ? "" : await proof();
      const redirect = new URL(".", document.baseURI).href;
      localStorage.setItem(KEY, plain ? "" : state);
      const wanted = { redirect_uri: redirect, state, code_challenge: challenge, code_challenge_method: "S256" };
      const answers = channel();
      return new Promise((done) => {
        let timer = 0;
        const end = (answer) => {
          clearInterval(timer);
          answers.close();
          done(answer);
        };
        answers.onmessage = ({ data }) => end({ url: data, redirect, state, verifier });
        // Some providers cut the popup off from this page, and then it looks
        // closed while the user is still in it. So this page must be in front too.
        let closed = 0;
        timer = setInterval(() => {
          closed = popup.closed && document.hasFocus() ? closed + 1 : 0;
          if (closed < 4) return;
          localStorage.removeItem(KEY);
          end(null);
        }, 500);
        popup.location.href = plain ? url : `${url}&${new URLSearchParams(wanted)}`;
      });
    },
  };
}
