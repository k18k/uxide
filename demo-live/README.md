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
./shots.sh both 18 21  # only these steps
```

`shots.sh` makes two phones of its own, "Uxide tour" and "Uxide_tour", and films them: how they start, and every step, with real touches. `cut.py` makes a film of each step, with its first and its last picture, in `website/shots`. Both take about ten minutes. Run them after a change of a step or of how elements look, and look at every film before you publish it.

## To change or add a step

1. Write the step in `src/steps`, its test in `src/lib.rs`, and its `<article>` in `website/index.html`. The name of a picture, such as `21-2`, is the step and its number in it; `cut.py` finds the moment of each picture in the recording and cuts from the first to the last.
2. Add the step to `STEPS` in `cut.py`, and run `./shots.sh both 21` for it alone.
3. Look at every second of both films, for example with `ffmpeg -i ../website/shots/ios/21.mp4 -vf "fps=3,scale=-2:400,tile=12x2" -frames:v 1 21.png`, and at the page at 375, 980, 1440 and 1728 pixels.
4. `scripts/website.py` says what is missing.

For a step that is saved line by line, as 21 is, give the `<article>` a `data-hot`: each `<mark>` is one save, and the lines are in the file in the same order.

What the phones have recorded is large and stays in `target/`, which Git ignores. Only the films that are cut are in the repository, each some 50 KB and all of them about 4 MB. Every film that is recorded again stays in the history, so record only what has changed.

## What is not as real as it looks

- In a test the requests get their answers from the test, as with any app: the rows are not from a running server. For step 10 the test asks for the list again where the message of the subscription would do it.
- The code on the page is typed by the page, and the phones change when a film begins. Except for step 21, the films are of the finished code of each step, not of the reload itself. In step 21 `hot.py` saves the marked lines one after the other while `uxide run --hot` runs, and the page types each line in time with a film of the pictures after every reload. "Reloaded (0.2 s)" is what [the documentation](https://docs.uxide.dev/guide/hot-reload.html) says of a small app.
- The simulator has no camera: iOS shows its own, and the scanner, with nothing in front of them. Android looks at `assets/camera.mp4`, a drawn carton with a real code, and the scanner really reads it.
- No server sends the message of step 18. `shots.sh` hands it to the simulator with `simctl push`, and to the app on Android as Firebase does. On Android the function with `#[uxide::wake]` writes the notification; on iOS the film shows the message as it was sent.
- The commands of the last step are not run: an upload needs an account at the stores. The terminal shows what they print.
- The face and the finger of step 16 come from `shots.sh`. Both systems were asked for the camera before.
- What takes longer than five and a half seconds is played faster.
- The windows of step 29 are drawn by hand, until there are pictures of all six.
