# nginz control plane: Rust binary + the compiled React admin console.

FROM docker.io/library/node:22-alpine AS web
WORKDIR /web
COPY web/package.json web/package-lock.json* ./
RUN npm install
COPY web/ ./
RUN npm run build

FROM docker.io/library/rust:1-alpine AS build
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY templates ./templates
# The template is compiled in via include_str!, so templates/ must be present.
# Keep the intermediate layer small: the final image only needs the binary,
# not the whole Cargo target tree (which fills container storage on commit).
RUN cargo build --release -p nginz-app \
    && cp /src/target/release/nginz-app /usr/local/bin/nginz \
    && cargo clean

FROM docker.io/library/alpine:3.22
RUN addgroup -g 10001 -S nginz \
    && adduser -u 10001 -S -G nginz -H -s /sbin/nologin nginz \
    && mkdir -p /config /app/web
COPY --from=build /usr/local/bin/nginz /usr/local/bin/nginz
COPY --from=web /web/dist /app/web
WORKDIR /app
ENV NGINZ_WEB_DIR=/app/web

USER 10001:10001
EXPOSE 8090
ENTRYPOINT ["/usr/local/bin/nginz"]
