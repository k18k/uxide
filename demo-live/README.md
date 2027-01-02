# The app of the tour

[uxide.dev](https://uxide.dev/#tour) builds a todo app, one step at a time. This is that app: the code on the page is the code here, and the phones on the page show real screenshots of it. `scripts/website.py` compares the two, in CI as well, so the page cannot show code that does not compile.

Each step is a file in [`src/steps`](src/steps), complete by itself. The app begins with a list of them:

```bash
cargo app run ios      # or android; the server starts with it
```

The server is the one of step 10. With `STEP=7` or `STEP=9` it is the one of that step.

```bash
cargo test             # goes through the steps without a device
./shots.sh             # the same in the iOS simulator and the Android emulator, and records it
```

`shots.sh` makes two phones of its own, "Uxide tour" and "Uxide_tour", and starts them: that is the first film. Then it writes pictures and short films into `website/shots`; `cut.py` says which steps have a film. It takes about four minutes. Run it after a change of a step or of how elements look.

## What is not as real as it looks

- In a test the requests get their answers from the test, as with any app: the rows are not from a running server. For step 10 the test asks for the list again where the message of the subscription would do it.
- The simulator has no camera: iOS shows its own with nothing in front of it, and for the scanner the question of the system. The room on Android is the one of the emulator.
- The face and the finger of step 16 come from `shots.sh`, and it has allowed the camera on Android. The system names the app "Todos (test)".
- A start that takes longer than seven seconds is played faster.
- The windows of the last step are drawn by hand, until there are pictures of all six.
