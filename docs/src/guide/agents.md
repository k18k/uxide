# Using Uxide with an AI assistant

This page says how to point an AI assistant at this documentation, install the skill for it, what to tell it first, and how it checks its own work.

Uxide is newer than what most models have learned. Without help, an assistant guesses the API from React, Leptos or Dioxus, which look similar and work differently.

## Give it the documentation

| File | For |
|---|---|
| [llms-full.txt](https://docs.uxide.dev/llms-full.txt) | The whole documentation in one file. Attach it to a chat, or give its address to an assistant with a large context |
| [llms.txt](https://docs.uxide.dev/llms.txt) | A list of all pages with one line about each. For an assistant that can open addresses and reads only what it needs |

Three pages are worth naming when a question is small:

- [What is different from Dioxus, Leptos and React Native](differences.md): wrong and right code side by side.
- [Quick reference](../reference/quick.md): every element, function, command and key in tables.
- [Errors](../reference/errors.md): paste a message, find what it means.

## Install the skill

Coding agents that work in your project, such as Claude Code, take instructions from skills. The [`uxide` skill](https://github.com/k18k/uxide/blob/main/skills/uxide/SKILL.md) holds what an agent needs to build an app, on one page. Its examples are tested together with the framework. Run this in your app's folder:

```bash
npx skills add k18k/uxide
```

A second one, `uxide-from-expo`, is for [moving an Expo app](expo.md).

`uxide new` also writes an `AGENTS.md` that points to the skill and to this documentation. In an app without one, add this:

```markdown
This app uses Uxide. Before you change the UI, load the `uxide` skill or read
https://raw.githubusercontent.com/k18k/uxide/main/skills/uxide/SKILL.md
```

Claude Code reads `CLAUDE.md` instead: create one with the line `@AGENTS.md`.

## What to tell it first

In a chat without the skill, begin with this and change the last two lines:

```text
I am writing an app with Uxide, a Rust framework with native views for iOS,
Android and the web. Read https://docs.uxide.dev/llms-full.txt first.
It is not Dioxus, Leptos or React Native: when they differ, the page is right.
- A component runs once. Only closures, memo and texts like "{count}" follow a signal.
- Use only elements and properties that the quick reference lists.
- There is no CSS and there are no HTML elements. tokio and reqwest are not needed.
- Write a test with Headless for each screen, and run cargo test.
My app is for: ios, android, web
My version of uxide: see Cargo.toml
```

The published documentation belongs to the newest code. An app with an older version gets the matching API with `cargo doc -p uxide --no-deps`, and the [changelog](https://github.com/k18k/uxide/blob/main/CHANGELOG.md) says since when something exists.

## How it checks its work

An assistant that can run commands finds most mistakes without a device:

| Command | Finds |
|---|---|
| `cargo test` | Mistakes in the code, and in what the screens do, with the [`headless` backend](testing.md) |
| `uxide check` | Code that does not compile for one of the platforms, such as a missing fallback |
| `uxide build web` | Whether the app builds for a real platform. It needs only Rust |
| `uxide test web` | What real views do, in a browser without a window. It needs Chrome or a relative of it |
| `uxide fmt` | Nothing, but it formats the inside of `ux!` too |

`uxide check` compiles for every platform in `#[uxide::main(…)]`. A missing fallback is an error of `cargo test` too. `uxide run` with `--watch` or `--hot` does not end by itself, so the agent has to start it in the background. While `uxide run web --inspect` runs, the agent can read the elements and signals of the app as JSON from the address of the [inspector](inspector.md) with `/state` at its end.

A test does not see how a screen looks. Look at it yourself, or let the agent make a picture with `screenshot` in a [test on real views](testing.md#the-same-test-on-real-views).

To work on the framework itself, agents use the [AGENTS.md of the repository](https://github.com/k18k/uxide/blob/main/AGENTS.md).
