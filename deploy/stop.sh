#!/usr/bin/env bash
# Stop and remove the nginz containers. Data volumes are kept.
set -euo pipefail
for name in nginz-control nginz-nginx; do
  podman rm -f "$name" >/dev/null 2>&1 || true
done
echo "nginz containers removed (network and volumes kept)."
