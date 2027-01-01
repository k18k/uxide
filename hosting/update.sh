#!/bin/sh
# Takes the newest images of the documentation and of the playground, if there are any. The server asks for
# them itself, so nobody outside needs a key to it. Run by uxide-update.timer.
set -eu
failed=
for folder in /opt/uxide-docs /opt/uxide-playground; do
  [ -d "$folder" ] || continue
  cd "$folder"
  # Without the network everything stays as it is.
  docker compose pull --quiet && docker compose up --detach --quiet-pull --wait --wait-timeout 180 || failed="$failed $folder"
done
# Only what no name points to any more.
docker image prune --force >/dev/null
[ -z "$failed" ] || { echo "not updated:$failed" >&2; exit 1; }
