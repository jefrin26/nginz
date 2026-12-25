//! Structured specification for the per-route GUI config builder, plus the
//! compiler that turns it into a Minijinja route fragment.
//!
//! A saved template is either raw Minijinja directives (Script) or a typed
//! `RouteTemplateSpec` (Gui). The compiler produces two fragments:
//!   - `body`: directives rendered inside this route's named `location @<key>`
//!     block when `$nginz_route` selects this route,
//!   - `upstream_body`: optional lines rendered inside the route's `upstream`
//!     block (when the GUI defines its own upstream servers).

use crate::templates::TemplateError;
use nginz_domain::validate_slug;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Which editor owns a saved template.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum TemplateSource {
    #[default]
    Script,
    Gui,
}

fn default_true() -> bool {
    true
}
fn default_upgrade() -> bool {
    true
}
fn default_upstream_kind() -> String {
    "upstream".into()
}
fn default_spec_version() -> u32 {
    1
}
fn default_buffer_off() -> bool {
    false
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RouteTemplateSpec {
    #[serde(default = "default_spec_version")]
    pub version: u32,
    /// Optional custom upstream servers. Empty means "use the discovered
    /// container upstream" (`route.upstream`).
    #[serde(default)]
    pub upstream: RouteUpstreamSpec,
    #[serde(default)]
    pub target: TargetSpec,
    #[serde(default)]
    pub proxy_headers: ProxyHeadersSpec,
    #[serde(default)]
    pub proxy_connect_timeout: Option<String>,
    #[serde(default)]
    pub proxy_read_timeout: Option<String>,
    #[serde(default)]
    pub proxy_send_timeout: Option<String>,
    #[serde(default = "default_buffer_off")]
    pub proxy_buffering: bool,
    #[serde(default)]
    pub proxy_cache: Option<String>,
    #[serde(default)]
    pub proxy_cache_valid: Option<String>,
    #[serde(default)]
    pub websocket: bool,
    #[serde(default)]
    pub limit_req_zone: Option<String>,
    #[serde(default)]
    pub limit_req_burst: Option<u32>,
    #[serde(default)]
    pub client_max_body_size: Option<String>,
    #[serde(default)]
    pub allow: Vec<String>,
    #[serde(default)]
    pub deny: Vec<String>,
    #[serde(default)]
    pub auth_basic: Option<String>,
    #[serde(default)]
    pub auth_basic_file: Option<String>,
    #[serde(default)]
    pub auth_request: Option<String>,
    #[serde(default)]
    pub cors: Option<CorsSpec>,
    #[serde(default)]
    pub headers: Vec<HeaderSpec>,
    #[serde(default)]
    pub rewrites: Vec<RewriteSpec>,
}

impl Default for RouteTemplateSpec {
    fn default() -> Self {
        Self {
            version: 1,
            upstream: RouteUpstreamSpec::default(),
            target: TargetSpec {
                kind: default_upstream_kind(),
                ..Default::default()
            },
            proxy_headers: ProxyHeadersSpec::default(),
            proxy_connect_timeout: None,
            proxy_read_timeout: Some("60s".into()),
            proxy_send_timeout: None,
            proxy_buffering: false,
            proxy_cache: None,
            proxy_cache_valid: None,
            websocket: true,
            limit_req_zone: None,
            limit_req_burst: None,
            client_max_body_size: None,
            allow: Vec::new(),
            deny: Vec::new(),
            auth_basic: None,
            auth_basic_file: None,
            auth_request: None,
            cors: None,
            headers: Vec::new(),
            rewrites: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RouteUpstreamSpec {
    /// `round_robin` | `least_conn` | `ip_hash` | `hash`
    #[serde(default)]
    pub algorithm: String,
    #[serde(default)]
    pub hash_key: Option<String>,
    #[serde(default)]
    pub keepalive: u32,
    #[serde(default)]
    pub servers: Vec<UpstreamServerSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct UpstreamServerSpec {
    #[serde(default)]
    pub address: String,
    #[serde(default = "default_one")]
    pub weight: u32,
    #[serde(default = "default_one")]
    pub max_fails: u32,
    #[serde(default = "default_fail_timeout")]
    pub fail_timeout: String,
    #[serde(default)]
    pub backup: bool,
    #[serde(default)]
    pub down: bool,
}

fn default_one() -> u32 {
    1
}
fn default_fail_timeout() -> String {
    "10s".into()
}

impl Default for UpstreamServerSpec {
    fn default() -> Self {
        Self {
            address: String::new(),
            weight: 1,
            max_fails: 1,
            fail_timeout: default_fail_timeout(),
            backup: false,
            down: false,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TargetSpec {
    /// `upstream` | `proxy_pass` | `static` | `return` | `redirect`
    #[serde(default = "default_upstream_kind")]
    pub kind: String,
    #[serde(default)]
    pub proxy_pass: Option<String>,
    #[serde(default)]
    pub root: Option<String>,
    #[serde(default)]
    pub status: Option<u16>,
    #[serde(default)]
    pub body_or_url: Option<String>,
    #[serde(default)]
    pub redirect_code: Option<u16>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ProxyHeadersSpec {
    #[serde(default = "default_true")]
    pub host: bool,
    #[serde(default = "default_true")]
    pub real_ip: bool,
    #[serde(default = "default_true")]
    pub forwarded: bool,
    #[serde(default = "default_upgrade")]
    pub upgrade: bool,
}

impl Default for ProxyHeadersSpec {
    fn default() -> Self {
        Self {
            host: true,
            real_ip: true,
            forwarded: true,
            upgrade: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CorsSpec {
    #[serde(default = "default_cors_origin")]
    pub allow_origin: String,
    #[serde(default = "default_cors_methods")]
    pub allow_methods: String,
    #[serde(default = "default_cors_headers")]
    pub allow_headers: String,
}

fn default_cors_origin() -> String {
    "*".into()
}
fn default_cors_methods() -> String {
    "GET, POST, PUT, DELETE, OPTIONS".into()
}
fn default_cors_headers() -> String {
    "Authorization, Content-Type".into()
}

impl Default for CorsSpec {
    fn default() -> Self {
        Self {
            allow_origin: "*".into(),
            allow_methods: default_cors_methods(),
            allow_headers: "Authorization, Content-Type".into(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct HeaderSpec {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub always: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RewriteSpec {
    #[serde(default)]
    pub pattern: String,
    #[serde(default)]
    pub replacement: String,
    /// `last` | `break` | `redirect` | `permanent`
    #[serde(default)]
    pub flag: Option<String>,
}

/// Validate and compile a per-route spec into `(directives, upstream_lines)`.
/// Every emitted value is validated; no user string reaches nginx unescaped.
pub fn compile_route_spec(
    spec: &RouteTemplateSpec,
) -> Result<(String, Option<String>), TemplateError> {
    validate_route_spec(spec)?;

    let mut upstream_body = String::new();
    if !spec.upstream.servers.is_empty() {
        match spec.upstream.algorithm.as_str() {
            "" | "round_robin" => {}
            "least_conn" => upstream_body.push_str("    least_conn;\n"),
            "ip_hash" => upstream_body.push_str("    ip_hash;\n"),
            "hash" => upstream_body.push_str(&format!(
                "    hash {} consistent;\n",
                safe(
                    "upstream.hash_key",
                    spec.upstream.hash_key.as_deref().unwrap_or("$remote_addr")
                )?
            )),
            other => return Err(invalid(format!("upstream.algorithm: unknown '{other}'"))),
        }
        for server in &spec.upstream.servers {
            let address = safe_address("upstream.servers.address", &server.address)?;
            upstream_body.push_str(&format!("    server {address}"));
            if server.weight != 1 {
                upstream_body.push_str(&format!(" weight={}", server.weight));
            }
            if server.max_fails != 1 || server.fail_timeout != "10s" {
                upstream_body.push_str(&format!(
                    " max_fails={} fail_timeout={}",
                    server.max_fails,
                    safe("upstream.servers.fail_timeout", &server.fail_timeout)?
                ));
            }
            if server.backup {
                upstream_body.push_str(" backup");
            }
            if server.down {
                upstream_body.push_str(" down");
            }
            upstream_body.push_str(";\n");
        }
        if spec.upstream.keepalive > 0 {
            upstream_body.push_str(&format!("    keepalive {};\n", spec.upstream.keepalive));
        }
    }

    let mut out = String::new();
    for cidr in &spec.allow {
        out.push_str(&format!("        allow {};\n", safe("allow", cidr)?));
    }
    for cidr in &spec.deny {
        out.push_str(&format!("        deny {};\n", safe("deny", cidr)?));
    }
    // nginx's access phase allows unmatched clients unless a deny rule exists,
    // so an allow-list needs an explicit `deny all` to be restrictive.
    if !spec.allow.is_empty() {
        out.push_str("        deny all;\n");
    }
    if let Some(realm) = &spec.auth_basic {
        out.push_str(&format!(
            "        auth_basic \"{}\";\n",
            safe("auth_basic", realm)?
        ));
    }
    if let Some(file) = &spec.auth_basic_file {
        out.push_str(&format!(
            "        auth_basic_user_file /config/auth/{};\n",
            ident("auth_basic_file", file)?
        ));
    }
    if let Some(uri) = &spec.auth_request {
        out.push_str(&format!(
            "        auth_request {};\n",
            safe("auth_request", uri)?
        ));
    }
    if let Some(zone) = &spec.limit_req_zone {
        out.push_str(&format!(
            "        limit_req zone={}{} nodelay;\n",
            ident("limit_req_zone", zone)?,
            match spec.limit_req_burst {
                Some(burst) => format!(" burst={burst}"),
                None => String::new(),
            }
        ));
    }
    if let Some(size) = &spec.client_max_body_size {
        out.push_str(&format!(
            "        client_max_body_size {};\n",
            safe("client_max_body_size", size)?
        ));
    }

    match spec.target.kind.as_str() {
        "upstream" => out.push_str("        proxy_pass http://{{ upstream_name }};\n"),
        "proxy_pass" => out.push_str(&format!(
            "        proxy_pass {};\n",
            safe_proxy_pass(spec.target.proxy_pass.as_deref().unwrap_or(""))?
        )),
        "static" => out.push_str(&format!(
            "        root {};\n",
            safe_path("target.root", spec.target.root.as_deref().unwrap_or(""))?
        )),
        "return" => {
            let status = spec.target.status.unwrap_or(404);
            out.push_str(&format!(
                "        return {status} \"{}\";\n",
                safe(
                    "target.body_or_url",
                    spec.target.body_or_url.as_deref().unwrap_or("")
                )?
            ));
        }
        "redirect" => {
            let code = spec.target.redirect_code.unwrap_or(301);
            out.push_str(&format!(
                "        return {code} {};\n",
                safe(
                    "target.body_or_url",
                    spec.target.body_or_url.as_deref().unwrap_or("")
                )?
            ));
        }
        other => return Err(invalid(format!("target.kind: unknown '{other}'"))),
    }

    let headers = &spec.proxy_headers;
    if headers.host {
        out.push_str("        proxy_set_header Host $host;\n");
    }
    if headers.real_ip {
        out.push_str("        proxy_set_header X-Real-IP $remote_addr;\n");
    }
    if headers.forwarded {
        out.push_str("        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;\n");
        out.push_str("        proxy_set_header X-Forwarded-Proto $scheme;\n");
        out.push_str("        proxy_set_header X-Forwarded-Port $server_port;\n");
        out.push_str("        proxy_set_header X-Forwarded-Host $host;\n");
    }
    if headers.upgrade || spec.websocket {
        out.push_str("        proxy_http_version 1.1;\n");
        out.push_str("        proxy_set_header Upgrade $http_upgrade;\n");
        out.push_str("        proxy_set_header Connection $connection_upgrade;\n");
    }
    if let Some(value) = &spec.proxy_connect_timeout {
        out.push_str(&format!(
            "        proxy_connect_timeout {};\n",
            safe("proxy_connect_timeout", value)?
        ));
    }
    if let Some(value) = &spec.proxy_read_timeout {
        out.push_str(&format!(
            "        proxy_read_timeout {};\n",
            safe("proxy_read_timeout", value)?
        ));
    }
    if let Some(value) = &spec.proxy_send_timeout {
        out.push_str(&format!(
            "        proxy_send_timeout {};\n",
            safe("proxy_send_timeout", value)?
        ));
    }
    out.push_str(&format!(
        "        proxy_buffering {};\n",
        bool_str(spec.proxy_buffering)
    ));
    if let Some(zone) = &spec.proxy_cache {
        out.push_str(&format!(
            "        proxy_cache {};\n",
            ident("proxy_cache", zone)?
        ));
        if let Some(valid) = &spec.proxy_cache_valid {
            out.push_str(&format!(
                "        proxy_cache_valid {};\n",
                safe("proxy_cache_valid", valid)?
            ));
        }
    }
    for rewrite in &spec.rewrites {
        out.push_str(&format!(
            "        rewrite \"{}\" \"{}\"{};\n",
            safe("rewrites.pattern", &rewrite.pattern)?,
            safe("rewrites.replacement", &rewrite.replacement)?,
            match rewrite.flag.as_deref() {
                Some(flag @ ("last" | "break" | "redirect" | "permanent")) => format!(" {flag}"),
                Some(other) => return Err(invalid(format!("rewrites.flag: unknown '{other}'"))),
                None => String::new(),
            }
        ));
    }
    if let Some(cors) = &spec.cors {
        out.push_str(&format!(
            "        add_header Access-Control-Allow-Origin \"{}\" always;\n",
            safe("cors.allow_origin", &cors.allow_origin)?
        ));
        out.push_str(&format!(
            "        add_header Access-Control-Allow-Methods \"{}\" always;\n",
            safe("cors.allow_methods", &cors.allow_methods)?
        ));
        out.push_str(&format!(
            "        add_header Access-Control-Allow-Headers \"{}\" always;\n",
            safe("cors.allow_headers", &cors.allow_headers)?
        ));
    }
    for header in &spec.headers {
        let line = render_header("headers", header)?;
        out.push_str(&format!("        {}", line.trim_start()));
    }

    Ok((
        out,
        if upstream_body.is_empty() {
            None
        } else {
            Some(upstream_body)
        },
    ))
}

pub(crate) fn bool_str(value: bool) -> &'static str {
    if value {
        "on"
    } else {
        "off"
    }
}

pub(crate) fn render_header(field: &str, header: &HeaderSpec) -> Result<String, TemplateError> {
    let name = safe_header_name(&header.name)?;
    let value = safe(&format!("{field}.value"), &header.value)?;
    Ok(format!(
        "add_header {name} \"{value}\"{};\n",
        if header.always { " always" } else { "" }
    ))
}

pub(crate) fn invalid(message: impl Into<String>) -> TemplateError {
    TemplateError::Invalid(message.into())
}

pub(crate) fn safe(field: &str, value: &str) -> Result<String, TemplateError> {
    let value = value.trim();
    if value.is_empty() {
        return Err(invalid(format!("{field}: required")));
    }
    if value.len() > 4096 {
        return Err(invalid(format!("{field}: too long")));
    }
    if value
        .chars()
        .any(|ch| ch.is_control() || matches!(ch, ';' | '{' | '}' | '#' | '"' | '\\'))
    {
        return Err(invalid(format!("{field}: contains a disallowed character")));
    }
    Ok(value.to_string())
}

pub(crate) fn ident(field: &str, value: &str) -> Result<String, TemplateError> {
    validate_slug(value).map_err(|error| invalid(format!("{field}: {}", error.message)))?;
    Ok(value.to_string())
}

fn safe_header_name(value: &str) -> Result<String, TemplateError> {
    let value = value.trim();
    if value.is_empty()
        || value.len() > 128
        || !value
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-')
    {
        return Err(invalid("headers.name: invalid header name"));
    }
    Ok(value.to_string())
}

fn safe_path(field: &str, value: &str) -> Result<String, TemplateError> {
    let value = safe(field, value)?;
    if !value.starts_with('/') || value.contains("..") {
        return Err(invalid(format!(
            "{field}: must be an absolute path without '..'"
        )));
    }
    Ok(value)
}

fn safe_address(field: &str, value: &str) -> Result<String, TemplateError> {
    let value = safe(field, value)?;
    let Some((host, port)) = value.rsplit_once(':') else {
        return Err(invalid(format!("{field}: expected <host>:<port>")));
    };
    nginz_domain::validate_container_name(host)
        .map_err(|error| invalid(format!("{field}: {}", error.message)))?;
    port.parse::<u16>()
        .map_err(|_| invalid(format!("{field}: invalid port")))?;
    Ok(value)
}

fn safe_proxy_pass(value: &str) -> Result<String, TemplateError> {
    let value = safe("target.proxy_pass", value)?;
    if !(value.starts_with("http://") || value.starts_with("https://")) {
        return Err(invalid(
            "target.proxy_pass: must start with http:// or https://",
        ));
    }
    Ok(value)
}

fn validate_route_spec(spec: &RouteTemplateSpec) -> Result<(), TemplateError> {
    if spec.version != 1 {
        return Err(invalid("version: unsupported spec version"));
    }
    match spec.upstream.algorithm.as_str() {
        "" | "round_robin" | "least_conn" | "ip_hash" | "hash" => {}
        other => return Err(invalid(format!("upstream.algorithm: unknown '{other}'"))),
    }
    if let Some(key) = &spec.upstream.hash_key {
        safe("upstream.hash_key", key)?;
    }
    for server in &spec.upstream.servers {
        safe_address("upstream.servers.address", &server.address)?;
        safe("upstream.servers.fail_timeout", &server.fail_timeout)?;
    }
    if let Some(zone) = &spec.limit_req_zone {
        ident("limit_req_zone", zone)?;
    }
    if let Some(size) = &spec.client_max_body_size {
        safe("client_max_body_size", size)?;
    }
    for field in [
        ("proxy_connect_timeout", &spec.proxy_connect_timeout),
        ("proxy_read_timeout", &spec.proxy_read_timeout),
        ("proxy_send_timeout", &spec.proxy_send_timeout),
        ("proxy_cache_valid", &spec.proxy_cache_valid),
    ] {
        if let Some(value) = field.1 {
            safe(field.0, value)?;
        }
    }
    if let Some(zone) = &spec.proxy_cache {
        ident("proxy_cache", zone)?;
    }
    for cidr in &spec.allow {
        safe("allow", cidr)?;
    }
    for cidr in &spec.deny {
        safe("deny", cidr)?;
    }
    if let Some(realm) = &spec.auth_basic {
        safe("auth_basic", realm)?;
    }
    if let Some(file) = &spec.auth_basic_file {
        ident("auth_basic_file", file)?;
    }
    if let Some(uri) = &spec.auth_request {
        safe("auth_request", uri)?;
    }
    for header in &spec.headers {
        render_header("headers", header)?;
    }
    if let Some(cors) = &spec.cors {
        safe("cors.allow_origin", &cors.allow_origin)?;
        safe("cors.allow_methods", &cors.allow_methods)?;
        safe("cors.allow_headers", &cors.allow_headers)?;
    }
    for rewrite in &spec.rewrites {
        safe("rewrites.pattern", &rewrite.pattern)?;
        safe("rewrites.replacement", &rewrite.replacement)?;
        if let Some(flag) = &rewrite.flag {
            if !matches!(flag.as_str(), "last" | "break" | "redirect" | "permanent") {
                return Err(invalid(format!("rewrites.flag: unknown '{flag}'")));
            }
        }
    }
    match spec.target.kind.as_str() {
        "upstream" => {}
        "proxy_pass" => {
            safe_proxy_pass(spec.target.proxy_pass.as_deref().unwrap_or(""))?;
        }
        "static" => {
            safe_path("target.root", spec.target.root.as_deref().unwrap_or(""))?;
        }
        "return" => {
            let status = spec.target.status.unwrap_or(404);
            if !(200..=599).contains(&status) {
                return Err(invalid("target.status: must be 200-599"));
            }
            safe(
                "target.body_or_url",
                spec.target.body_or_url.as_deref().unwrap_or(""),
            )?;
        }
        "redirect" => {
            let code = spec.target.redirect_code.unwrap_or(301);
            if ![301, 302, 307, 308].contains(&code) {
                return Err(invalid(
                    "target.redirect_code: must be 301, 302, 307 or 308",
                ));
            }
            safe(
                "target.body_or_url",
                spec.target.body_or_url.as_deref().unwrap_or(""),
            )?;
        }
        other => return Err(invalid(format!("target.kind: unknown '{other}'"))),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::validate_route_template;

    #[test]
    fn default_spec_compiles_and_validates() {
        let (body, upstream) = compile_route_spec(&RouteTemplateSpec::default()).unwrap();
        assert!(upstream.is_none());
        validate_route_template(&body).unwrap();
        assert!(body.contains("proxy_pass http://{{ upstream_name }};"));
        assert!(body.contains("proxy_read_timeout 60s;"));
        assert!(body.contains("proxy_buffering off;"));
    }

    #[test]
    fn compiles_custom_upstream_and_security_fields() {
        let mut spec = RouteTemplateSpec::default();
        spec.upstream.algorithm = "least_conn".into();
        spec.upstream.keepalive = 32;
        spec.upstream.servers.push(UpstreamServerSpec {
            address: "app:8080".into(),
            weight: 2,
            ..Default::default()
        });
        spec.limit_req_zone = Some("nginz_per_ip".into());
        spec.limit_req_burst = Some(10);
        spec.proxy_cache = Some("nginz_cache".into());
        spec.proxy_cache_valid = Some("10m".into());
        spec.allow.push("10.0.0.0/8".into());
        spec.websocket = true;
        spec.cors = Some(CorsSpec::default());
        spec.headers.push(HeaderSpec {
            name: "X-Frame-Options".into(),
            value: "DENY".into(),
            always: true,
        });

        let (body, upstream) = compile_route_spec(&spec).unwrap();
        validate_route_template(&body).unwrap();
        assert!(body.contains("limit_req zone=nginz_per_ip burst=10 nodelay;"));
        assert!(body.contains("proxy_cache nginz_cache;"));
        assert!(body.contains("allow 10.0.0.0/8;"));
        assert!(body.contains("deny all;"));
        assert!(body.contains("add_header X-Frame-Options \"DENY\" always;"));
        let upstream = upstream.unwrap();
        assert!(upstream.contains("least_conn;"));
        assert!(upstream.contains("server app:8080 weight=2;"));
        assert!(upstream.contains("keepalive 32;"));
    }

    #[test]
    fn rejects_injection_and_bad_targets() {
        let mut spec = RouteTemplateSpec::default();
        spec.target.kind = "static".into();
        spec.target.root = Some("/; return 200".into());
        assert!(compile_route_spec(&spec).is_err());

        let mut spec = RouteTemplateSpec::default();
        spec.target.kind = "proxy_pass".into();
        spec.target.proxy_pass = Some("http://evil; bad".into());
        assert!(compile_route_spec(&spec).is_err());

        let mut spec = RouteTemplateSpec::default();
        spec.upstream.servers.push(UpstreamServerSpec {
            address: "bad host:80".into(),
            ..Default::default()
        });
        assert!(compile_route_spec(&spec).is_err());
    }
}
