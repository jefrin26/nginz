#!/bin/sh
set -eu

CONFIG_DIR="${NGINZ_CONFIG_DIR:-/config}"
ACTIVE="$CONFIG_DIR/active/nginz.conf"

mkdir -p "$CONFIG_DIR/inbox" "$CONFIG_DIR/active" "$CONFIG_DIR/status" "$CONFIG_DIR/.tmp"
[ -f "$ACTIVE" ] || : > "$ACTIVE"

# Never let a config left over from a previous crash wedge startup.
if ! nginx -t -q >/tmp/nginz-boot-test 2>&1; then
    echo "nginz: active config failed validation, starting with defaults:" >&2
    sed -n '1,20p' /tmp/nginz-boot-test >&2 || true
    : > "$ACTIVE"
fi

/usr/local/bin/nginz-agent &
exec nginx -g 'daemon off;'
