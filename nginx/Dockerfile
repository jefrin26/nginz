# nginz data plane: nginx + the reload agent.
#
# Runs as uid 10001 (never root) so it works under rootless Podman with
# `--userns=keep-id:uid=10001,gid=10001`. Inside the container it listens on
# 8080/8443/8081; publish 80/443 on the host.
FROM docker.io/library/nginx:alpine

RUN apk add --no-cache inotify-tools \
    && addgroup -g 10001 -S nginz \
    && adduser -u 10001 -S -G nginz -H -s /sbin/nologin nginz \
    && mkdir -p /config /etc/nginx/certs \
    && chown -R 10001:10001 /config /etc/nginx/certs

COPY nginx.conf /etc/nginx/nginx.conf
COPY agent.sh /usr/local/bin/nginz-agent
COPY entrypoint.sh /usr/local/bin/nginz-entrypoint

RUN chmod 0755 /usr/local/bin/nginz-agent /usr/local/bin/nginz-entrypoint

USER 10001:10001
EXPOSE 8080 8081 8443

ENTRYPOINT ["/usr/local/bin/nginz-entrypoint"]
