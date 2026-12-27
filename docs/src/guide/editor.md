# Your editor

This page sets up your editor: completion inside `ux!`, and formatting when you save. Since 0.1.2.

Any editor with [rust-analyzer](https://rust-analyzer.github.io/) works: VS Code, Zed, Neovim, Helix. RustRover has an engine of its own, which was not tried.

## Completion inside `ux!`

It works while the code is half written:

- a small letter inside an element offers its properties, each with its documentation: `pad` → `padding`,
- a capital letter offers elements and your own components,
- inside your own component it offers its properties,
- after `align: Align::` it offers the values.

Hovering over an element or a property shows what it does, and "go to definition" leads to your component.

Completion needs a compiled `uxide`, so after `uxide new` it takes a moment until the editor has built it.

## Formatting

`cargo fmt` leaves the inside of `ux!` alone. `uxide fmt` does what `cargo fmt` does, and formats the inside too:

```bash
uxide fmt            # the whole workspace
uxide fmt --check    # for CI: changes nothing, fails if there is something to do
```

It keeps your choice between one line and several: an element stays on one line if it is written so and fits. The width and everything else come from your `rustfmt.toml`, and `cargo fmt --check` agrees with the result.

To format when you save, tell rust-analyzer to use it. In VS Code, in `.vscode/settings.json`:

```json
{
  "editor.formatOnSave": true,
  "rust-analyzer.rustfmt.overrideCommand": ["uxide", "fmt", "--stdin"]
}
```

In Zed, in `.zed/settings.json`:

```json
{
  "lsp": {
    "rust-analyzer": {
      "initialization_options": {
        "rustfmt": { "overrideCommand": ["uxide", "fmt", "--stdin"] }
      }
    }
  }
}
```

A `ux!` that does not parse stays as it is.
