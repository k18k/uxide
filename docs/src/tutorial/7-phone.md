# 7. On your phone

This chapter puts the app on your own phone: in its browser, as an app on Android, or as an app on an iPhone. The app is finished: [its file](https://github.com/k18k/uxide/blob/main/examples/shopping/src/lib.rs) is in the repository, and any other app of yours works the same way.

Apps built with Uxide have run on a real iPhone and a real Android phone, but not every feature has been tried there yet ([#156](https://github.com/k18k/uxide/issues/156)). If something goes wrong on yours, [tell us](https://github.com/k18k/uxide/issues).

## In the browser of the phone

```bash
uxide run web --phone
```

shows a QR code. Scan it with a phone in the same network, and the app opens in its browser. This needs nothing else, on any phone.

## As an app on Android

1. On the phone, open Settings › About and tap the build number seven times. This opens the developer options. Switch on USB debugging there.
2. Connect the phone with a cable and allow the computer.
3. Run the app. With `--hot` your [changes appear](../guide/hot-reload.md) while it runs:

```bash
uxide run android --hot
```

## As an app on an iPhone

This needs a Mac with Xcode, and an Apple account; a free one is enough for your own phone.

```bash
uxide run ios
```

runs it in a simulator. For the phone, open the project in Xcode, choose your team under *Signing & Capabilities* and your phone as the device, and press the run button:

```bash
uxide open ios
```

Loading changes into the running app works in the simulator only. After a change, press the run button again.

## For everybody

`uxide build web` makes a folder with the finished site, for any web server. For the App Store and Google Play see [Shipping](../guide/ship.md).

## Where to go next

- Load the list from a server and share it: [Data from a server](../guide/data.md), [One async fn for app and server](../guide/server.md).
- Take a picture of what you need: [Photos, files, secrets, notifications](../guide/files.md).
- Two columns on a computer: [Phones and computers](../guide/wide.md).
- The larger [examples](https://github.com/k18k/uxide/tree/main/examples).
