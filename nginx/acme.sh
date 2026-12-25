#!/bin/sh
# nginz ACME daemon (certbot, running as uid 10001).
#
# Contract with the Rust control plane:
#   /config/settings.json   <- operator settings from the admin console
#   /config/acme/desired.json <- {"certs":[{"slug","domains","challenge"}]}
#   /config/acme/status.json  -> {"certs":[{"slug","status","domains","error"}]}
#
# Certificates live under /config/letsencrypt/live/<slug>/{fullchain,privkey}.pem
# on the shared config volume, where the rendered nginx config reads them.
# HTTP-01 tokens are served by nginx from /config/acme/www.
set -u

CONFIG_DIR="${NGINZ_CONFIG_DIR:-/config}"
SETTINGS="$CONFIG_DIR/settings.json"
DESIRED="$CONFIG_DIR/acme/desired.json"
STATUS="$CONFIG_DIR/acme/status.json"
CA_MARKER="$CONFIG_DIR/acme/ca-mode"
LE_DIR="$CONFIG_DIR/letsencrypt"
WEBROOT="$CONFIG_DIR/acme/www"
DNS_CREDS="$CONFIG_DIR/acme/dns-credentials.ini"
EMAIL=""
DNS_PROVIDER=""
RENEW_SECONDS=$((30 * 86400))
STAGING=""
CA_MODE="production"

mkdir -p "$CONFIG_DIR/acme/www/.well-known/acme-challenge" "$(dirname "$STATUS")"

load_settings() {
    EMAIL=""
    DNS_PROVIDER=""
    renew_days=30
    staging="false"
    if [ -f "$SETTINGS" ]; then
        EMAIL=$(jq -r '.acme_email // empty' "$SETTINGS" 2>/dev/null || true)
        DNS_PROVIDER=$(jq -r '.acme_dns_provider // empty' "$SETTINGS" 2>/dev/null || true)
        renew_days=$(jq -r '.acme_renew_days // 30' "$SETTINGS" 2>/dev/null || printf '30')
        staging=$(jq -r '.acme_staging // false' "$SETTINGS" 2>/dev/null || printf 'false')
    fi
    case "$renew_days" in
        ''|*[!0-9]*) renew_days=30 ;;
    esac
    if [ "$renew_days" -lt 1 ] || [ "$renew_days" -gt 365 ]; then
        renew_days=30
    fi
    RENEW_SECONDS=$((renew_days * 86400))
    STAGING=""
    case "$staging" in
        true|1|yes) STAGING="--staging"; CA_MODE="staging" ;;
        *) CA_MODE="production" ;;
    esac
}

load_settings
PREVIOUS_CA=$(cat "$CA_MARKER" 2>/dev/null || true)

# Wait for the nginx master so the ACME webroot is reachable before issuing.
i=0
while [ ! -f /tmp/nginx.pid ] && [ "$i" -lt 100 ]; do
    i=$((i + 1))
    sleep 0.1
done

reload_nginx() {
    nginx -s reload >/dev/null 2>&1 || :
}

issue() {
    slug=$1
    challenge=$2
    domains_json=$3
    err_file="$CONFIG_DIR/acme/.certbot-$slug.err"

    common="--non-interactive --agree-tos --email $EMAIL $STAGING \
        --config-dir $LE_DIR --work-dir $LE_DIR/work --logs-dir $LE_DIR/logs \
        --cert-name $slug"
    case "$challenge" in
        dns-01)
            if ! printf '%s' "$DNS_PROVIDER" | grep -Eq '^[a-z0-9][a-z0-9-]*$'; then
                printf 'DNS provider is not configured in Settings for wildcard certificate %s\n' "$slug"
                return 1
            fi
            if [ ! -f "$DNS_CREDS" ]; then
                printf 'DNS credentials file not found: %s\n' "$DNS_CREDS"
                return 1
            fi
            extra="--dns-$DNS_PROVIDER --dns-$DNS_PROVIDER-credentials $DNS_CREDS"
            ;;
        *)
            extra="--webroot -w $WEBROOT"
            ;;
    esac

    # shellcheck disable=SC2086
    set -- $common $extra
    domain_args=""
    for domain in $(printf '%s' "$domains_json" | jq -r '.[]'); do
        set -- "$@" -d "$domain"
    done

    if certbot certonly "$@" >"$err_file" 2>&1; then
        rm -f "$err_file"
        reload_nginx
        return 0
    fi
    tail -n 8 "$err_file" | tr '\n' ' '
    rm -f "$err_file"
    return 1
}

write_status() {
    payload=$1
    printf '%s\n' "$payload" > "$STATUS.tmp"
    mv "$STATUS.tmp" "$STATUS"
}

while :; do
    load_settings
    if [ -f "$DESIRED" ]; then
        payload='{"certs":[]}'
        changed=0
        all_ok=1
        force_ca=0
        [ "$PREVIOUS_CA" = "$CA_MODE" ] || force_ca=1
        while IFS="$(printf '\t')" read -r slug challenge domains_json; do
            [ -n "$slug" ] || continue
            cert="$LE_DIR/live/$slug/fullchain.pem"
            previous_domains=$(jq -c --arg slug "$slug" \
                '.certs[]? | select(.slug == $slug) | .domains' \
                "$STATUS" 2>/dev/null | head -n 1 || true)
            status="ok"
            error=""
            if [ ! -f "$cert" ] || [ "$previous_domains" != "$domains_json" ] || [ "$force_ca" -eq 1 ]; then
                status="pending"
                if [ -z "$EMAIL" ]; then
                    error="ACME account email is not configured in Settings"
                    all_ok=0
                else
                    result=$(issue "$slug" "$challenge" "$domains_json") && status="ok" || {
                        status="error"
                        error="$result"
                        all_ok=0
                    }
                fi
                changed=1
            elif ! openssl x509 -in "$cert" -noout -checkend "$RENEW_SECONDS" >/dev/null 2>&1; then
                if [ -z "$EMAIL" ]; then
                    status="error"
                    error="ACME account email is not configured in Settings"
                    all_ok=0
                else
                    result=$(issue "$slug" "$challenge" "$domains_json") && status="ok" || {
                        status="error"
                        error="$result"
                        all_ok=0
                    }
                fi
                changed=1
            fi
            payload=$(printf '%s' "$payload" | jq \
                --arg slug "$slug" \
                --arg status "$status" \
                --argjson domains "$domains_json" \
                --arg error "$error" \
                '.certs += [{slug: $slug, status: $status, domains: $domains, error: $error}]')
        done <<EOF
$(jq -r '.certs[] | [.slug, .challenge, (.domains | tojson)] | @tsv' "$DESIRED" 2>/dev/null || true)
EOF
        if [ "$changed" -eq 1 ] || [ ! -f "$STATUS" ]; then
            write_status "$payload"
        fi
        if [ "$all_ok" -eq 1 ] && [ "$force_ca" -eq 1 ]; then
            printf '%s\n' "$CA_MODE" > "$CA_MARKER.tmp"
            mv "$CA_MARKER.tmp" "$CA_MARKER"
            PREVIOUS_CA="$CA_MODE"
        fi
    fi
    sleep 60
done
