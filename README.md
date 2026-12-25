# nginz

A small, label-driven reverse proxy: **nginx as the data plane**, a **Rust
control plane** that turns Podman labels into configuration, and a **React admin
console** for routes, per-route configuration templates and live stats. The
console has a dedicated live monitor fed by the stats stream, and remembers your
light or dark theme.

It is deliberately not Traefik. There is no plugin system, no middleware
stack, no per-route metrics (yet), and no way to edit routes from the
browser. You add labels to a container, and about three seconds later its
hostname is served.

```
                  labels                     filesystem
  ┌───────────┐  discovery  ┌──────────────┐  inbox/   ┌──────────────────┐
  │  Podman   │────────────▶│ nginz-control│──────────▶│   nginz-nginx    │
   │ (aardvark)│   API       │   (Rust)     │◀──────────│ nginx + agents   │
  └───────────┘             └──────┬───────┘  status/  └──────────────────┘
        ▲                          │ HTTP/SSE                    │
        │ socket                   ▼                             │ :80 :443
        │                  ┌──────────────┐                      ▼
        └──────────────────│  React admin │                 upstreams on
           (never directly) │   console    │                   nginz-net
                           └──────────────┘
```

## Two images, one network, one volume

| Container       | Image                      | Listens (inside)     | Role                                        |
| --------------- | -------------------------- | -------------------- | ------------------------------------------- |
| `nginz-nginx`   | `localhost/nginz-nginx`    | 80, 443, 8081        | nginx edge + reload/ACME agents; owns `active/` |
| `nginz-control` | `localhost/nginz-control`  | 8090                 | Rust API, reconciler, stats, serves the SPA |

Both run as **uid/gid 10001**, share the `nginz-config` volume and the
`nginz-net` bridge network, and never run as root. Discovery is limited to
running containers attached to `nginz-net`; a labelled container on another
network is ignored. Compose and Quadlet create `nginz-net` automatically if it
does not exist, and the control plane checks/creates it on startup as well.
The admin console is password-protected and reachable through nginx on the
names configured in **Settings**, plus a loopback-only direct listener as a
fallback.

## Labels

| Label            | Required | Example               | Notes                                                    |
| ---------------- | -------- | --------------------- | -------------------------------------------------------- |
| `nginz.enable`   | yes      | `true`                | Opt in. Absent/false = ignored.                          |
| `nginz.host`     | yes      | `app.example.com`     | Lowercase DNS name or IP; a single leading `*.` is allowed. |
| `nginz.port`     | no       | `37002`               | Public nginx port; omitted = the normal HTTP listener.   |
| `nginz.upstream_port` | no   | `3000`                | Backend port; defaults to `nginz.port`.                  |
| `nginz.path`     | no       | `/api`                | Location prefix. Default `/`.                            |
| `nginz.tls`      | no       | `true`                | Enables TLS on the selected public port.                 |
| `nginz.cert`     | with TLS | `wildcard`            | Certbot slug; stores `fullchain.pem` and `privkey.pem`. |
| `nginz.self`     | no       | `true`                | Marks nginz's own containers so they are never routed.   |

```sh
podman run -d --name whoami --network nginz-net \
  --label nginz.enable=true \
  --label nginz.host=whoami.example.com \
  --label nginz.port=37002 \
  traefik/whoami
```

This serves the container directly at the nginz-nginx listener configured for
`whoami.example.com`. For an IP address, the port is the route identifier:

```text
http://10.0.0.7:37002/  ->  container:37002
```

If the application listens on a different internal port, add
`nginz.upstream_port`:

```yaml
nginz.port: "37002"
nginz.upstream_port: "8080"
```

Labels are immutable in the same sense as Traefik: `podman container update`
does not change them, so changing a label means recreating the container.
Routes stay read-only in the UI with Podman as the single writer; the console
only edits saved config templates and which template each route uses.

### TLS and ACME

nginz-nginx is the public edge and terminates TLS itself. A TLS route uses
`nginz.tls=true`, `nginz.cert=<slug>`, and normally `nginz.port=443`.
The slug is an identifier used for the certbot certificate directory; it is
not a file name supplied by the user.
Certificates are issued and renewed by certbot in the rootless nginx container:

- exact names use HTTP-01 through
  `/.well-known/acme-challenge/` on port 80;
- wildcard names use DNS-01 and require the matching Alpine
  `certbot-dns-<provider>` plugin and a credentials file;
- nginx stays HTTP-only for a TLS host until its certificate exists;
- certificate state is persistent under `/config/letsencrypt` on
  `nginz-config`.

Configure the account email, staging mode, renewal interval, DNS provider and
DNS credentials in the **Settings** page. Credentials are written to the
shared config volume with mode `0600` and are never returned by the API.
The matching plugin must be selected at image build time, for example
`NGINZ_CERTBOT_DNS_PLUGIN=certbot-dns-cloudflare`; the Settings page cannot
install image packages.

Example route labels:

```text
nginz.enable=true
nginz.host=app.example.com
nginz.port=443
nginz.upstream_port=8080
nginz.tls=true
nginz.cert=app
```
## The three contracts

The system is held together by three narrow, separately testable seams.

**1. UI ↔ API** — `crates/nginz-api/src/dto.rs`. HTTP/JSON plus an SSE stream.
The DTOs derive `ts-rs`, so `web/src/bindings/` is generated, never
hand-written. The browser has no route to Podman or nginx.

```
GET  /api/health          control-plane identity and active source (public)
GET  /api/session         current auth state (public)
POST /api/setup           first-run admin credential, bcrypt-hashed (public once)
POST /api/login           create a cookie session (public)
POST /api/logout          revoke the cookie session (public)
GET  /api/routes                    discovered routes (with template assignment) + issues + render hash
PUT  /api/routes/{id}/template      assign a template to one route (or clear with null)
GET  /api/templates                 saved templates + default template id
GET  /api/templates/builtin         compiled-in default fragment
GET  /api/templates/{id}            one template, including its body and GUI spec
POST /api/templates                 create a template from raw body or GUI spec
PUT  /api/templates/{id}            update a template
DELETE /api/templates/{id}          delete an unused, non-default template
POST /api/templates/validate        check raw route directives
POST /api/templates/preview         compile a GUI spec into nginx directives
GET  /api/status                    result of the last config apply
GET  /api/stats                     ring-buffer snapshot
GET  /api/stats/stream              SSE, one `stats` event every 2s
POST /api/reconcile                 ask for an immediate reconcile
GET  /api/settings                  current operator settings (admin only)
PUT  /api/settings                  save operator settings (admin only)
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

**3. nginx ↔ template** — a compiled-in dispatch skeleton in
`crates/nginz-nginx/src/lib.rs` plus one saved **per-route fragment** per route.
A `map` on `$server_port|$host|$request_uri` selects a key, and
`try_files /dev/null/nginz-route @$nginz_route` dispatches to that route's named
`location @nginz_route_N`. Each fragment's `body` is rendered with `minijinja`
in strict-undefined mode inside that `location`, and optional `upstream_body`
replaces that route's `upstream {}` server list. Shared `nginz_per_ip` rate-limit
and `nginz_cache` cache zones are declared at http level for the GUI maker.
Every value interpolated by the GUI compiler or by `nginz-domain` (hosts,
paths, slugs, container names, header values) is validated first, because nginx
config is text and unvalidated text is config injection.

**4. nginx ↔ certbot** — the control plane writes `/config/acme/desired.json`
with certificate slugs and SANs. The nginx-side certbot agent issues or renews
those certificates into `/config/letsencrypt/live/<slug>/` and writes
`/config/acme/status.json`. The control plane reports pending and failed
issuance as route issues.

## Correctness and failure behaviour

- **Cache invariant.** Everything the control plane caches is rebuildable.
  Delete `/config` and the next reconcile regenerates it. Route truth is the
  labels plus nginx's `active/`; intentional persistent state on that volume is
  the admin credential, saved templates, route→template assignments, and
  certbot account/certificate data.
  Do not delete the certbot directories casually: doing so can trigger CA
  issuance rate limits.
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
# keep user services and the Podman API alive without a login session
loginctl enable-linger "$USER"
systemctl --user enable --now podman.socket
```

Configure and run:

```sh
podman compose up -d
```

The nginx container is rootless but publishes the public ports directly. Check
the host setting before starting:

```sh
sysctl net.ipv4.ip_unprivileged_port_start
# If it is not 0, configure it once as root:
sudo sysctl -w net.ipv4.ip_unprivileged_port_start=0
echo 'net.ipv4.ip_unprivileged_port_start = 0' | \
  sudo tee /etc/sysctl.d/99-nginz-rootless.conf
sudo sysctl --system
```

Point DNS at the host and open ports 80 and 443 in its firewall. Custom
`nginz.port` values also need an explicit port entry in `compose.yml` or a
`PublishPort=` line in the Quadlet unit. Do not use host network mode:
upstream names such as `api:8080` rely on `nginz-net` and Podman's aardvark
DNS.

For wildcard certificates, build with the matching DNS plugin, for example:

```sh
NGINZ_CERTBOT_DNS_PLUGIN=certbot-dns-cloudflare make up
```

Plain `podman compose up -d` rebuilds the admin console on every run: Compose
recreates the one-shot `web-build` container, which compiles the UI into the
`nginz-web` volume. The control plane serves the new files from that volume
without a restart. Use `podman compose up -d --build` only when the Rust or
nginx sources change — that additionally rebuilds the two images.

(or `podman-compose up -d` on installs where `podman compose` is not wired up).
Tear down with `podman compose down`; volumes are kept.

After start, the admin console is at <http://127.0.0.1:8090> and, when
addresses are configured in **Settings**, through the standalone nginz edge.
Enable console TLS and choose its certificate slug in **Settings** before
exposing it publicly.

### Addresses, ports and the admin console

The **Settings → Deployment addresses** field accepts a comma-separated list
of the names and/or IPs this deployment answers to. It does two things:

1. nginx serves the password-protected admin console (and its API) on those
   names, so the console is reachable without a second port.
2. Container routes whose `nginz.host` label falls outside the list are
   rejected with a `host_not_allowed` issue instead of being rendered. The
   port is selected by each route's `nginz.port` label.

Examples:

```text
*.example.com                 # wildcard domain only
203.0.113.10                  # IP only
*.example.com,203.0.113.10    # both
(empty)                       # no filter, console on :8090 only
```

A wildcard matches subdomains only: `*.example.com` covers `app.example.com`
but not `example.com`. nginx allows one server block per `(port, name)`, so a
route on `10.0.0.7:37002` does not conflict with the console on the normal
HTTP port. When a route already uses a console name and port, the console's
`/` location is merged into that route's server block. If that route already
serves `/`, the console cannot share the pair and is skipped with a
`console_host_conflict` issue; the direct listener still works. An exact
console name coexists with a route wildcard (and vice versa), because nginx
prefers the exact name and keeps both blocks. TLS for public traffic is
terminated by nginz-nginx itself.

The admin password is not configured in a deployment file. On the first visit
the console shows a setup screen where you choose a username and password. nginz stores
only a bcrypt hash at `/config/auth/admin.json` on the shared config volume;
the plaintext password is never written to disk. Later visits use an in-app
login form backed by an `HttpOnly` cookie session. Only `/api/health` stays
public so the container health check does not need credentials; the static
SPA is public so the setup/login screen can load.

The first visitor claims the console, so do the initial setup from a trusted
network. Enable standalone console TLS before submitting credentials publicly
(or reach the loopback listener through an SSH tunnel). To reset a forgotten password, delete `/config/auth/admin.json` in
the control container and restart it; the setup screen returns. Sessions are
in-memory and are revoked on restart.

### Templates

There is no global active template. Templates are **per-route**: the
**Routes** page has a **Configuration** dropdown on every row that picks which
saved template that route uses (or leaves it on `default`). The **Templates**
page lists all saved templates with their editor type and how many routes use
them; the pencil icon opens the editor, **Create new** starts a template, and
the trash icon deletes an unused, non-default template.

The editor has a toggle between **Raw nginx config** and **GUI config maker**:

- **Raw nginx config** writes Minijinja route directives rendered inside that
  route's named `location` block. Whole-config directives (`server`, `location`,
  `http`, `upstream`, `events`) are rejected.
- **GUI config maker** edits a structured `RouteTemplateSpec` — target
  (discovered upstream, fixed URL, static root, return, redirect), custom
  upstream servers and balancing algorithm, proxy headers and timeouts,
  caching (`nginz_cache`), rate limits (`nginz_per_ip`), allow/deny and auth
  rules, CORS, extra headers and rewrites. The backend compiles it into
  validated `body` plus optional `upstream_body`; the editor shows the compiled
  result live.

Switching modes carries the compiled config into raw mode; raw edits that are
not represented in the structured fields are replaced when saving from the GUI
maker. Saving in raw mode clears a generated custom upstream block. Unsaved
edits are guarded on mode switch and navigation.

Templates are saved at `/config/templates/<id>.json`
(`{ "name", "body", "upstream_body", "source", "spec" }`) and route assignments
at `/config/route-templates.json` (`{ "<route_id>": "<template_id>" }`), both on
the shared config volume. On first start, the compiled-in
`templates/route_default.conf.j2` is seeded as the `default` template;
`default` and any template assigned to a route cannot be deleted. Templates are
validated in two stages: the control plane compiles/checks them before saving
and `nginx -t` in the nginx container validates the rendered result before
reload. An invalid template never replaces the running config.

Raw template variables are per-route: `id`, `container`, `host`, `port`,
`upstream_port`, `path`, `tls`, `cert`, `upstream`, `upstream_name`, `key`, plus
`regex_escape()` and `host_pattern()`. Undefined variables abort rendering.
Because a raw template can emit any route directive, template management is
admin-only configuration authority.

### As systemd units (Quadlet)

```sh
cp deploy/quadlet/* ~/.config/containers/systemd/
systemctl --user daemon-reload
systemctl --user start nginz-nginx nginz-control
journalctl --user -u nginz-control -f
```

The unit files encode the same deployment defaults as the Compose service:
`RemapUsers=keep-id` with `RemapUid/RemapGid=10001`, `:z` volume labels for
SELinux, the user's Podman socket, and loopback-only publishing for the console.
Configure addresses, console TLS and ACME from the admin console after the
units start. `nginz.network` creates `nginz-net` if it does not exist.

If you run Podman *inside* a container or on a system without SELinux
relabelling, drop the `,z` / `:z` suffixes.

`RemapUid`/`RemapGid` require Podman 4.5 or newer (and a matching Quadlet).
Compose expresses the same mapping with
`userns_mode: "keep-id:uid=10001,gid=10001"`.

### How requests reach a container

nginz-nginx listens directly on each route's public port and dispatches using
the actual `$server_port`, `$host`, and request URI. It then proxies to
`http://<container-name>:<nginz.upstream_port>`, never to an IP. If
`nginz.upstream_port` is omitted, it equals `nginz.port`.
Name resolution comes from Podman's aardvark-dns, which only works on a
user-defined network — that is why everything shares `nginz-net` rather
than using the default bridge or host networking. Discovery (and stats)
only considers running containers attached to `nginz-net`.

## Configuration

Operator settings are stored on the shared config volume and edited from the
admin console:

| Setting | Default | Meaning |
| ------- | ------- | ------- |
| Deployment addresses | empty | Names/IPs for the console vhost and route allow-list |
| Console TLS | off | Serve the console over HTTPS when its certificate is ready |
| Console certificate | empty | Certificate slug used by the console vhost |
| ACME account email | empty | Email passed to certbot |
| ACME staging CA | off | Use the ACME staging CA while testing |
| Renewal interval | 30 days | Renew certificates this many days before expiry |
| DNS provider | empty | Provider suffix for DNS-01, such as `cloudflare` |
| DNS credentials | not configured | Provider credentials, stored as `/config/acme/dns-credentials.ini` |

`NGINZ_SOURCE=auto` and `NGINZ_SOURCE=podman` both require a working Podman
socket and `nginz-net`; if unavailable, the control plane fails loudly instead
of silently serving demo data. `NGINZ_SOURCE=static` is an explicit dev/demo
mode that serves a fixed dataset and does not wait for the nginx agent, so it
works without Podman or nginx.

The deployment publishes fixed public ports `80` and `443` and keeps the
direct admin fallback on `127.0.0.1:8090`. The Podman socket, internal service
URLs and config paths are deployment plumbing rather than operator settings.
For wildcard certificates, pass the matching `NGINZ_CERTBOT_DNS_PLUGIN`
build argument (for example `certbot-dns-cloudflare`) when building the nginx
image. The selected provider must match that preinstalled plugin.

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

Not in v1: per-route traffic breakdown (needs access-log parsing),
middlewares, multi-instance HA, a manual route editor, Kubernetes.

## Repository layout

```
crates/nginz-domain     pure rules: labels → validated routes
crates/nginz-podman     ContainerSource: Podman socket + static fixture
crates/nginz-nginx      template rendering + saved templates, inbox/status protocol
crates/nginz-stats      stub_status parsing, sample ring buffer
crates/nginz-api        DTOs, app state, axum router, SSE + admin auth
crates/nginz-app        binary: config, reconcile + stats loops, serve
templates/              compiled-in default per-route template (seeded on first start)
nginx/                  nginx image: nginx.conf, entrypoint, reload + certbot agents
control/                control-plane image (Rust + built React app)
web/                    React admin console (Vite + TS + TanStack Query)
deploy/                 run/stop scripts and rootless Quadlet units
compose.yml             two services, one network, one volume
```

## License

MIT.
