#!/usr/bin/env bash
# SSH into the running test VM with its own key.
#   dev/vm/ssh.sh                                  interactive shell
#   dev/vm/ssh.sh journalctl --user -b             run one command
set -euo pipefail
IMAGES="$(cd "$(dirname "$0")" && pwd)/images"
# The VM's host key changes whenever its disk is recreated, and it only listens on 127.0.0.1,
# so don't record it.
exec ssh -i "$IMAGES/id_ed25519" -p 2222 \
  -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR -o ConnectTimeout=5 \
  winxp@127.0.0.1 "$@"
