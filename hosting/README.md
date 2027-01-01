# What runs on uxide.dev

| Address | What | Where it comes from |
|---|---|---|
| [uxide.dev](https://uxide.dev/) | The website, plain files in [website](../website) | The same image as the documentation |
| [docs.uxide.dev](https://docs.uxide.dev/) | The documentation | The image `uxide-docs`, made for every change on `main` by [docs.yml](../.github/workflows/docs.yml) |
| [playground.uxide.dev](https://playground.uxide.dev/) | The [playground](../playground/README.md) | The image `uxide-playground`, made for every release by [release.yml](../.github/workflows/release.yml) |

All of them run on one server without a public address, behind tunnels of [Entrypoint](https://github.com/k18k/entrypoint). Every five minutes the server asks for new images and starts those that have changed. So GitHub needs no key to the server, and a push to `main` is all that it takes.

## Set up a server

It needs Docker with Compose. Copy `compose.yaml` and `update.sh` into `/opt/uxide-docs`, and beside them a file `.env` that only root can read, with the keys of the tunnels:

```
DOCS_CONNECT=…
WEBSITE_CONNECT=…
OLD_PLAYGROUND_CONNECT=…
```

The playground is in `/opt/uxide-playground`, as [its README](../playground/README.md#on-a-server) says. Then the two files for systemd:

```bash
sudo cp uxide-update.service uxide-update.timer /etc/systemd/system/
```

```bash
sudo systemctl enable --now uxide-update.timer
```

`journalctl -u uxide-update` says what it did. To stay with one version, name its image in `compose.override.yaml`, by the hash of the commit: `ghcr.io/k18k/uxide-docs:<hash>`.
