#!/usr/bin/env bash
# Build and run nginz as two rootless Podman containers on one bridge network.
#
#   ./deploy/run.sh            # build images, (re)create containers
#   ./deploy/run.sh --no-build # reuse existing images
#
# Reads `.env` from the repository root if present (the same file compose uses),
# so addresses, ports, certificates and the admin password are configured in
# one place. Without `.env`, the console listens on 127.0.0.1:8090 with auth
# disabled and all route hosts are accepted.
#
# Requires: rootless Podman, and ports 80/443 to be unprivileged on the host:
#   sudo sysctl -w net.ipv4.ip_unprivileged_port_start=0
set -euo pipefail

here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
repo=$(dirname -- "$here")
build=1
[[ "${1:-}" == "--no-build" ]] && build=0

# Same configuration file as `podman compose`.
if [[ -f "$repo/.env" ]]; then
  set -a
  # shellcheck disable=SC1091
  . "$repo/.env"
  set +a
else
  echo "warning: $repo/.env not found; using defaults (console on 127.0.0.1:8090, no auth)." >&2
fi

command -v podman >/dev/null || { echo "podman is required" >&2; exit 1; }

http_port=${NGINZ_HTTP_PORT:-80}
https_port=${NGINZ_HTTPS_PORT:-443}
bind_ip=${NGINZ_BIND_IP:-0.0.0.0}
console_bind=${NGINZ_CONSOLE_BIND:-127.0.0.1}
console_port=${NGINZ_CONSOLE_PORT:-8090}
podman_sock=${NGINZ_PODMAN_SOCK:-${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/podman/podman.sock}

# Relative cert paths in .env are relative to the repository, not the caller.
certs_dir=${NGINZ_CERTS_DIR:-$repo/certs}
case "$certs_dir" in
  /*) ;;
  *) certs_dir="$repo/${certs_dir#./}" ;;
esac
mkdir -p "$certs_dir"

min_port=$(( http_port < https_port ? http_port : https_port ))
if (( min_port < 1024 )); then
  port_start=$(sysctl -n net.ipv4.ip_unprivileged_port_start 2>/dev/null || echo 1024)
  if (( port_start > min_port )); then
    echo "warning: net.ipv4.ip_unprivileged_port_start=$port_start; binding host ports $http_port/$https_port will fail." >&2
    echo "         fix with: sudo sysctl -w net.ipv4.ip_unprivileged_port_start=0" >&2
  fi
fi

if (( build )); then
  echo "==> building nginz-nginx"
  podman build -t localhost/nginz-nginx:latest -f "$repo/nginx/Dockerfile" "$repo/nginx"
  echo "==> building nginz-control"
  podman build -t localhost/nginz-control:latest -f "$repo/control/Dockerfile" "$repo"
fi

podman network exists synapse-bridge || {
  echo "error: Podman network synapse-bridge does not exist." >&2
  exit 1
}
podman volume exists nginz-config || podman volume create nginz-config

for name in nginz-control nginz-nginx; do
  podman rm -f "$name" >/dev/null 2>&1 || true
done

echo "==> starting nginz-nginx"
podman run -d --name nginz-nginx \
  --network synapse-bridge \
  --userns=keep-id:uid=10001,gid=10001 \
  -p "$bind_ip:$http_port:8080" \
  -p "$bind_ip:$https_port:8443" \
  -v nginz-config:/config:U,z \
  -v "$certs_dir:/etc/nginx/certs:ro,z" \
  --label nginz.self=true \
  --restart unless-stopped \
  localhost/nginz-nginx:latest >/dev/null

# Pass the whole .env to the control plane when it exists; explicit -e below
# wins for the values that are deployment wiring rather than user settings.
env_args=()
if [[ -f "$repo/.env" ]]; then
  env_args=(--env-file "$repo/.env")
fi

echo "==> starting nginz-control"
podman run -d --name nginz-control \
  --network synapse-bridge \
  --userns=keep-id:uid=10001,gid=10001 \
  -p "$console_bind:$console_port:8090" \
  -v nginz-config:/config:U,z \
  -v "$podman_sock:/run/podman/podman.sock" \
  "${env_args[@]}" \
  -e NGINZ_SOURCE=podman \
  -e NGINZ_STATS_URL=http://nginz-nginx:8081/stub_status \
  -e NGINZ_PODMAN_SOCK=/run/podman/podman.sock \
  --label nginz.self=true \
  --restart unless-stopped \
  localhost/nginz-control:latest >/dev/null

echo
echo "nginz is starting."
echo "  admin console : http://$console_bind:$console_port"
if [[ -n "${NGINZ_ADDRESSES:-}" ]]; then
  echo "  console vhost : ${NGINZ_ADDRESSES} (via the edge on ${bind_ip}:${http_port})"
fi
echo "  edge          : http://$bind_ip:$http_port (containerised routes)"
echo "  certs         : $certs_dir/<name>.crt|.key"
echo
echo "  podman logs -f nginz-control"
