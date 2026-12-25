//! Domain model for nginz.
//!
//! This crate is deliberately dependency-free (no Podman, no HTTP, no nginx).
//! It owns the *rules*: how a labelled container turns into a validated `Route`,
//! and what values are safe to place inside a generated nginx configuration.
//!
//! Every value that ends up in the rendered config is validated here, because
//! nginx configuration is a text format: an unvalidated `server_name` or
//! `upstream` is configuration injection.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

pub const LABEL_ENABLE: &str = "nginz.enable";
pub const LABEL_HOST: &str = "nginz.host";
pub const LABEL_PORT: &str = "nginz.port";
pub const LABEL_UPSTREAM_PORT: &str = "nginz.upstream_port";
pub const LABEL_PATH: &str = "nginz.path";
pub const LABEL_TLS: &str = "nginz.tls";
pub const LABEL_CERT: &str = "nginz.cert";
/// Set to "true" on nginz's own containers so they never route to themselves.
pub const LABEL_SELF: &str = "nginz.self";

/// A container as discovered from the Podman API. Labels are a sorted map so
/// discovery is deterministic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContainerInfo {
    pub id: String,
    pub name: String,
    pub labels: BTreeMap<String, String>,
}

/// A validated routing rule. Construct only through [`parse_route`] /
/// [`build_discovery`]; the invariant is that every field is safe to render.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Route {
    pub id: String,
    pub container: String,
    pub host: String,
    /// Public port clients connect to. `80` is the normal HTTP listener.
    pub port: u16,
    /// Port the container listens on. Defaults to the public port.
    pub upstream_port: u16,
    pub path: String,
    pub tls: bool,
    pub cert: Option<String>,
    /// `container:port`, resolved by Podman's DNS on the shared network.
    pub upstream: String,
}

/// A container that asked to be routed but could not be.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Issue {
    pub container: String,
    pub code: String,
    pub message: String,
}

/// The complete result of one discovery pass.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Discovery {
    pub routes: Vec<Route>,
    pub issues: Vec<Issue>,
}

/// One `location` inside a virtual host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Location {
    pub path: String,
    pub upstream: String,
    pub container: String,
}

/// The unit nginx actually accepts: exactly one server block per host. Two
/// routes sharing a host but using different paths must end up in the *same*
/// server block, otherwise nginx discards the duplicate `server_name` and the
/// second route silently stops working.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VirtualHost {
    pub host: String,
    /// Public port this server block listens on.
    pub port: u16,
    pub tls: bool,
    pub cert: Option<String>,
    pub locations: Vec<Location>,
}

/// Group validated routes into virtual hosts keyed by `(public port, host)`.
/// The same name can be served on several ports — `10.0.0.7:37002` and
/// `10.0.0.7:37003` are different nginx server blocks — so grouping by host
/// alone would silently drop routes. Locations keep their input order. A
/// host:port is TLS if any of its routes asked for TLS, so it never ends up
/// half-redirecting and half-serving plain HTTP.
pub fn group_routes(routes: &[Route]) -> Vec<VirtualHost> {
    let mut hosts: BTreeMap<(u16, String), VirtualHost> = BTreeMap::new();
    for route in routes {
        let host = hosts
            .entry((route.port, route.host.clone()))
            .or_insert_with(|| VirtualHost {
                host: route.host.clone(),
                port: route.port,
                tls: false,
                cert: None,
                locations: Vec::new(),
            });
        if route.tls {
            host.tls = true;
            if host.cert.is_none() {
                host.cert = route.cert.clone();
            }
        }
        host.locations.push(Location {
            path: route.path.clone(),
            upstream: route.upstream.clone(),
            container: route.container.clone(),
        });
    }
    hosts.into_values().collect()
}

/// A single container resource sample.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ContainerStat {
    pub id: String,
    pub name: String,
    pub cpu_percent: Option<f64>,
    pub mem_used: Option<u64>,
    pub mem_limit: Option<u64>,
    pub net_rx: u64,
    pub net_tx: u64,
}

#[derive(Debug, thiserror::Error)]
#[error("{code}: {message}")]
pub struct ValidationError {
    pub code: &'static str,
    pub message: String,
}

fn err(code: &'static str, message: impl Into<String>) -> ValidationError {
    ValidationError {
        code,
        message: message.into(),
    }
}

/// Hostname rules. Allows a single leading `*.` wildcard. Lowercase only —
/// callers normalise before validating.
pub fn validate_host(host: &str) -> Result<(), ValidationError> {
    if host.is_empty() {
        return Err(err("invalid_host", "host is empty"));
    }
    if host.len() > 253 {
        return Err(err("invalid_host", "host exceeds 253 characters"));
    }
    let base = host.strip_prefix("*.").unwrap_or(host);
    if base.is_empty() {
        return Err(err("invalid_host", "wildcard host has no domain"));
    }
    for label in base.split('.') {
        if label.is_empty() || label.len() > 63 {
            return Err(err("invalid_host", format!("bad label in '{host}'")));
        }
        let bytes = label.as_bytes();
        if bytes[0] == b'-' || bytes[bytes.len() - 1] == b'-' {
            return Err(err(
                "invalid_host",
                format!("label may not start/end with '-' in '{host}'"),
            ));
        }
        for &b in bytes {
            let ok = b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-';
            if !ok {
                return Err(err(
                    "invalid_host",
                    format!("'{host}' contains a character that is not [a-z0-9.-]"),
                ));
            }
        }
    }
    Ok(())
}

/// Location prefix rules. Rejects anything that could break out of a
/// `location <path> {` directive.
pub fn validate_path(path: &str) -> Result<(), ValidationError> {
    if !path.starts_with('/') {
        return Err(err("invalid_path", "path must start with '/'"));
    }
    if path.len() > 2048 {
        return Err(err("invalid_path", "path is too long"));
    }
    if path.contains("..") {
        return Err(err("invalid_path", "path may not contain '..'"));
    }
    for ch in path.chars() {
        let ok = ch.is_ascii_alphanumeric() || matches!(ch, '/' | '.' | '_' | '-' | '~' | '@');
        if !ok {
            return Err(err(
                "invalid_path",
                format!("path contains a disallowed character '{ch}'"),
            ));
        }
    }
    Ok(())
}

/// Slug rules for identifiers used in file/directive positions (e.g. cert name).
pub fn validate_slug(slug: &str) -> Result<(), ValidationError> {
    if slug.is_empty() || slug.len() > 64 {
        return Err(err("invalid_slug", "identifier must be 1-64 characters"));
    }
    if slug.starts_with('.') || slug.starts_with('-') || slug.contains("..") {
        return Err(err(
            "invalid_slug",
            format!("'{slug}' is not a valid identifier"),
        ));
    }
    for ch in slug.chars() {
        let ok = ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.');
        if !ok {
            return Err(err(
                "invalid_slug",
                format!("identifier '{slug}' contains a disallowed character"),
            ));
        }
    }
    Ok(())
}

/// Container names are used as upstream hosts and in config comments, so they
/// must not contain whitespace, `;`, `{` or `}`.
pub fn validate_container_name(name: &str) -> Result<(), ValidationError> {
    if name.is_empty() || name.len() > 128 {
        return Err(err(
            "invalid_container",
            "container name is empty or too long",
        ));
    }
    let mut chars = name.chars();
    let first = chars.next().unwrap();
    if !first.is_ascii_alphanumeric() {
        return Err(err(
            "invalid_container",
            format!("container name '{name}' must start with a letter or digit"),
        ));
    }
    for ch in chars {
        let ok = ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.' | '-');
        if !ok {
            return Err(err(
                "invalid_container",
                format!("container name '{name}' contains a disallowed character"),
            ));
        }
    }
    Ok(())
}

fn truthy(value: Option<&String>) -> bool {
    value
        .map(|v| v.eq_ignore_ascii_case("true") || v == "1")
        .unwrap_or(false)
}

fn parse_port(value: &str, label: &str) -> Result<u16, ValidationError> {
    let port: u16 = value
        .trim()
        .parse()
        .map_err(|_| err("invalid_port", format!("'{value}' is not a port number")))?;
    if port == 0 {
        return Err(err(
            "invalid_port",
            format!("{label} must be between 1 and 65535"),
        ));
    }
    Ok(port)
}

/// Turn one container into a route, or explain why it can't be routed.
///
/// `Ok(None)` means the container did not opt in (`nginz.enable` absent/false)
/// or is nginz itself (`nginz.self=true`).
pub fn parse_route(container: &ContainerInfo) -> Result<Option<Route>, Issue> {
    parse_route_with_default_port(container, 80)
}

/// Like [`parse_route`], but lets the deployment choose the public port used
/// when `nginz.port` is omitted. The ordinary domain-level default remains 80.
pub fn parse_route_with_default_port(
    container: &ContainerInfo,
    default_port: u16,
) -> Result<Option<Route>, Issue> {
    let enabled = truthy(container.labels.get(LABEL_ENABLE));
    let is_self = truthy(container.labels.get(LABEL_SELF));
    if !enabled || is_self {
        return Ok(None);
    }

    let issue = |code: &str, message: String| Issue {
        container: container.name.clone(),
        code: code.to_string(),
        message,
    };

    let host = container
        .labels
        .get(LABEL_HOST)
        .map(|h| h.trim().to_ascii_lowercase())
        .ok_or_else(|| issue("missing_host", format!("{} is required", LABEL_HOST)))?;
    validate_host(&host).map_err(|e| issue(e.code, e.message))?;

    // `nginz.port` is the public port clients connect to. Leaving it out means
    // the ordinary HTTP listener; the backend port defaults to the same value
    // and can be overridden with `nginz.upstream_port`.
    let port = match container.labels.get(LABEL_PORT) {
        Some(raw) => parse_port(raw, LABEL_PORT).map_err(|e| issue(e.code, e.message))?,
        None => default_port,
    };
    let upstream_port = match container.labels.get(LABEL_UPSTREAM_PORT) {
        Some(raw) => parse_port(raw, LABEL_UPSTREAM_PORT).map_err(|e| issue(e.code, e.message))?,
        None => port,
    };

    let path = container
        .labels
        .get(LABEL_PATH)
        .cloned()
        .unwrap_or_else(|| "/".to_string());
    validate_path(&path).map_err(|e| issue(e.code, e.message))?;

    let tls = truthy(container.labels.get(LABEL_TLS));
    let cert = container
        .labels
        .get(LABEL_CERT)
        .cloned()
        .filter(|c| !c.trim().is_empty());
    if let Some(cert) = &cert {
        validate_slug(cert).map_err(|e| issue(e.code, e.message))?;
    }
    if tls && cert.is_none() {
        return Err(issue(
            "tls_requires_cert",
            format!("{LABEL_TLS}=true requires {LABEL_CERT}"),
        ));
    }

    validate_container_name(&container.name).map_err(|e| issue(e.code, e.message))?;

    Ok(Some(Route {
        id: container.name.clone(),
        container: container.name.clone(),
        host,
        port,
        upstream_port,
        path,
        tls,
        cert,
        upstream: format!("{}:{}", container.name, upstream_port),
    }))
}

/// Does a hostname match one address pattern? `*.example.com` matches
/// `a.example.com` and `a.b.example.com` (like nginx wildcard names) but not
/// `example.com` itself. Everything else is an exact, case-insensitive match,
/// which also covers literal IP addresses.
pub fn host_matches(pattern: &str, host: &str) -> bool {
    let host = host.trim_end_matches('.');
    if let Some(suffix) = pattern.strip_prefix("*.") {
        host.len() > suffix.len()
            && host.ends_with(suffix)
            && host.as_bytes()[host.len() - suffix.len() - 1] == b'.'
    } else {
        pattern.eq_ignore_ascii_case(host)
    }
}

/// The names this deployment answers to: exact hosts, IPs, and wildcard
/// domains. Used for two things: which hosts the admin console is served on,
/// and which `nginz.host` values container routes may claim. Empty means
/// "no restriction" (console only on its own port, any route host allowed).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Addresses {
    patterns: Vec<String>,
}

impl Addresses {
    /// Parse a comma-separated list such as `*.example.com,192.168.1.10`.
    pub fn parse(raw: &str) -> Result<Self, ValidationError> {
        let mut patterns: Vec<String> = Vec::new();
        for part in raw.split(',') {
            let name = part.trim().trim_end_matches('.').to_ascii_lowercase();
            if name.is_empty() {
                continue;
            }
            validate_host(&name)?;
            if name.contains('*') && !name.starts_with("*.") {
                return Err(err(
                    "invalid_address",
                    format!("'{name}': a wildcard is only allowed at the start (*.example.com)"),
                ));
            }
            if !patterns.contains(&name) {
                patterns.push(name);
            }
        }
        Ok(Self { patterns })
    }

    pub fn is_empty(&self) -> bool {
        self.patterns.is_empty()
    }

    pub fn patterns(&self) -> &[String] {
        &self.patterns
    }

    pub fn allows(&self, host: &str) -> bool {
        self.patterns
            .iter()
            .any(|pattern| host_matches(pattern, host))
    }

    pub fn describe(&self) -> String {
        self.patterns.join(", ")
    }
}

/// A specific virtual host the admin console is merged into.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsoleTarget {
    pub host: String,
    pub port: u16,
}

/// Where the admin console should be rendered, decided against the routes
/// that already exist.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConsolePlacement {
    /// Names rendered as their own console server block on the console port.
    pub standalone: Vec<String>,
    /// Host:port pairs that already belong to a routed virtual host. The
    /// console's `/` location is merged into that host instead of creating a
    /// duplicate `server_name`/`listen` pair, which nginx would ignore.
    pub merged: Vec<ConsoleTarget>,
    pub issues: Vec<Issue>,
}

/// Decide which address patterns the console may use. nginx keeps exactly one
/// server block per `(listen port, server name)`; two blocks for the same pair
/// mean one is dropped with a warning. Routes on other ports do not conflict:
/// `10.0.0.7:37002` can coexist with a console on `10.0.0.7:80`.
pub fn console_hosts(
    routes: &[Route],
    addresses: &Addresses,
    console_port: u16,
) -> ConsolePlacement {
    let mut placement = ConsolePlacement::default();

    for pattern in addresses.patterns() {
        let exact_route = routes
            .iter()
            .find(|route| route.host == *pattern && route.port == console_port);
        let Some(exact_route) = exact_route else {
            // No route owns this name on the console's port. An exact console
            // name coexists with a route wildcard (and vice versa): nginx
            // prefers the exact name, so neither block is discarded.
            placement.standalone.push(pattern.clone());
            continue;
        };

        if exact_route.path == "/" {
            placement.issues.push(Issue {
                container: "nginz-control".to_string(),
                code: "console_host_conflict".to_string(),
                message: format!(
                    "console vhost skipped for '{pattern}:{console_port}': a routed container already serves /"
                ),
            });
        } else {
            placement.merged.push(ConsoleTarget {
                host: pattern.clone(),
                port: console_port,
            });
        }
    }

    placement
}

/// Run a full discovery pass: parse, sort deterministically, and reject
/// duplicate `(host, path)` claims so the generated config never contains
/// two competing server/location blocks.
pub fn build_discovery(containers: Vec<ContainerInfo>) -> Discovery {
    build_discovery_with(containers, &Addresses::default())
}

/// Like [`build_discovery`], but also rejects routes whose host is outside the
/// deployment's declared addresses.
pub fn build_discovery_with(containers: Vec<ContainerInfo>, addresses: &Addresses) -> Discovery {
    build_discovery_with_port(containers, addresses, 80)
}

/// Like [`build_discovery_with`], using `default_port` when a route does not
/// specify `nginz.port`.
pub fn build_discovery_with_port(
    containers: Vec<ContainerInfo>,
    addresses: &Addresses,
    default_port: u16,
) -> Discovery {
    let mut routes = Vec::new();
    let mut issues = Vec::new();

    for container in &containers {
        match parse_route_with_default_port(container, default_port) {
            Ok(Some(route)) => {
                if !addresses.is_empty() && !addresses.allows(&route.host) {
                    issues.push(Issue {
                        container: route.container.clone(),
                        code: "host_not_allowed".to_string(),
                        message: format!(
                            "{} does not match the deployment addresses ({})",
                            route.host,
                            addresses.describe()
                        ),
                    });
                } else {
                    routes.push(route);
                }
            }
            Ok(None) => {}
            Err(issue) => issues.push(issue),
        }
    }

    routes.sort_by(|a, b| {
        (&a.port, &a.host, &a.path, &a.id).cmp(&(&b.port, &b.host, &b.path, &b.id))
    });

    let mut claimed: HashSet<(u16, String, String)> = HashSet::new();
    let mut unique = Vec::with_capacity(routes.len());
    for route in routes {
        let key = (route.port, route.host.clone(), route.path.clone());
        if claimed.insert(key) {
            unique.push(route);
        } else {
            issues.push(Issue {
                container: route.container.clone(),
                code: "duplicate_route".to_string(),
                message: format!(
                    "another service already claims {}:{} {}",
                    route.host, route.port, route.path
                ),
            });
        }
    }

    // A host:port can only present one certificate, so reject a second,
    // different one instead of silently rendering whichever route sorted first.
    let mut cert_by_host: BTreeMap<(u16, String), String> = BTreeMap::new();
    let mut consistent = Vec::with_capacity(unique.len());
    for route in unique {
        if route.tls {
            let cert = route.cert.clone().unwrap_or_default();
            let key = (route.port, route.host.clone());
            match cert_by_host.get(&key) {
                None => {
                    cert_by_host.insert(key, cert);
                }
                Some(existing) if *existing == cert => {}
                Some(existing) => {
                    issues.push(Issue {
                        container: route.container.clone(),
                        code: "cert_conflict".to_string(),
                        message: format!(
                            "{}:{} already serves {} with certificate '{existing}'",
                            route.host, route.port, route.path
                        ),
                    });
                    continue;
                }
            }
        }
        consistent.push(route);
    }

    issues.sort_by(|a, b| (&a.container, &a.code).cmp(&(&b.container, &b.code)));

    Discovery {
        routes: consistent,
        issues,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn container(name: &str, labels: &[(&str, &str)]) -> ContainerInfo {
        ContainerInfo {
            id: name.to_string(),
            name: name.to_string(),
            labels: labels
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        }
    }

    #[test]
    fn builds_a_route() {
        let c = container(
            "whoami",
            &[
                (LABEL_ENABLE, "true"),
                (LABEL_HOST, "whoami.example.com"),
                (LABEL_PORT, "80"),
            ],
        );
        let route = parse_route(&c).unwrap().unwrap();
        assert_eq!(route.upstream, "whoami:80");
        assert_eq!(route.path, "/");
        assert!(!route.tls);
    }

    #[test]
    fn deployment_default_port_can_replace_http_default() {
        let c = container(
            "whoami",
            &[(LABEL_ENABLE, "true"), (LABEL_HOST, "whoami.example.com")],
        );
        let route = parse_route_with_default_port(&c, 18080).unwrap().unwrap();
        assert_eq!(route.port, 18080);
        assert_eq!(route.upstream_port, 18080);
    }

    #[test]
    fn public_port_is_independent_of_upstream_port() {
        let c = container(
            "dev-default",
            &[
                (LABEL_ENABLE, "true"),
                (LABEL_HOST, "10.0.0.7"),
                (LABEL_PORT, "37002"),
            ],
        );
        let route = parse_route(&c).unwrap().unwrap();
        assert_eq!(route.port, 37002);
        assert_eq!(route.upstream_port, 37002);
        assert_eq!(route.upstream, "dev-default:37002");
    }

    #[test]
    fn upstream_port_can_be_overridden() {
        let c = container(
            "api",
            &[
                (LABEL_ENABLE, "true"),
                (LABEL_HOST, "api.example.com"),
                (LABEL_PORT, "8443"),
                (LABEL_UPSTREAM_PORT, "8080"),
            ],
        );
        let route = parse_route(&c).unwrap().unwrap();
        assert_eq!(route.port, 8443);
        assert_eq!(route.upstream, "api:8080");
    }

    #[test]
    fn ignores_unlabelled_containers() {
        let c = container("postgres", &[("app", "db")]);
        assert!(parse_route(&c).unwrap().is_none());
    }

    #[test]
    fn rejects_config_injection() {
        let c = container(
            "evil",
            &[
                (LABEL_ENABLE, "true"),
                (LABEL_HOST, "good.example.com; include /etc/passwd"),
                (LABEL_PORT, "80"),
            ],
        );
        let issue = parse_route(&c).unwrap_err();
        assert_eq!(issue.code, "invalid_host");
    }

    #[test]
    fn rejects_bad_path() {
        for path in ["../etc", "/x;y", "/a b", "no-slash"] {
            assert!(validate_path(path).is_err(), "{path} should fail");
        }
        assert!(validate_path("/api/v1").is_ok());
    }

    #[test]
    fn tls_requires_cert() {
        let c = container(
            "web",
            &[
                (LABEL_ENABLE, "true"),
                (LABEL_HOST, "web.example.com"),
                (LABEL_PORT, "3000"),
                (LABEL_TLS, "true"),
            ],
        );
        assert_eq!(parse_route(&c).unwrap_err().code, "tls_requires_cert");
    }

    fn route_for(container: &str, path: &str, tls: bool, cert: Option<&str>) -> Route {
        route_on(container, 80, 80, path, tls, cert)
    }

    fn route_on(
        container: &str,
        port: u16,
        upstream_port: u16,
        path: &str,
        tls: bool,
        cert: Option<&str>,
    ) -> Route {
        Route {
            id: container.to_string(),
            container: container.to_string(),
            host: "x.example.com".to_string(),
            port,
            upstream_port,
            path: path.to_string(),
            tls,
            cert: cert.map(str::to_string),
            upstream: format!("{container}:{upstream_port}"),
        }
    }

    #[test]
    fn groups_paths_into_one_virtual_host() {
        let routes = vec![
            route_for("a", "/", false, None),
            route_for("b", "/api", false, None),
        ];
        let hosts = group_routes(&routes);
        assert_eq!(hosts.len(), 1);
        assert_eq!(hosts[0].locations.len(), 2);
        assert_eq!(hosts[0].locations[1].upstream, "b:80");
    }

    #[test]
    fn same_host_on_different_ports_stays_separate() {
        let a = route_on("a", 37002, 37002, "/", false, None);
        let b = route_on("b", 37003, 37003, "/", false, None);
        let hosts = group_routes(&[a, b]);
        assert_eq!(hosts.len(), 2);
        assert_eq!(hosts[0].port, 37002);
        assert_eq!(hosts[1].port, 37003);
    }

    #[test]
    fn a_tls_host_is_tls_for_all_its_locations() {
        let routes = vec![
            route_for("a", "/", true, Some("wildcard")),
            route_for("b", "/api", false, None),
        ];
        let hosts = group_routes(&routes);
        assert!(hosts[0].tls);
        assert_eq!(hosts[0].cert.as_deref(), Some("wildcard"));
        assert_eq!(hosts[0].locations.len(), 2);
    }

    #[test]
    fn conflicting_certificates_are_rejected() {
        let a = container(
            "a",
            &[
                (LABEL_ENABLE, "true"),
                (LABEL_HOST, "x.example.com"),
                (LABEL_PORT, "80"),
                (LABEL_TLS, "true"),
                (LABEL_CERT, "wildcard"),
            ],
        );
        let b = container(
            "b",
            &[
                (LABEL_ENABLE, "true"),
                (LABEL_HOST, "x.example.com"),
                (LABEL_PORT, "80"),
                (LABEL_TLS, "true"),
                (LABEL_CERT, "other"),
                (LABEL_PATH, "/api"),
            ],
        );
        let discovery = build_discovery(vec![a, b]);
        assert_eq!(discovery.routes.len(), 1);
        assert_eq!(discovery.issues[0].code, "cert_conflict");
    }

    #[test]
    fn duplicate_claims_are_reported() {
        let a = container(
            "a",
            &[
                (LABEL_ENABLE, "true"),
                (LABEL_HOST, "x.example.com"),
                (LABEL_PORT, "80"),
            ],
        );
        let b = container(
            "b",
            &[
                (LABEL_ENABLE, "true"),
                (LABEL_HOST, "x.example.com"),
                (LABEL_PORT, "80"),
            ],
        );
        let discovery = build_discovery(vec![b, a]);
        assert_eq!(discovery.routes.len(), 1);
        assert_eq!(discovery.routes[0].container, "a");
        assert_eq!(discovery.issues[0].code, "duplicate_route");
    }

    #[test]
    fn addresses_parse_and_match() {
        let addresses = Addresses::parse("*.Example.com, 192.168.1.10").unwrap();
        assert_eq!(
            addresses.patterns(),
            ["*.example.com".to_string(), "192.168.1.10".to_string()]
        );
        assert!(addresses.allows("whoami.example.com"));
        assert!(addresses.allows("a.b.example.com"));
        assert!(!addresses.allows("example.com"));
        assert!(!addresses.allows("evil.com"));
        assert!(addresses.allows("192.168.1.10"));
        assert!(!addresses.allows("192.168.1.11"));
    }

    #[test]
    fn bad_addresses_are_rejected() {
        assert!(Addresses::parse("exa*mple.com").is_err());
        assert!(Addresses::parse("*.exa mple.com").is_err());
        assert!(Addresses::parse("*.example.com; include /etc/passwd").is_err());
    }

    #[test]
    fn empty_addresses_allow_any_host() {
        let addresses = Addresses::parse(" , ").unwrap();
        assert!(addresses.is_empty());
        let c = container(
            "whoami",
            &[
                (LABEL_ENABLE, "true"),
                (LABEL_HOST, "whoami.internal.example"),
                (LABEL_PORT, "80"),
            ],
        );
        let discovery = build_discovery_with(vec![c], &addresses);
        assert_eq!(discovery.routes.len(), 1);
        assert!(discovery.issues.is_empty());
    }

    #[test]
    fn routes_outside_addresses_are_rejected() {
        let addresses = Addresses::parse("*.example.com").unwrap();
        let c = container(
            "whoami",
            &[
                (LABEL_ENABLE, "true"),
                (LABEL_HOST, "whoami.other.net"),
                (LABEL_PORT, "80"),
            ],
        );
        let discovery = build_discovery_with(vec![c], &addresses);
        assert!(discovery.routes.is_empty());
        assert_eq!(discovery.issues[0].code, "host_not_allowed");
    }

    #[test]
    fn console_host_shadowed_by_a_route_is_reported() {
        let addresses = Addresses::parse("nginx.example.com,*.example.com").unwrap();
        let mut route = route_for("admin", "/", false, None);
        route.host = "nginx.example.com".to_string();
        let placement = console_hosts(&[route], &addresses, 80);
        assert_eq!(placement.standalone, ["*.example.com".to_string()]);
        assert!(placement.merged.is_empty());
        assert_eq!(placement.issues[0].code, "console_host_conflict");
    }

    #[test]
    fn console_is_merged_into_a_route_that_does_not_own_the_root() {
        let addresses = Addresses::parse("192.0.2.10").unwrap();
        let mut route = route_for("app", "/app", false, None);
        route.host = "192.0.2.10".to_string();
        let placement = console_hosts(&[route], &addresses, 80);
        assert!(placement.standalone.is_empty());
        assert_eq!(
            placement.merged,
            [ConsoleTarget {
                host: "192.0.2.10".to_string(),
                port: 80,
            }]
        );
        assert!(placement.issues.is_empty());
    }

    #[test]
    fn console_coexists_with_routes_on_other_ports() {
        let addresses = Addresses::parse("10.0.0.7").unwrap();
        let routes = vec![route_on("app", 37002, 37002, "/", false, None)];
        let placement = console_hosts(&routes, &addresses, 80);
        assert_eq!(placement.standalone, ["10.0.0.7".to_string()]);
        assert!(placement.merged.is_empty());
        assert!(placement.issues.is_empty());
    }

    #[test]
    fn console_wildcard_does_not_shadow_exact_routes() {
        let addresses = Addresses::parse("*.example.com").unwrap();
        let routes = vec![route_for("whoami", "/", false, None)];
        let placement = console_hosts(&routes, &addresses, 80);
        assert_eq!(placement.standalone, ["*.example.com".to_string()]);
        assert!(placement.issues.is_empty());
    }

    #[test]
    fn exact_console_coexists_with_a_route_wildcard() {
        let addresses = Addresses::parse("admin.example.com").unwrap();
        let mut route = route_for("whoami", "/", false, None);
        route.host = "*.example.com".to_string();
        let placement = console_hosts(&[route], &addresses, 80);
        assert_eq!(
            placement.standalone,
            ["admin.example.com".to_string()],
            "nginx prefers the exact console name; the wildcard route keeps the rest"
        );
        assert!(placement.issues.is_empty());
    }
}
