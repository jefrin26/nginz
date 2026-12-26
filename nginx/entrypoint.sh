#!/bin/sh
set -eu

CONFIG_DIR="${NGINZ_CONFIG_DIR:-/config}"
HTTP_PORT=80
ACTIVE="$CONFIG_DIR/active/nginz.conf"

FALLBACK=$(cat <<EOF
server {
    listen $HTTP_PORT default_server;
    server_name _;
    location ^~ /.well-known/acme-challenge/ {
        root $CONFIG_DIR/acme/www;
    }
    location / {
        return 404;
    }
}
EOF
)

mkdir -p "$CONFIG_DIR/inbox" "$CONFIG_DIR/active" "$CONFIG_DIR/status" "$CONFIG_DIR/.tmp" \
    "$CONFIG_DIR/acme/www/.well-known/acme-challenge" "$CONFIG_DIR/ssl/fallback"

FALLBACK_CERT="$CONFIG_DIR/ssl/fallback/fullchain.pem"
FALLBACK_KEY="$CONFIG_DIR/ssl/fallback/privkey.pem"
if [ ! -s "$FALLBACK_CERT" ] || [ ! -s "$FALLBACK_KEY" ]; then
    tmpcert="$CONFIG_DIR/.tmp/fallback-cert.pem"
    tmpkey="$CONFIG_DIR/.tmp/fallback-key.pem"
    openssl req -x509 -newkey rsa:2048 -sha256 -days 3650 -nodes \
        -subj "/CN=nginz-fallback" \
        -addext "subjectAltName=DNS:localhost,IP:127.0.0.1" \
        -keyout "$tmpkey" -out "$tmpcert" >/dev/null 2>&1
    chmod 600 "$tmpkey"
    chmod 644 "$tmpcert"
    mv "$tmpkey" "$FALLBACK_KEY"
    mv "$tmpcert" "$FALLBACK_CERT"
fi

[ -f "$ACTIVE" ] || printf '%s\n' "$FALLBACK" > "$ACTIVE"

# Never let a config left over from a previous crash wedge startup. Seed a
# minimal fallback so nginx still listens on the HTTP port (the real server
# blocks live in the generated active config once the control plane reconciles).
if ! nginx -t -q >/tmp/nginz-boot-test 2>&1; then
    if grep -q 'Permission denied' /tmp/nginz-boot-test; then
        echo "nginz: nginx cannot bind a published low port as uid $(id -u)" >&2
        echo "nginz: on the host run: sudo sysctl -w net.ipv4.ip_unprivileged_port_start=0" >&2
    fi
    echo "nginz: active config failed validation, starting with defaults:" >&2
    sed -n '1,20p' /tmp/nginz-boot-test >&2 || true
    printf '%s\n' "$FALLBACK" > "$ACTIVE"
fi

if ! nginx -t -q >/tmp/nginz-fallback-test 2>&1; then
    if grep -q 'Permission denied' /tmp/nginz-fallback-test; then
        echo "nginz: fallback still cannot bind a low port; configure" >&2
        echo "nginz: net.ipv4.ip_unprivileged_port_start=0 on the host" >&2
    fi
fi

/usr/local/bin/nginz-agent &
/usr/local/bin/nginz-acme &
exec nginx -g 'daemon off;'
