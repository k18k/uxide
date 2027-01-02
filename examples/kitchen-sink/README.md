# Kitchen sink

Everything that Uxide can do, in one app for every platform. Each thing has a card with what to look for, a way to try it, and three buttons: *Works*, *Does not work* and *Comment*. At the end the report can be shared or copied. It has only what you have tried or written something about, and names the device and the version.

In a browser it runs at [kitchen-sink.uxide.dev](https://kitchen-sink.uxide.dev/). On a device, from this folder:

```bash
cargo app run android   # a phone on a cable, with USB debugging
cargo app open ios      # then choose your team and your phone in Xcode, and Run
cargo app run mac       # also gtk, windows, web, and the simulators
```

Any Apple account is enough for an iPhone, except for messages from a server and for signing in with Apple, which need a paid one.

**If you try it on a device, [paste the report here](https://github.com/k18k/uxide/issues/156).** It goes into the [table of what works where](https://docs.uxide.dev/reference/support.html), whose rows have the names of the cards. A test makes sure that every row has a card.

## The server

`uxide run` starts the server of `src/main.rs` with the app. The procedures in `src/api/` are on port 8793; large files, a web socket and a page that plays a provider of accounts are in `src/files.rs`, on port 8794. An app that `uxide run` has not started, such as one from Xcode, uses the server at kitchen-sink.uxide.dev.

Everybody may use it, so it keeps nothing: uploads are counted and forgotten, and the page to sign in leads back to this app only.

Messages from a server need keys of Apple, Google or for Web Push, and no such key is here. [docs/send-push](../../docs/send-push) sends one with yours.
