# nginz

A small, label-driven reverse proxy: **nginx as the data plane**, a **Rust
control plane** that turns Podman labels into configuration, and a **read-only
React admin console** for routes and live stats. The console has a dedicated
live monitor fed by the stats stream, and remembers your light or dark theme.

It is deliberately not Traefik. There is no plugin system, no middleware
stack, no ACME, no per-route metrics (yet), and no way to edit routes from the
browser. You add labels to a container, and about three seconds later its
hostname is served.

```
                  labels                     filesystem
  ┌───────────┐  discovery  ┌──────────────┐  inbox/   ┌──────────────────┐
  │  Podman   │────────────▶│ nginz-control│──────────▶│   nginz-nginx    │
  │ (aardvark)│   API       │   (Rust)     │◀──────────│ nginx + agent.sh │
  └───────────┘             └──────┬───────┘  status/  └──────────────────┘
        ▲                          │ HTTP/SSE                    │
        │ socket                   ▼                             │ :80 :443
        │                  ┌──────────────┐                      ▼
        └──────────────────│  React admin │                 upstreams on
           (never directly) │   console    │             synapse-bridge
                           └──────────────┘
```

## Two images, one network, one volume

| Container       | Image                      | Listens (inside)     | Role                                        |
| --------------- | -------------------------- | -------------------- | ------------------------------------------- |
| `nginz-nginx`   | `localhost/nginz-nginx`    | 8080, 8443, 8081     | nginx + the reload agent; owns `active/`    |
| `nginz-control` | `localhost/nginz-control`  | 8090                 | Rust API, reconciler, stats, serves the SPA |

Both run as **uid/gid 10001**, share the `nginz-config` volume and the
`synapse-bridge` bridge network, and never run as root. The admin console is
password-protected and reachable through nginx on the names in
`NGINZ_ADDRESSES`, plus a loopback-only direct listener as a fallback.

## Labels

| Label            | Required | Example               | Notes                                                    |
| ---------------- | -------- | --------------------- | -------------------------------------------------------- |
| `nginz.enable`   | yes      | `true`                | Opt in. Absent/false = ignored.                          |
| `nginz.host`     | yes      | `app.example.com`     | Lowercase DNS name or IP; a single leading `*.` is allowed. |
| `nginz.port`     | no       | `37002`               | Public nginx port; omitted = the normal HTTP listener.   |
| `nginz.upstream_port` | no   | `3000`                | Backend port; defaults to `nginz.port`.                  |
| `nginz.path`     | no       | `/api`                | Location prefix. Default `/`.                            |
| `nginz.tls`      | no       | `true`                | Enables TLS on the selected public port.                 |
| `nginz.cert`     | with TLS | `wildcard`            | Reads `/etc/nginx/certs/<cert>.crt` and `.key`.          |
| `nginz.self`     | no       | `true`                | Marks nginz's own containers so they are never routed.   |

```sh
podman run -d --name whoami --network synapse-bridge \
  --label nginz.enable=true \
  --label nginz.host=whoami.example.com \
  --label nginz.port=37002 \
  traefik/whoami
```

This serves the container at `http://whoami.example.com:37002/`. For an IP
address, the port is the route identifier:

```text
http://10.0.0.7:37002/  ->  container:37002
```

The nginx container must publish the requested public port. Compose publishes
`37000-37999` by default; change `NGINZ_EDGE_PORT_RANGE` in `.env` if your
labels use another range. If the application listens on a different internal
port, add `nginz.upstream_port`:

```yaml
nginz.port: "37002"
nginz.upstream_port: "8080"
```

Labels are immutable in the same sense as Traefik: `podman container update`
does not change them, so changing a label means recreating the container.
Keeping labels and the UI apart is what lets the UI stay read-only with a
single writer.

### Certificates

Mount a certificates directory at `/etc/nginx/certs`. With compose, that
directory is `NGINZ_CERTS_DIR` (default `./certs`).
`nginz.cert` is a slug, not a path:

```
certs/
├── wildcard.crt
└── wildcard.key
```

Renewing a file is picked up on the next nginx reload.

## The three contracts

The system is held together by three narrow, separately testable seams.

**1. UI ↔ API** — `crates/nginz-api/src/dto.rs`. HTTP/JSON plus an SSE stream.
The DTOs derive `ts-rs`, so `web/src/bindings/` is generated, never
hand-written. The browser has no route to Podman or nginx.

```
GET  /api/health          control-plane identity and active source
GET  /api/routes          desired routes + rejected containers + render hash
GET  /api/status          result of the last config apply
GET  /api/stats           ring-buffer snapshot
GET  /api/stats/stream    SSE, one `stats` event every 2s
GET  /api/config          the configuration nginx is actually running
POST /api/reconcile       ask for an immediate reconcile
```

**2. Rust ↔ nginx** — a filesystem protocol, because the two processes live in
separate containers and cannot signal each other:

| Path                     | Writer | Meaning                                                       |
| ------------------------ | ------ | ------------------------------------------------------------- |
| `inbox/candidate.conf`   | Rust   | Rendered config. Written to `.tmp/` then renamed into place.   |
| `active/nginz.conf`      | agent  | The config nginx is running. Only the agent writes here.       |
| `status/result.txt`      | agent  | `OK <sha256>` or `FAIL <sha256>` followed by nginx's stderr.   |

The agent is a ~40-line POSIX shell script (`nginx/agent.sh`) running inside
the nginx image, because `nginx -t` needs that image's modules and paths. On a
candidate it: backs up `active/`, copies the candidate in, runs `nginx -t`,
reloads on success, restores the backup on failure, and always writes a status
line. A config that never validates never reaches the running server.

**3. nginx ↔ template** — `templates/server.conf.j2`, one block per
`(public port, host)` virtual host (routes sharing both become locations of
the same server), rendered with `minijinja` in strict-undefined mode. It is a
normal nginx config with variables, not a config DSL. Every value interpolated
into it has already passed validation in `nginz-domain` (hosts, paths, slugs,
container names), because nginx config is text and unvalidated text is config
injection.

## Correctness and failure behaviour

- **Cache invariant.** Everything the control plane caches is rebuildable.
  Delete `/config` and the next reconcile regenerates it. Route truth is the
  labels plus nginx's `active/`; nothing is persisted as a second source of
  truth.
- **Hash skip.** Rendered output is hashed; an unchanged hash means no write
  and no reload. A noisy discovery loop cannot hammer nginx.
- **Debounce.** Discovery polls every 3s and `POST /api/reconcile` triggers an
  immediate pass; both funnel into one reconcile task.
- **Last known good.** A failed apply keeps the previous `active/` config
  serving traffic and surfaces the nginx error in the console banner.
- **Startup recovery.** The nginx entrypoint validates `active/` before
  starting and empties it if a previous crash left something unloadable.
- **Single writer.** Only the reconcile task mutates the route snapshot
  (`ArcSwap`); only the stats task mutates the sample ring (`RwLock<VecDeque>`).

## MVVM layering

| Layer             | Lives in                                        | Owns                                                     |
| ----------------- | ----------------------------------------------- | -------------------------------------------------------- |
| View              | `web/src/{pages,components}`                    | Rendering, local UI state                                |
| ViewModel (client)| `web/src/viewmodels`, `web/src/api`             | Queries, SSE wiring, presentation selectors              |
| ViewModel (server)| `crates/nginz-api`                              | DTOs, endpoint composition, published snapshot           |
| Model             | `crates/nginz-{domain,podman,nginx,stats}`      | Rules, discovery, rendering, telemetry                   |
| Wiring            | `crates/nginz-app`                              | Process lifecycle, loops, configuration                  |

Dependencies point one way: `View → ViewModel → Model`. `nginz-domain` has no
infrastructure dependencies at all; `nginz-podman` is the only crate that knows
`bollard` exists; `nginz-nginx` is the only crate that knows about the inbox
protocol or `minijinja`.

## Rootless deployment

Prerequisites:

```sh
# allow binding 80/443 as an unprivileged user
sudo sysctl -w net.ipv4.ip_unprivileged_port_start=0
# keep user services and the Podman API alive without a login session
loginctl enable-linger "$USER"
systemctl --user enable --now podman.socket
```

Configure and run:

```sh
cp .env.example .env
$EDITOR .env                 # addresses, ports, certificates, admin password
podman compose up -d
```

Plain `podman compose up -d` rebuilds the admin console on every run: Compose
recreates the one-shot `web-build` container, which compiles the UI into the
`nginz-web` volume. The control plane serves the new files from that volume
without a restart. Use `podman compose up -d --build` only when the Rust or
nginx sources change — that additionally rebuilds the two images.

(or `podman-compose up -d` on installs where `podman compose` is not wired up).
Tear down with `podman compose down`; volumes are kept.

After start, the admin console is at <http://127.0.0.1:8090> and, when
`NGINZ_ADDRESSES` is set, on those names through nginx on ports 80/443.

### Addresses, ports and the admin console

`NGINZ_ADDRESSES` is a comma-separated list of the names and/or IPs this
deployment answers to. It does two things:

1. nginx serves the password-protected admin console (and its API) on those
   names, so the console is reachable without a second port.
2. Container routes whose `nginz.host` label falls outside the list are
   rejected with a `host_not_allowed` issue instead of being rendered. The
   port is selected by each route's `nginz.port` label.

Pick one shape:

```sh
NGINZ_ADDRESSES=*.example.com                 # wildcard domain only
NGINZ_ADDRESSES=203.0.113.10                  # IP only
NGINZ_ADDRESSES=*.example.com,203.0.113.10    # both
NGINZ_ADDRESSES=                              # no filter, console on :8090 only
```

A wildcard matches subdomains only: `*.example.com` covers `app.example.com`
but not `example.com`. nginx allows one server block per `(port, name)`, so a
route on `10.0.0.7:37002` does not conflict with the console on the normal
HTTP port. When a route already uses a console name and port, the console's
`/` location is merged into that route's server block. If that route already
serves `/`, the console cannot share the pair and is skipped with a
`console_host_conflict` issue; the direct listener still works. An exact
console name coexists with a route wildcard (and vice versa), because nginx
prefers the exact name and keeps both blocks. Set `NGINZ_CONSOLE_TLS=true` and
`NGINZ_CONSOLE_CERT=<name>` to terminate TLS for standalone console vhosts with
a certificate already in `NGINZ_CERTS_DIR`; a merged console inherits the
route's TLS settings.

`NGINZ_ADMIN_USER` / `NGINZ_ADMIN_PASSWORD` enable HTTP Basic auth in the
control plane. The whole console and API are covered; only `/api/health` stays
open so the container health check does not need credentials. Generate a
password with `openssl rand -hex 16`. An empty password disables auth and
should only be used for local development.

Basic auth protects access, not the transport: over plain HTTP the password is
readable on the wire. On a public host, enable `NGINZ_CONSOLE_TLS` (or reach the
loopback listener through an SSH tunnel) rather than exposing the console over
port 80.

### As systemd units (Quadlet)

```sh
cp deploy/quadlet/* ~/.config/containers/systemd/
systemctl --user daemon-reload
systemctl --user start nginz-nginx nginz-control
journalctl --user -u nginz-control -f
```

The unit files encode the same flags as the Compose service:
`RemapUsers=keep-id` with `RemapUid/RemapGid=10001`, `:z` volume labels for
SELinux, the user's Podman socket, and loopback-only publishing for the console.
They do not read `.env` automatically; add an absolute path to enable the
addresses and admin password, for example:

```ini
# in nginz-control.container, under [Container]
EnvironmentFile=/home/you/code/nginz/.env
```

The nginx unit mounts `%h/.config/nginz/certs` as the certificate directory;
change that `Volume=` line to the absolute path of `NGINZ_CERTS_DIR` if you
keep certificates somewhere else.

If you run Podman *inside* a container or on a system without SELinux
relabelling, drop the `,z` / `:z` suffixes.

`RemapUid`/`RemapGid` require Podman 4.5 or newer (and a matching Quadlet).
Compose expresses the same mapping with
`userns_mode: "keep-id:uid=10001,gid=10001"`.

### How requests reach a container

Routes listen publicly on `host:nginz.port` and proxy to
`http://<container-name>:<nginz.upstream_port>`, never to an IP. If
`nginz.upstream_port` is omitted, it equals `nginz.port`. Name resolution comes
from Podman's aardvark-dns, which only works on a user-defined network — that
is why everything shares `synapse-bridge` rather than using the default bridge
or host networking.

## Configuration

| Variable                 | Default                                 | Meaning                                                  |
| ------------------------ | --------------------------------------- | -------------------------------------------------------- |
| `NGINZ_ADDRESSES`        | empty                                   | Names/IPs for the console vhost and route allow-list      |
| `NGINZ_CONSOLE_TLS`      | `false`                                 | Serve the console over HTTPS                              |
| `NGINZ_CONSOLE_CERT`     | empty                                   | Certificate name in `NGINZ_CERTS_DIR` for the console     |
| `NGINZ_CONSOLE_UPSTREAM` | `nginz-control:8090`                    | Where nginx sends console/API traffic                     |
| `NGINZ_ADMIN_USER`       | `admin`                                 | HTTP Basic auth user                                      |
| `NGINZ_ADMIN_PASSWORD`   | empty (auth disabled)                   | HTTP Basic auth password                                  |
| `NGINZ_CONFIG_DIR`       | `/config`                               | Shared protocol volume                                    |
| `NGINZ_LISTEN`           | `0.0.0.0:8090`                          | API/console bind address                                  |
| `NGINZ_WEB_DIR`          | `web/dist`                              | Compiled admin console                                    |
| `NGINZ_SOURCE`           | `auto`                                  | `podman`, `static`, or `auto` (fallback)                  |
| `NGINZ_PODMAN_SOCK`      | `/run/podman/podman.sock`               | Podman API socket                                         |
| `NGINZ_STATS_URL`        | `http://127.0.0.1:8081/stub_status`     | nginx `stub_status` endpoint                              |
| `NGINZ_RECONCILE_MS`     | `3000`                                  | Discovery interval                                        |
| `NGINZ_STATS_MS`         | `5000`                                  | Telemetry interval                                        |
| `NGINZ_STALE_MS`         | `max(4 × reconcile, 10s)`               | When the UI flags the snapshot as stale                   |
| `NGINZ_STATS_CAPACITY`   | `720`                                   | Samples retained in memory                                |

`NGINZ_SOURCE=static` serves a fixed demo dataset and does not wait for the
nginx agent, which makes it usable without Podman or nginx.

Compose also reads `NGINZ_BIND_IP`, `NGINZ_HTTP_PORT`,
`NGINZ_HTTPS_PORT`, `NGINZ_EDGE_PORT_RANGE`, `NGINZ_CONSOLE_BIND`,
`NGINZ_CONSOLE_PORT`, `NGINZ_CERTS_DIR` and `NGINZ_PODMAN_SOCK`;
`.env.example` documents each one. Custom route ports must fall inside
`NGINZ_EDGE_PORT_RANGE` so the nginx container can receive them.

## Local development

```sh
# Rust: API with demo data on :8090
NGINZ_SOURCE=static NGINZ_CONFIG_DIR=/tmp/nginz-config cargo run -p nginz-app

# React: hot reload on :5173, proxying /api to :8090
cd web && npm install && npm run dev

# Regenerate TypeScript bindings after changing a DTO
make bindings
```

Checks:

```sh
cargo test --workspace            # domain, render, status parsing, ring buffer
cd web && npm run build           # tsc --noEmit + vite build
```

## Stats, and what v1 deliberately omits

v1 shows nginx's global counters from `stub_status` (active connections,
accepts, requests, reading/writing/waiting) and per-container CPU, memory and
network totals from the Podman API, sampled into a bounded in-memory ring and
pushed over SSE. Sparklines are hand-rolled SVG; there is no chart library.

Not in v1: ACME, per-route traffic breakdown (needs access-log parsing),
middlewares, multi-instance HA, a manual route editor, a raw config editor,
Kubernetes.

## Repository layout

```
crates/nginz-domain     pure rules: labels → validated routes
crates/nginz-podman     ContainerSource: Podman socket + static fixture
crates/nginz-nginx      template rendering, inbox/status protocol
crates/nginz-stats      stub_status parsing, sample ring buffer
crates/nginz-api        DTOs, app state, axum router, SSE + admin auth
crates/nginz-app        binary: config, reconcile + stats loops, serve
templates/              per-virtual-host nginx templates (compiled in)
nginx/                  nginx image: nginx.conf, entrypoint, reload agent
control/                control-plane image (Rust + built React app)
web/                    React admin console (Vite + TS + TanStack Query)
deploy/                 run/stop scripts and rootless Quadlet units
certs/                  TLS certificates (contents ignored by git)
compose.yml             two services, one network, one volume
.env.example            every deployment setting, documented
```

## License

MIT.
