# nginz data plane: nginx + the reload agent + certbot ACME client.
#
# Runs as uid 10001 (never root) so it works under rootless Podman with
# `--userns=keep-id:uid=10001,gid=10001`. Inside the container it listens on
# the public nginx ports (80/443 and any published nginz.port) plus 8081 for
# internal stub_status.
#
# For DNS-01 (wildcard certificates), rebuild with your provider's plugin:
#   podman build --build-arg NGINZ_CERTBOT_DNS_PLUGIN=certbot-dns-cloudflare \
#     -t localhost/nginz-nginx:latest -f nginx/Dockerfile nginx
FROM docker.io/library/nginx:alpine

ARG NGINZ_CERTBOT_DNS_PLUGIN=""

RUN apk add --no-cache inotify-tools jq openssl certbot \
    && if [ -n "$NGINZ_CERTBOT_DNS_PLUGIN" ]; then \
        case "$NGINZ_CERTBOT_DNS_PLUGIN" in \
            certbot-dns-[a-z0-9-]*) apk add --no-cache "$NGINZ_CERTBOT_DNS_PLUGIN" ;; \
            *) echo "invalid NGINZ_CERTBOT_DNS_PLUGIN: $NGINZ_CERTBOT_DNS_PLUGIN" >&2; exit 1 ;; \
        esac; \
    fi \
    && addgroup -g 10001 -S nginz \
    && adduser -u 10001 -S -G nginz -H -s /sbin/nologin nginz \
    && mkdir -p /config/acme/www/.well-known/acme-challenge \
    && chown -R 10001:10001 /config

COPY nginx.conf /etc/nginx/nginx.conf
COPY agent.sh /usr/local/bin/nginz-agent
COPY acme.sh /usr/local/bin/nginz-acme
COPY entrypoint.sh /usr/local/bin/nginz-entrypoint

RUN chmod 0755 /usr/local/bin/nginz-agent /usr/local/bin/nginz-acme /usr/local/bin/nginz-entrypoint

USER 10001:10001
EXPOSE 80 443 8081

ENTRYPOINT ["/usr/local/bin/nginz-entrypoint"]
