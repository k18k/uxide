# Working with coding agents

Uxide is newer than what most models have learned. Without help, an agent guesses the API from React, Leptos or Dioxus.

## The skill

The [`uxide` skill](https://github.com/k18k/uxide/blob/main/skills/uxide/SKILL.md) holds what an agent needs to build an app, on one page. Its examples are tested together with the framework. Install it in your app's folder:

```bash
npx skills add k18k/uxide
```

A second one, `uxide-from-expo`, is for [moving an Expo app](expo.md).

## AGENTS.md

`uxide new` writes an `AGENTS.md` that points to the skill and to this documentation. In an app without one, add this:

```markdown
This app uses Uxide. Before you change the UI, load the `uxide` skill or read
https://raw.githubusercontent.com/k18k/uxide/main/skills/uxide/SKILL.md
```

Claude Code reads `CLAUDE.md` instead: create one with the line `@AGENTS.md`.

## Let it check its work

An agent can test most of an app without a device: `cargo test` with the [`headless` backend](testing.md), then `uxide build web`. `uxide run` with `--watch` or `--hot` does not end by itself, so the agent has to start it in the background.

To work on the framework itself, agents use the [AGENTS.md of the repository](https://github.com/k18k/uxide/blob/main/AGENTS.md).
