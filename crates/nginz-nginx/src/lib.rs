//! The nginx side of the Model: compile validated routes into a self-contained
//! configuration using per-route templates, hand it to the nginx container's
//! agent, and read back the apply result.
//!
//! Contract with the agent (see `nginx/agent.sh`):
//!   - Rust writes `inbox/candidate.conf` atomically (tmp + rename).
//!   - The agent validates, swaps into `active/nginz.conf`, reloads, then
//!     writes `status/result.txt` whose first line is `OK <sha256>` or
//!     `FAIL <sha256>`, with any nginx error on the following lines.
//!   - Rust only ever *reads* `active/` and `status/`.

pub mod acme;
pub mod spec;
pub mod templates;

use minijinja::value::Serde;
use minijinja::{Environment, UndefinedBehavior};
use nginz_domain::{group_routes, ConsoleTarget, Route};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Compiled from `templates/route_default.conf.j2` at build time so the control
/// binary is self-contained, and used as the seed for the default saved template.
pub const DEFAULT_ROUTE_TEMPLATE: &str = include_str!("../../../templates/route_default.conf.j2");

/// The admin console, served by nginx on the deployment's addresses. This is
/// not a label-derived route: it is deployment configuration, so it never
/// appears in the routes list the UI shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsoleVhost {
    /// Names that get their own console server block.
    pub names: Vec<String>,
    /// Public port the console listens on (80, or 443 when `tls` is true).
    pub port: u16,
    /// Host:port pairs whose server block already exists (a route on the same
    /// name and port); the console's `/` location is added there instead.
    pub merged: Vec<ConsoleTarget>,
    pub tls: bool,
    pub cert: Option<String>,
    pub upstream: String,
}

/// Paths nginx uses for one certificate slug. Rejects path traversal.
pub fn cert_paths(slug: &str) -> Result<(String, String), RenderError> {
    cert_paths_at(Path::new("/config"), slug)
}

/// Paths nginx uses for one certificate slug under a configured volume root.
pub fn cert_paths_at(config_dir: &Path, slug: &str) -> Result<(String, String), RenderError> {
    nginz_domain::validate_slug(slug)
        .map_err(|error| RenderError::Invalid(format!("certificate '{slug}': {error}")))?;
    let live = config_dir.join("letsencrypt").join("live").join(slug);
    Ok((
        format!("{}/fullchain.pem", live.display()),
        format!("{}/privkey.pem", live.display()),
    ))
}

/// Has certbot issued a usable certificate for this slug?
pub fn cert_ready(config_dir: &Path, slug: &str) -> bool {
    if nginz_domain::validate_slug(slug).is_err() {
        return false;
    }
    let live = config_dir.join("letsencrypt").join("live").join(slug);
    live.join("fullchain.pem").is_file() && live.join("privkey.pem").is_file()
}

#[derive(Debug, thiserror::Error)]
pub enum RenderError {
    #[error("template: {0}")]
    Template(#[from] minijinja::Error),
    #[error("{0}")]
    Invalid(String),
}

/// Deterministic identity for a rendered config. Used to skip redundant
/// reloads and to match the agent's result back to the submission.
pub fn sha256_hex(input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn regex_escape(value: &str) -> String {
    value
        .chars()
        .flat_map(|ch| {
            if matches!(
                ch,
                '\\' | '^' | '$' | '.' | '*' | '+' | '?' | '(' | ')' | '[' | ']' | '{' | '}' | '|'
            ) {
                vec!['\\', ch]
            } else {
                vec![ch]
            }
        })
        .collect()
}

fn host_pattern(host: &str) -> String {
    host.strip_prefix("*.")
        .map(|suffix| format!(r"[^|]+\.{}", regex_escape(suffix)))
        .unwrap_or_else(|| regex_escape(host))
}

/// Context passed to one per-route template. `body` renders inside that route's
/// named `location @<key>` block; `upstream_body` (when present) renders inside
/// that route's `upstream <upstream_name> {}` block.
#[derive(Debug, Clone, serde::Serialize)]
pub struct RouteTemplateCtx<'a> {
    pub id: &'a str,
    pub container: &'a str,
    pub host: &'a str,
    pub port: u16,
    pub upstream_port: u16,
    pub path: &'a str,
    pub tls: bool,
    pub cert: Option<&'a str>,
    pub upstream: &'a str,
    pub upstream_name: &'a str,
    pub key: &'a str,
}

fn route_environment(body: &str) -> Result<Environment<'_>, RenderError> {
    let mut env = Environment::new();
    env.set_undefined_behavior(UndefinedBehavior::Strict);
    env.add_template("route", body)?;
    env.add_function("regex_escape", regex_escape);
    env.add_function("host_pattern", host_pattern);
    Ok(env)
}

fn render_fragment(
    body: &str,
    ctx: &RouteTemplateCtx<'_>,
    upstream_context: bool,
) -> Result<String, RenderError> {
    let env = route_environment(body)?;
    let rendered = env
        .get_template("route")?
        .render(Serde(ctx))?
        .trim()
        .to_string();
    // A route template is a fragment, never a whole nginx config. Reject
    // block-level directives that would break the compiled-in skeleton.
    // `server` is a legitimate directive inside an `upstream {}` block.
    let forbidden: &[&str] = if upstream_context {
        &["http", "events", "location", "upstream", "map"]
    } else {
        &["server", "http", "events", "location", "upstream", "map"]
    };
    for line in rendered.lines() {
        let trimmed = line.trim_start();
        if forbidden.iter().any(|keyword| {
            trimmed
                .strip_prefix(keyword)
                .is_some_and(|rest| rest.starts_with(char::is_whitespace) || rest.starts_with('{'))
        }) {
            return Err(RenderError::Invalid(format!(
                "route templates may only emit directives (found '{trimmed}')"
            )));
        }
    }
    Ok(rendered)
}

fn sample_ctx() -> RouteTemplateCtx<'static> {
    RouteTemplateCtx {
        id: "sample",
        container: "sample",
        host: "sample.example.com",
        port: 80,
        upstream_port: 8080,
        path: "/",
        tls: false,
        cert: None,
        upstream: "sample:8080",
        upstream_name: "nginz_route_0",
        key: "nginz_route_0",
    }
}

/// Dry-run a route template against a representative sample context so syntax
/// errors and typo'd variables are caught before the template is saved.
pub fn validate_route_template(body: &str) -> Result<(), RenderError> {
    render_fragment(body, &sample_ctx(), false)?;
    Ok(())
}

/// Dry-run an `upstream {}` body fragment.
pub fn validate_upstream_template(body: &str) -> Result<(), RenderError> {
    render_fragment(body, &sample_ctx(), true)?;
    Ok(())
}

#[derive(Debug, Clone)]
enum EntryOrigin {
    Route(Route, String),
    Console,
}

#[derive(Debug, Clone)]
struct RawEntry {
    /// `(port, host)` of the `server {}` block this entry belongs to.
    server_key: (u16, String),
    pattern: String,
    suffix: &'static str,
    upstream: String,
    origin: EntryOrigin,
}

#[derive(Debug, Clone)]
struct RenderedEntry {
    key: String,
    server_key: (u16, String),
    pattern: String,
    suffix: &'static str,
    upstream: String,
    upstream_body: Option<String>,
    body: String,
}

fn console_entry(port: u16, host: &str, upstream: &str) -> RawEntry {
    RawEntry {
        server_key: (port, host.to_string()),
        pattern: format!("{}\\|{}\\|", port, host_pattern(host)),
        suffix: "",
        upstream: upstream.to_string(),
        origin: EntryOrigin::Console,
    }
}

fn build_entries(
    routes: &[Route],
    console: Option<&ConsoleVhost>,
    assignments: &HashMap<String, String>,
) -> Vec<RawEntry> {
    let mut entries = Vec::new();
    let mut claimed: std::collections::BTreeSet<(u16, String, String)> =
        std::collections::BTreeSet::new();

    for host in group_routes(routes) {
        for location in &host.locations {
            let suffix = if location.path == "/" {
                ""
            } else {
                "(?:/|\\?|$)"
            };
            let origin = match routes.iter().find(|route| {
                route.container == location.container
                    && route.host == host.host
                    && route.path == location.path
            }) {
                Some(route) => {
                    let template_id = assignments
                        .get(&route.id)
                        .cloned()
                        .unwrap_or_else(|| templates::DEFAULT_ID.to_string());
                    EntryOrigin::Route(route.clone(), template_id)
                }
                None => EntryOrigin::Console,
            };
            entries.push(RawEntry {
                server_key: (host.port, host.host.clone()),
                pattern: format!(
                    "{}\\|{}\\|{}",
                    host.port,
                    host_pattern(&host.host),
                    regex_escape(&location.path)
                ),
                suffix,
                upstream: location.upstream.clone(),
                origin,
            });
            claimed.insert((host.port, host.host.clone(), location.path.clone()));
        }
    }

    if let Some(console) = console {
        for target in &console.merged {
            if claimed.insert((target.port, target.host.clone(), "/".to_string())) {
                entries.push(console_entry(target.port, &target.host, &console.upstream));
            }
        }
        for name in &console.names {
            entries.push(console_entry(console.port, name, &console.upstream));
        }
    }

    entries.sort_by(|a, b| {
        b.pattern
            .len()
            .cmp(&a.pattern.len())
            .then(a.pattern.cmp(&b.pattern))
    });
    entries
}

/// TLS settings per `(port, host)` server block, derived from route labels and
/// the console vhost. A cert is only rendered once certbot has issued it.
fn server_tls(
    routes: &[Route],
    console: Option<&ConsoleVhost>,
) -> std::collections::BTreeMap<(u16, String), (bool, Option<String>)> {
    let mut map = std::collections::BTreeMap::new();
    for host in group_routes(routes) {
        let entry = map
            .entry((host.port, host.host.clone()))
            .or_insert((false, None));
        if host.tls {
            entry.0 = true;
            if entry.1.is_none() {
                entry.1 = host.cert.clone();
            }
        }
    }
    if let Some(console) = console {
        for target in &console.merged {
            let entry = map
                .entry((target.port, target.host.clone()))
                .or_insert((false, None));
            if console.tls {
                entry.0 = true;
                entry.1 = entry.1.clone().or_else(|| console.cert.clone());
            }
        }
        for name in &console.names {
            map.insert(
                (console.port, name.clone()),
                (console.tls, console.cert.clone()),
            );
        }
    }
    map
}

/// Everything the renderer needs beyond the discovered routes.
pub struct RenderOptions<'a> {
    pub assignments: &'a HashMap<String, String>,
    /// Returns `(directives, upstream_body)` for a template id.
    pub lookup: &'a dyn Fn(&str) -> Result<(String, Option<String>), String>,
    pub console: Option<&'a ConsoleVhost>,
    /// Plain HTTP listener port (always gets a fallback server for ACME HTTP-01).
    pub http_port: u16,
    /// Shared config volume root as seen by nginx.
    pub config_dir: &'a Path,
    /// Returns true when a certificate slug is ready for TLS rendering.
    pub cert_ready: &'a dyn Fn(&str) -> bool,
    /// Fallback TLS cert/key used to complete HTTPS handshakes when a real cert
    /// is not ready, so requests can be redirected to HTTP instead of resetting.
    pub fallback_tls: Option<(&'a str, &'a str)>,
}

/// Render the complete nginx configuration from discovered routes, their
/// per-route template assignments, the console vhost and certificate
/// readiness. This container is the public edge: every `(port, host)` gets its
/// own `server {}` block, and dispatch uses `$server_port`, never a
/// client-supplied forwarded header.
pub fn render_routes(routes: &[Route], options: &RenderOptions<'_>) -> Result<String, RenderError> {
    let entries = build_entries(routes, options.console, options.assignments);
    let tls_by_server = server_tls(routes, options.console);
    let mut rendered = Vec::with_capacity(entries.len());
    let mut servers: std::collections::BTreeSet<(u16, String)> = std::collections::BTreeSet::new();

    for (index, entry) in entries.iter().enumerate() {
        let key = format!("nginz_route_{index}");
        let (body, upstream_body) = match &entry.origin {
            EntryOrigin::Route(route, template_id) => {
                let (body, upstream_body) = (options.lookup)(template_id).map_err(|error| {
                    RenderError::Invalid(format!(
                        "route '{}': template '{}': {error}",
                        route.id, template_id
                    ))
                })?;
                let ctx = RouteTemplateCtx {
                    id: &route.id,
                    container: &route.container,
                    host: &route.host,
                    port: route.port,
                    upstream_port: route.upstream_port,
                    path: &route.path,
                    tls: route.tls,
                    cert: route.cert.as_deref(),
                    upstream: &route.upstream,
                    upstream_name: &key,
                    key: &key,
                };
                let rendered = render_fragment(&body, &ctx, false).map_err(|error| {
                    RenderError::Invalid(format!(
                        "route '{}' template '{}': {error}",
                        route.id, template_id
                    ))
                })?;
                let rendered_upstream = match &upstream_body {
                    Some(raw) => Some(render_fragment(raw, &ctx, true).map_err(|error| {
                        RenderError::Invalid(format!(
                            "route '{}' upstream template '{}': {error}",
                            route.id, template_id
                        ))
                    })?),
                    None => None,
                };
                (rendered, rendered_upstream)
            }
            EntryOrigin::Console => {
                let (tls, cert) = tls_by_server
                    .get(&entry.server_key)
                    .cloned()
                    .unwrap_or((false, None));
                let ctx = RouteTemplateCtx {
                    id: "console",
                    container: "nginz-control",
                    host: &entry.server_key.1,
                    port: entry.server_key.0,
                    upstream_port: 8090,
                    path: "/",
                    tls,
                    cert: cert.as_deref(),
                    upstream: &entry.upstream,
                    upstream_name: &key,
                    key: &key,
                };
                (render_fragment(DEFAULT_ROUTE_TEMPLATE, &ctx, false)?, None)
            }
        };
        servers.insert(entry.server_key.clone());
        rendered.push(RenderedEntry {
            key,
            server_key: entry.server_key.clone(),
            pattern: entry.pattern.clone(),
            suffix: entry.suffix,
            upstream: entry.upstream.clone(),
            upstream_body,
            body,
        });
    }

    let mut out = String::new();
    out.push_str("# nginz generated configuration - do not edit by hand\n");
    out.push_str(&format!(
        "# routes: {} in {} virtual host(s)\n",
        routes.len(),
        group_routes(routes).len()
    ));
    if let Some(console) = options.console {
        if !console.names.is_empty() {
            out.push_str("# admin console vhost: yes\n");
        }
        if !console.merged.is_empty() {
            out.push_str(&format!(
                "# admin console merged into: {}\n",
                console
                    .merged
                    .iter()
                    .map(|target| format!("{}:{}", target.host, target.port))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
    }
    // Shared http-level zones used by the GUI config maker. Declared once so
    // `limit_req zone=nginz_per_ip` and `proxy_cache nginz_cache` work on any
    // route without requiring custom nginx.conf edits.
    out.push_str("limit_req_zone $binary_remote_addr zone=nginz_per_ip:10m rate=10r/s;\n");
    out.push_str("proxy_cache_path /tmp/nginz_cache levels=1:2 keys_zone=nginz_cache:10m max_size=100m inactive=10m use_temp_path=off;\n\n");

    // `$server_port` is the listener that accepted the request, so routes on
    // the same host at different public ports stay distinct. No client header
    // can influence routing.
    out.push_str("map \"$server_port|$host|$request_uri\" $nginz_route {\n");
    out.push_str("    default \"nginz_not_found\";\n");
    for entry in &rendered {
        out.push_str(&format!(
            "    ~^{}{} {};\n",
            entry.pattern, entry.suffix, entry.key
        ));
    }
    out.push_str("}\n\n");

    for entry in &rendered {
        out.push_str(&format!("upstream {} {{\n", entry.key));
        match &entry.upstream_body {
            Some(upstream) => {
                for line in upstream.lines() {
                    if !line.trim().is_empty() {
                        out.push_str("    ");
                        out.push_str(line.trim_start());
                        out.push('\n');
                    }
                }
            }
            None => out.push_str(&format!("    server {};\n", entry.upstream)),
        }
        out.push_str("}\n\n");
    }

    // One fallback server per published port: serves ACME HTTP-01 challenges
    // and returns 404 for unknown hosts/paths. If a real TLS certificate is
    // ready on a port, the fallback must also be TLS. If TLS is expected but no
    // real cert is ready, use a self-signed fallback cert so HTTPS clients can be
    // redirected to HTTP instead of getting a connection reset.
    let mut ports: std::collections::BTreeSet<u16> =
        servers.iter().map(|(port, _)| *port).collect();
    ports.insert(options.http_port);
    // Always listen on 443 when a fallback cert exists so https:// requests get
    // a redirect to HTTP instead of a connection reset when no real TLS is ready.
    if options.fallback_tls.is_some() {
        ports.insert(443);
    }
    for port in ports {
        let real_fallback_cert = servers
            .iter()
            .filter(|(server_port, _)| *server_port == port)
            .filter_map(|server_key| tls_by_server.get(server_key))
            .find_map(|(wants_tls, cert)| {
                wants_tls
                    .then(|| cert.as_deref())
                    .flatten()
                    .filter(|slug| (options.cert_ready)(slug))
            });
        let port_wants_tls = servers
            .iter()
            .filter(|(server_port, _)| *server_port == port)
            .any(|server_key| {
                tls_by_server
                    .get(server_key)
                    .is_some_and(|(wants, _)| *wants)
            });
        let fallback_tls = if real_fallback_cert.is_none() && (port_wants_tls || port == 443) {
            options.fallback_tls
        } else {
            None
        };
        out.push_str("server {\n");
        if real_fallback_cert.is_some() || fallback_tls.is_some() {
            out.push_str(&format!("    listen {port} ssl default_server;\n"));
        } else {
            out.push_str(&format!("    listen {port} default_server;\n"));
        }
        out.push_str("    server_name _;\n");
        if let Some(cert) = real_fallback_cert {
            let (fullchain, privkey) = cert_paths_at(options.config_dir, cert)?;
            out.push_str(&format!("    ssl_certificate {fullchain};\n"));
            out.push_str(&format!("    ssl_certificate_key {privkey};\n"));
        } else if let Some((fullchain, privkey)) = fallback_tls {
            out.push_str(&format!("    ssl_certificate {fullchain};\n"));
            out.push_str(&format!("    ssl_certificate_key {privkey};\n"));
        }
        out.push_str("    location ^~ /.well-known/acme-challenge/ {\n");
        out.push_str("        root /config/acme/www;\n");
        out.push_str("    }\n");
        out.push_str("    location / {\n");
        if fallback_tls.is_some() {
            if options.http_port == 80 {
                out.push_str("        return 302 http://$host$request_uri;\n");
            } else {
                out.push_str(&format!(
                    "        return 302 http://$host:{}$request_uri;\n",
                    options.http_port
                ));
            }
        } else {
            out.push_str("        return 404;\n");
        }
        out.push_str("    }\n");
        out.push_str("}\n\n");
    }

    // Every route's directives run in a real named `location`, not inside an
    // `if` block: nginx only allows a small subset of directives in `if in
    // location` (proxy_http_version, timeouts, allow/deny, add_header, etc.
    // are all rejected there). `try_files` expands `@$nginz_route` to dispatch
    // to the selected named location without any `if`.
    for (port, host) in &servers {
        let (wants_tls, cert) = tls_by_server
            .get(&(*port, host.clone()))
            .cloned()
            .unwrap_or((false, None));
        let ready_cert = cert.as_deref().filter(|slug| (options.cert_ready)(slug));
        let tls = wants_tls && ready_cert.is_some();
        let pending_tls = wants_tls && !tls && options.fallback_tls.is_some();

        out.push_str("server {\n");
        if tls || pending_tls {
            out.push_str(&format!("    listen {port} ssl;\n"));
        } else {
            out.push_str(&format!("    listen {port};\n"));
        }
        out.push_str(&format!("    server_name {host};\n"));
        if tls {
            let cert = ready_cert.unwrap_or_default();
            let (fullchain, privkey) = cert_paths_at(options.config_dir, cert)?;
            out.push_str(&format!("    ssl_certificate {fullchain};\n"));
            out.push_str(&format!("    ssl_certificate_key {privkey};\n"));
        } else if pending_tls {
            let (fullchain, privkey) = options.fallback_tls.unwrap();
            out.push_str(&format!("    ssl_certificate {fullchain};\n"));
            out.push_str(&format!("    ssl_certificate_key {privkey};\n"));
        }
        out.push_str("    location ^~ /.well-known/acme-challenge/ {\n");
        out.push_str("        root /config/acme/www;\n");
        out.push_str("    }\n\n");
        out.push_str("    location / {\n");
        if pending_tls {
            if options.http_port == 80 {
                out.push_str("        return 302 http://$host$request_uri;\n");
            } else {
                out.push_str(&format!(
                    "        return 302 http://$host:{}$request_uri;\n",
                    options.http_port
                ));
            }
        } else {
            out.push_str("        try_files /dev/null/nginz-route @$nginz_route;\n");
        }
        out.push_str("    }\n");
        if !pending_tls {
            out.push_str("\n    location @nginz_not_found {\n");
            out.push_str("        return 404;\n");
            out.push_str("    }\n");
            for entry in rendered
                .iter()
                .filter(|entry| entry.server_key == (*port, host.clone()))
            {
                out.push_str(&format!("\n    location @{} {{\n", entry.key));
                for line in entry.body.lines() {
                    out.push_str("        ");
                    out.push_str(line.trim_start());
                    out.push('\n');
                }
                out.push_str("    }\n");
            }
        }
        out.push_str("}\n\n");
    }
    Ok(out)
}

/// Render with only the built-in default per-route template. Useful for tests
/// and callers that have no assignments or saved templates.
pub fn render(routes: &[Route], console: Option<&ConsoleVhost>) -> Result<String, RenderError> {
    render_routes(
        routes,
        &RenderOptions {
            assignments: &HashMap::new(),
            lookup: &|_| Ok((DEFAULT_ROUTE_TEMPLATE.to_string(), None)),
            console,
            http_port: 80,
            config_dir: Path::new("/config"),
            cert_ready: &|_| false,
            fallback_tls: None,
        },
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApplyStatus {
    pub ok: bool,
    pub hash: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Applier {
    dir: PathBuf,
}

impl Applier {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn inbox(&self) -> PathBuf {
        self.dir.join("inbox")
    }
    fn active(&self) -> PathBuf {
        self.dir.join("active").join("nginz.conf")
    }
    fn status(&self) -> PathBuf {
        self.dir.join("status").join("result.txt")
    }
    fn tmp_dir(&self) -> PathBuf {
        self.dir.join(".tmp")
    }

    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        fs::create_dir_all(self.inbox())?;
        fs::create_dir_all(self.dir.join("active"))?;
        fs::create_dir_all(self.dir.join("status"))?;
        fs::create_dir_all(self.tmp_dir())?;
        Ok(())
    }

    /// Atomically publish a candidate for the agent. Returns the content hash.
    pub fn submit(&self, content: &str) -> std::io::Result<String> {
        let hash = sha256_hex(content);
        fs::create_dir_all(self.inbox())?;
        fs::create_dir_all(self.tmp_dir())?;
        let tmp = self
            .tmp_dir()
            .join(format!("candidate.conf.tmp.{}", std::process::id()));
        {
            let mut file = fs::File::create(&tmp)?;
            file.write_all(content.as_bytes())?;
            file.sync_all()?;
        }
        fs::rename(&tmp, self.inbox().join("candidate.conf"))?;
        Ok(hash)
    }

    /// Development shortcut: with no nginx container to run the agent (for
    /// example `NGINZ_SOURCE=static`), install the candidate directly into
    /// `active/` so the console has a configuration to display.
    pub fn install_direct(&self, content: &str) -> std::io::Result<()> {
        fs::create_dir_all(self.dir.join("active"))?;
        fs::create_dir_all(self.tmp_dir())?;
        let tmp = self
            .tmp_dir()
            .join(format!("active.conf.tmp.{}", std::process::id()));
        {
            let mut file = fs::File::create(&tmp)?;
            file.write_all(content.as_bytes())?;
            file.sync_all()?;
        }
        fs::rename(&tmp, self.active())
    }

    /// Read the agent's result. `None` when the agent has not reported yet.
    pub fn read_status(&self) -> Option<ApplyStatus> {
        let raw = fs::read_to_string(self.status()).ok()?;
        let mut lines = raw.lines();
        let first = lines.next()?.trim();
        let (ok, hash) = if let Some(hash) = first.strip_prefix("OK ") {
            (true, hash.trim())
        } else {
            let hash = first.strip_prefix("FAIL ")?;
            (false, hash.trim())
        };
        let rest: Vec<&str> = lines.collect();
        let error = if rest.is_empty() {
            None
        } else {
            Some(rest.join("\n"))
        };
        Some(ApplyStatus {
            ok,
            hash: hash.to_string(),
            error,
        })
    }

    /// The configuration nginx is currently running (for the read-only UI).
    pub fn read_active(&self) -> Option<String> {
        fs::read_to_string(self.active()).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn route() -> Route {
        Route {
            id: "api".into(),
            container: "api".into(),
            host: "api.example.com".into(),
            port: 80,
            upstream_port: 8080,
            path: "/".into(),
            tls: false,
            cert: None,
            upstream: "api:8080".into(),
        }
    }

    #[test]
    fn renders_server_block() {
        let config = render(&[route()], None).unwrap();
        assert!(config.contains("listen 80 default_server;"));
        assert!(config.contains("listen 80;\n    server_name api.example.com;"));
        assert!(config.contains(r"80\|api\.example\.com\|/"));
        assert!(config.contains("server api:8080;"));
        assert!(config.contains("proxy_pass http://nginz_route_0;"));
    }

    #[test]
    fn custom_public_port_is_in_dispatch_map() {
        let mut custom = route();
        custom.host = "10.0.0.7".into();
        custom.port = 37002;
        let config = render(&[custom], None).unwrap();
        assert!(config.contains("listen 80 default_server;"));
        assert!(config.contains("listen 37002;\n    server_name 10.0.0.7;"));
        assert!(config.contains(r"37002\|10\.0\.0\.7\|/"));
        assert!(config.contains("server api:8080;"));
    }

    #[test]
    fn tls_route_uses_fallback_cert_and_redirects_until_real_cert_is_ready() {
        let mut r = route();
        r.tls = true;
        r.port = 443;
        r.cert = Some("wildcard".into());
        let config = render_routes(
            &[r.clone()],
            &RenderOptions {
                assignments: &HashMap::new(),
                lookup: &|_| Ok((DEFAULT_ROUTE_TEMPLATE.to_string(), None)),
                console: None,
                http_port: 80,
                config_dir: Path::new("/config"),
                cert_ready: &|_| false,
                fallback_tls: Some((
                    "/config/ssl/fallback/fullchain.pem",
                    "/config/ssl/fallback/privkey.pem",
                )),
            },
        )
        .unwrap();
        assert!(config.contains(r"443\|api\.example\.com\|/"));
        assert!(config.contains("listen 443 ssl;\n    server_name api.example.com;"));
        assert!(config.contains("ssl_certificate /config/ssl/fallback/fullchain.pem;"));
        assert!(config.contains("ssl_certificate_key /config/ssl/fallback/privkey.pem;"));
        assert!(config.contains("return 302 http://$host$request_uri;"));
        assert!(!config.contains("proxy_pass http://nginz_route_0;"));
        assert!(!config.contains("listen 443;\n    server_name api.example.com;"));

        let ready = render_routes(
            &[r],
            &RenderOptions {
                assignments: &HashMap::new(),
                lookup: &|_| Ok((DEFAULT_ROUTE_TEMPLATE.to_string(), None)),
                console: None,
                http_port: 80,
                config_dir: Path::new("/config"),
                cert_ready: &|slug| slug == "wildcard",
                fallback_tls: Some((
                    "/config/ssl/fallback/fullchain.pem",
                    "/config/ssl/fallback/privkey.pem",
                )),
            },
        )
        .unwrap();
        assert!(ready.contains("listen 443 ssl;\n    server_name api.example.com;"));
        assert!(ready.contains("ssl_certificate /config/letsencrypt/live/wildcard/fullchain.pem;"));
        assert!(
            ready.contains("ssl_certificate_key /config/letsencrypt/live/wildcard/privkey.pem;")
        );
        assert!(!ready.contains("ssl_certificate /config/ssl/fallback/fullchain.pem;"));
        assert!(!ready.contains("return 302 http://$host$request_uri;"));
        assert!(ready.contains("proxy_pass http://nginz_route_0;"));
    }

    #[test]
    fn pending_https_fallback_server_redirects_unknown_hosts() {
        let mut r = route();
        r.tls = true;
        r.port = 443;
        r.cert = Some("wildcard".into());
        let config = render_routes(
            &[r],
            &RenderOptions {
                assignments: &HashMap::new(),
                lookup: &|_| Ok((DEFAULT_ROUTE_TEMPLATE.to_string(), None)),
                console: None,
                http_port: 80,
                config_dir: Path::new("/config"),
                cert_ready: &|_| false,
                fallback_tls: Some((
                    "/config/ssl/fallback/fullchain.pem",
                    "/config/ssl/fallback/privkey.pem",
                )),
            },
        )
        .unwrap();
        assert!(config.contains("listen 443 ssl default_server;"));
        assert!(config.contains("ssl_certificate /config/ssl/fallback/fullchain.pem;"));
        assert!(config.contains("return 302 http://$host$request_uri;"));
    }

    #[test]
    fn same_host_paths_share_one_server_block() {
        let mut second = route();
        second.id = "api-admin".into();
        second.container = "api-admin".into();
        second.path = "/admin".into();
        second.upstream = "api-admin:8080".into();

        let config = render(&[route(), second], None).unwrap();
        assert_eq!(config.matches("server_name _;").count(), 1);
        assert_eq!(config.matches("server_name api.example.com;").count(), 1);
        assert!(config.contains(r"80\|api\.example\.com\|/admin"));
        assert!(config.contains("server api-admin:8080;"));
    }

    #[test]
    fn renders_console_vhost() {
        let console = ConsoleVhost {
            names: vec!["*.example.com".into(), "192.168.1.10".into()],
            port: 80,
            merged: vec![],
            tls: false,
            cert: None,
            upstream: "nginz-control:8090".into(),
        };
        let config = render(&[route()], Some(&console)).unwrap();
        assert!(config.contains(r"80\|[^|]+\.example\.com\|"));
        assert!(config.contains(r"80\|192\.168\.1\.10\|"));
        assert!(config.contains("server nginz-control:8090;"));
        assert!(config.contains("# admin console vhost: yes"));
    }

    #[test]
    fn console_vhost_can_terminate_tls() {
        let console = ConsoleVhost {
            names: vec!["nginz.example.com".into()],
            port: 443,
            merged: vec![],
            tls: true,
            cert: Some("wildcard".into()),
            upstream: "nginz-control:8090".into(),
        };
        let config = render_routes(
            &[],
            &RenderOptions {
                assignments: &HashMap::new(),
                lookup: &|_| Ok((DEFAULT_ROUTE_TEMPLATE.to_string(), None)),
                console: Some(&console),
                http_port: 80,
                config_dir: Path::new("/config"),
                cert_ready: &|slug| slug == "wildcard",
                fallback_tls: None,
            },
        )
        .unwrap();
        assert!(config.contains(r"443\|nginz\.example\.com\|"));
        assert!(config.contains("listen 443 ssl;\n    server_name nginz.example.com;"));
        assert!(config.contains("ssl_certificate /config/letsencrypt/live/wildcard/fullchain.pem;"));
        assert!(!config.contains("return 301 https://$host$request_uri;"));
    }

    #[test]
    fn console_is_merged_into_an_existing_host() {
        let mut api = route();
        api.path = "/v1".into();
        let console = ConsoleVhost {
            names: vec![],
            port: 80,
            merged: vec![ConsoleTarget {
                host: "api.example.com".into(),
                port: 80,
            }],
            tls: false,
            cert: None,
            upstream: "nginz-control:8090".into(),
        };
        let config = render(&[api], Some(&console)).unwrap();
        assert_eq!(config.matches("server_name _;").count(), 1);
        assert!(config.contains(r"80\|api\.example\.com\|/v1"));
        assert!(config.contains("server nginz-control:8090;"));
        assert!(config.contains("# admin console merged into: api.example.com"));
        assert!(!config.contains("# admin console vhost: yes"));
    }

    #[test]
    fn per_route_assignment_changes_only_that_route() {
        let mut second = route();
        second.id = "web".into();
        second.container = "web".into();
        second.host = "web.example.com".into();
        second.upstream = "web:3000".into();
        let mut assignments = HashMap::new();
        assignments.insert("api".to_string(), "custom".to_string());
        let config = render_routes(
            &[route(), second],
            &RenderOptions {
                assignments: &assignments,
                lookup: &|id| match id {
                    "custom" => Ok((
                        "proxy_pass http://{{ upstream_name }};\nproxy_read_timeout 120s;".into(),
                        Some("    server custom-backend:9000;\n".into()),
                    )),
                    _ => Ok((DEFAULT_ROUTE_TEMPLATE.to_string(), None)),
                },
                console: None,
                http_port: 80,
                config_dir: Path::new("/config"),
                cert_ready: &|_| false,
                fallback_tls: None,
            },
        )
        .unwrap();
        assert!(config.contains("proxy_read_timeout 120s;"));
        assert!(config.contains("server custom-backend:9000;"));
        assert_eq!(config.matches("proxy_read_timeout 60s;").count(), 1);
    }

    #[test]
    fn rejects_whole_config_directives_in_route_template() {
        assert!(validate_route_template("server { listen 80; }").is_err());
        assert!(validate_route_template("location / { return 200; }").is_err());
        assert!(validate_route_template("proxy_pass http://{{ upstream_name }};").is_ok());
        assert!(validate_route_template("proxy_pass http://{{ typo }};").is_err());
    }

    #[test]
    fn dispatch_uses_named_locations_not_if_blocks() {
        let config = render(&[route()], None).unwrap();
        assert!(
            config.contains("limit_req_zone $binary_remote_addr zone=nginz_per_ip:10m rate=10r/s;")
        );
        assert!(config.contains("proxy_cache_path /tmp/nginz_cache"));
        assert!(config.contains("map \"$server_port|$host|$request_uri\" $nginz_route {"));
        assert!(config.contains("    default \"nginz_not_found\";\n"));
        assert!(config.contains("        try_files /dev/null/nginz-route @$nginz_route;"));
        assert!(config.contains("    location @nginz_not_found {\n        return 404;\n    }"));
        assert!(config.contains("    location @nginz_route_0 {\n"));
        assert!(config.contains("        proxy_http_version 1.1;\n"));
        assert!(config.contains("location ^~ /.well-known/acme-challenge/"));
        assert!(config.contains("root /config/acme/www;"));
        assert!(!config.contains("if ($nginz_route"));
        assert!(!config.contains("$nginz_forwarded_port"));
        assert!(!config.contains("$forwarded_proto"));
    }

    #[test]
    fn same_host_on_different_ports_gets_separate_servers() {
        let mut second = route();
        second.port = 37002;
        second.path = "/other".into();
        second.upstream = "other:9000".into();
        let config = render(&[route(), second], None).unwrap();
        assert_eq!(config.matches("server_name api.example.com;").count(), 2);
        assert!(config.contains("listen 80;\n    server_name api.example.com;"));
        assert!(config.contains("listen 37002;\n    server_name api.example.com;"));
    }

    #[test]
    fn gui_spec_directives_render_in_location_context() {
        use crate::spec::{compile_route_spec, RouteTemplateSpec};
        let mut spec = RouteTemplateSpec::default();
        spec.limit_req_zone = Some("nginz_per_ip".into());
        spec.limit_req_burst = Some(10);
        spec.proxy_cache = Some("nginz_cache".into());
        spec.proxy_cache_valid = Some("10m".into());
        spec.allow.push("10.0.0.0/8".into());
        let (body, upstream_body) = compile_route_spec(&spec).unwrap();
        assert!(upstream_body.is_none());
        let config = render_routes(
            &[route()],
            &RenderOptions {
                assignments: &HashMap::new(),
                lookup: &|_| Ok((body.clone(), None)),
                console: None,
                http_port: 80,
                config_dir: Path::new("/config"),
                cert_ready: &|_| false,
                fallback_tls: None,
            },
        )
        .unwrap();
        let location = config
            .split("    location @nginz_route_0 {\n")
            .nth(1)
            .unwrap()
            .split("\n    }\n")
            .next()
            .unwrap();
        assert!(location.contains("allow 10.0.0.0/8;"));
        assert!(location.contains("deny all;"));
        assert!(location.contains("limit_req zone=nginz_per_ip burst=10 nodelay;"));
        assert!(location.contains("proxy_cache nginz_cache;"));
        assert!(location.contains("proxy_http_version 1.1;"));
    }

    #[test]
    fn hash_is_stable() {
        assert_eq!(sha256_hex("abc"), sha256_hex("abc"));
        assert_ne!(sha256_hex("abc"), sha256_hex("abd"));
    }

    #[test]
    fn parses_agent_result() {
        let dir = std::env::temp_dir().join(format!("nginz-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("status")).unwrap();
        fs::write(
            dir.join("status").join("result.txt"),
            "FAIL deadbeef\nnginx: [emerg] bad directive\n",
        )
        .unwrap();
        let status = Applier::new(&dir).read_status().unwrap();
        assert!(!status.ok);
        assert_eq!(status.hash, "deadbeef");
        assert!(status.error.unwrap().contains("bad directive"));
        let _ = fs::remove_dir_all(&dir);
    }
}
