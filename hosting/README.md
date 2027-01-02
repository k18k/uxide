# What runs on uxide.dev

| Address | What | Where it comes from |
|---|---|---|
| [uxide.dev](https://uxide.dev/) | The website, plain files in [website](../website) | The same image as the documentation |
| [docs.uxide.dev](https://docs.uxide.dev/) | The documentation | The image `uxide-docs`, made for every change on `main` by [docs.yml](../.github/workflows/docs.yml) |
| [kitchen-sink.uxide.dev](https://kitchen-sink.uxide.dev/) | The app of [examples/kitchen-sink](../examples/kitchen-sink) and its server, which keeps nothing | The image `uxide-kitchen-sink`, made by [kitchen-sink.yml](../.github/workflows/kitchen-sink.yml) when something of it has changed on `main` |
| [playground.uxide.dev](https://playground.uxide.dev/) | The [playground](../playground/README.md) | The image `uxide-playground`, made for every release by [release.yml](../.github/workflows/release.yml) |

All of them run on one server without a public address, behind two [tunnels of Cloudflare](https://developers.cloudflare.com/tunnel/): `uxide`, and `uxide-playground`, which reaches nothing but the playground. Every five minutes the server asks for new images and starts those that have changed. So GitHub needs no key to the server, and a push to `main` is all that it takes.

## Set up a server

It needs Docker with Compose. Copy `compose.yaml` and `update.sh` into `/opt/uxide-docs`, and beside them a file `.env` that only root can read, with the keys of the tunnels:

```
TUNNEL_TOKEN=…
OLD_PLAYGROUND_CONNECT=…
```

The first is the token of the tunnel `uxide`. The second is for the old address of the playground on another domain, which still comes through [Entrypoint](https://github.com/k18k/entrypoint).

At Cloudflare, under Networking → Tunnels, each tunnel has its addresses as *published applications*. Adding one there makes its DNS record too, if there is none with that name:

| Tunnel | Address | Service |
|---|---|---|
| `uxide` | `uxide.dev` | `http://docs:8082` |
| `uxide` | `www.uxide.dev` | `http://docs:8082`, but a redirect rule of the domain leads to `uxide.dev` before |
| `uxide` | `docs.uxide.dev` | `http://docs:8080` |
| `uxide` | `kitchen-sink.uxide.dev` | `http://kitchen-sink:8080` |
| `uxide-playground` | `playground.uxide.dev` | `http://172.31.77.2:8080` |

The playground is in `/opt/uxide-playground`, as [its README](../playground/README.md#on-a-server) says. Then the two files for systemd:

```bash
sudo cp uxide-update.service uxide-update.timer /etc/systemd/system/
```

```bash
sudo systemctl enable --now uxide-update.timer
```

`journalctl -u uxide-update` says what it did. To stay with one version, name its image in `compose.override.yaml`, by the hash of the commit: `ghcr.io/k18k/uxide-docs:<hash>`.
