#!/bin/sh
set -eu

CONFIG_DIR="${NGINZ_CONFIG_DIR:-/config}"
ACTIVE="$CONFIG_DIR/active/nginz.conf"
FALLBACK='server { listen 8080 default_server; server_name _; return 404; }'

mkdir -p "$CONFIG_DIR/inbox" "$CONFIG_DIR/active" "$CONFIG_DIR/status" "$CONFIG_DIR/.tmp"
[ -f "$ACTIVE" ] || printf '%s\n' "$FALLBACK" > "$ACTIVE"

# Never let a config left over from a previous crash wedge startup. Seed a
# minimal fallback so nginx still listens on :8080 (the real default server
# lives in the generated active config once the control plane reconciles).
if ! nginx -t -q >/tmp/nginz-boot-test 2>&1; then
    echo "nginz: active config failed validation, starting with defaults:" >&2
    sed -n '1,20p' /tmp/nginz-boot-test >&2 || true
    printf '%s\n' "$FALLBACK" > "$ACTIVE"
fi

/usr/local/bin/nginz-agent &
exec nginx -g 'daemon off;'
