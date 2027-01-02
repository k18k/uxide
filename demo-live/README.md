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

`shots.sh` makes two phones of its own, "Uxide tour" and "Uxide_tour", and films them: how they start, and every step, with real touches. `cut.py` makes a film of each step, with its first and its last picture, in `website/shots`. Both take about ten minutes. Run them after a change of a step or of how elements look, and look at every film before you publish it.

## What is not as real as it looks

- In a test the requests get their answers from the test, as with any app: the rows are not from a running server. For step 10 the test asks for the list again where the message of the subscription would do it.
- The code on the page is typed by the page, and the phones change when a film begins. The films are of the finished code of each step, not of the reload itself. "Reloaded (0.2 s)" is what [the documentation](https://docs.uxide.dev/guide/hot-reload.html) says of a small app.
- The simulator has no camera: iOS shows its own, and the scanner, with nothing in front of them. Android looks at `assets/camera.mp4`, a drawn carton with a real code, and the scanner really reads it.
- The face and the finger of step 16 come from `shots.sh`. Both systems were asked for the camera before.
- What takes longer than five and a half seconds is played faster.
- The windows of the last step are drawn by hand, until there are pictures of all six.
