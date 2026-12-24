#!/bin/sh
# nginz reload agent.
#
# Contract with the Rust control plane:
#   inbox/candidate.conf  <- written atomically by Rust
#   active/nginz.conf     <- owned by this agent
#   status/result.txt     -> "OK <hash>" or "FAIL <hash>" + nginx stderr
#
# Validation happens here, inside the nginx image, because `nginx -t` needs
# the modules and paths that only exist here.
set -u

CONFIG_DIR="${NGINZ_CONFIG_DIR:-/config}"
INBOX="$CONFIG_DIR/inbox"
ACTIVE="$CONFIG_DIR/active/nginz.conf"
BACKUP="$CONFIG_DIR/active/nginz.conf.bak"
STATUS_DIR="$CONFIG_DIR/status"
RESULT="$STATUS_DIR/result.txt"
CANDIDATE="$INBOX/candidate.conf"

mkdir -p "$INBOX" "$STATUS_DIR" "$(dirname "$ACTIVE")"

# Wait for the nginx master before we try to signal it.
i=0
while [ ! -f /tmp/nginx.pid ] && [ "$i" -lt 100 ]; do
    i=$((i + 1))
    sleep 0.1
done

while :; do
    inotifywait -q -e close_write -e moved_to "$INBOX" >/dev/null 2>&1 || {
        sleep 1
        continue
    }
    [ -f "$CANDIDATE" ] || continue

    hash=$(sha256sum "$CANDIDATE" | awk '{print $1}')

    # Keep the live config until the candidate has passed validation.
    cp "$ACTIVE" "$BACKUP" 2>/dev/null || : > "$BACKUP"
    cp "$CANDIDATE" "$ACTIVE"

    if nginx -t -q >/tmp/nginz-test 2>&1 && nginx -s reload >/tmp/nginz-test 2>&1; then
        printf 'OK %s\n' "$hash" > "$RESULT.tmp"
    else
        # A bad template must never leave active/nginz.conf claiming success.
        cp "$BACKUP" "$ACTIVE"
        cp "$BACKUP" "$ACTIVE"
        {
            printf 'FAIL %s\n' "$hash"
            cat /tmp/nginz-test
        } > "$RESULT.tmp"
    fi
    mv "$RESULT.tmp" "$RESULT"
done
