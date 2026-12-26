# Sending messages to apps

The part of a server that sends notifications to apps made with Uxide: through Apple to iPhones, through Firebase to Android and with Web Push to browsers. It is for reading, trying and copying into a server of your own, and is not published as a crate. The [guide](https://k18k.github.io/uxide/guide/push.html) has the steps before it.

`src/lib.rs` makes the requests and sends nothing, so it fits every HTTP client that knows HTTP/2. `src/main.rs` sends them with `curl`:

```bash
cargo run -- keys                      # a pair of keys for Web Push
cargo run -- token.json "Your order" "It is here" /orders/7
```

`token.json` holds what `Notifications::on_token` has given to the app, as JSON: `{"service": "fcm", "token": "…"}`. The keys come from the environment. Only those of the service in question are needed, and none belongs in a repository.

| | |
|---|---|
| `APNS_KEY` | The `.p8` file from Apple |
| `APNS_KEY_ID`, `APNS_TEAM` | The id of this key, and of your team |
| `APNS_TOPIC` | The bundle id of the app |
| `FIREBASE_ACCOUNT` | The JSON file of a service account of the Firebase project |
| `VAPID_PUBLIC`, `VAPID_PRIVATE` | The pair for Web Push |
| `VAPID_SUBJECT` | How a push service reaches you: `mailto:…` or `https://…` |
