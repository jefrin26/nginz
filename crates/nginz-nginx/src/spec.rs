//! Structured specification for the GUI config builder, plus the compiler that
//! turns it into a Minijinja nginx config template.
//!
//! The spec is the single source of truth for GUI-created templates: the
//! browser edits typed JSON, the server compiles and validates it, and both
//! the generated Minijinja body and the spec are saved on the config volume.

use crate::templates::TemplateError;
use nginz_domain::{validate_host, validate_slug};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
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

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TemplateSpec {
    #[serde(default = "default_spec_version")]
    pub version: u32,
    #[serde(default)]
    pub basics: BasicsSpec,
    #[serde(default)]
    pub upstreams: Vec<UpstreamSpec>,
    #[serde(default)]
    pub servers: Vec<ServerSpec>,
    #[serde(default)]
    pub security: SecuritySpec,
    #[serde(default)]
    pub performance: PerformanceSpec,
    #[serde(default)]
    pub advanced: AdvancedSpec,
}

fn default_spec_version() -> u32 {
    1
}

impl Default for TemplateSpec {
    fn default() -> Self {
        Self {
            version: 1,
            basics: BasicsSpec::default(),
            upstreams: Vec::new(),
            servers: Vec::new(),
            security: SecuritySpec::default(),
            performance: PerformanceSpec::default(),
            advanced: AdvancedSpec::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct BasicsSpec {
    /// Preset used to seed the wizard in the UI (informational).
    #[serde(default = "default_preset")]
    pub preset: String,
    /// Include the dynamic `dispatch` map/console so labelled Podman routes work.
    #[serde(default = "default_true")]
    pub include_dynamic_routes: bool,
    #[serde(default = "default_u16_fn")]
    pub dynamic_listen_port: u16,
    #[serde(default = "default_body_size")]
    pub client_max_body_size: String,
    #[serde(default = "default_keepalive")]
    pub keepalive_timeout: u16,
    #[serde(default = "default_true")]
    pub sendfile: bool,
    #[serde(default = "default_true")]
    pub tcp_nopush: bool,
    #[serde(default)]
    pub server_tokens: bool,
    #[serde(default = "default_true")]
    pub gzip: bool,
    #[serde(default = "default_gzip_level")]
    pub gzip_level: u8,
}

fn default_preset() -> String {
    "reverse_proxy".into()
}
fn default_u16_fn() -> u16 {
    8080
}
fn default_body_size() -> String {
    "16m".into()
}
fn default_keepalive() -> u16 {
    65
}
fn default_gzip_level() -> u8 {
    6
}

impl Default for BasicsSpec {
    fn default() -> Self {
        Self {
            preset: "reverse_proxy".into(),
            include_dynamic_routes: true,
            dynamic_listen_port: 8080,
            client_max_body_size: default_body_size(),
            keepalive_timeout: default_keepalive(),
            sendfile: true,
            tcp_nopush: true,
            server_tokens: false,
            gzip: true,
            gzip_level: default_gzip_level(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct UpstreamSpec {
    #[serde(default)]
    pub name: String,
    /// `round_robin` | `least_conn` | `ip_hash` | `hash`
    #[serde(default = "default_algorithm")]
    pub algorithm: String,
    #[serde(default)]
    pub hash_key: Option<String>,
    #[serde(default)]
    pub keepalive: u32,
    #[serde(default)]
    pub resolver: Option<String>,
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

fn default_algorithm() -> String {
    "round_robin".into()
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
pub struct ServerSpec {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub listen_ports: Vec<u16>,
    #[serde(default)]
    pub server_names: Vec<String>,
    #[serde(default)]
    pub http2: bool,
    #[serde(default)]
    pub default_server: bool,
    #[serde(default)]
    pub client_max_body_size: Option<String>,
    #[serde(default)]
    pub access_log: Option<String>,
    #[serde(default)]
    pub error_log: Option<String>,
    #[serde(default)]
    pub tls: Option<TlsSpec>,
    #[serde(default)]
    pub locations: Vec<LocationSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TlsSpec {
    #[serde(default)]
    pub cert: String,
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub protocols: Vec<String>,
    #[serde(default)]
    pub ciphers: Option<String>,
    #[serde(default = "default_true")]
    pub hsts: bool,
    #[serde(default = "default_hsts_age")]
    pub hsts_max_age: u32,
    #[serde(default)]
    pub redirect_http: bool,
    #[serde(default = "default_redirect_port")]
    pub redirect_from_port: u16,
}

fn default_hsts_age() -> u32 {
    31_536_000
}
fn default_redirect_port() -> u16 {
    80
}

impl Default for TlsSpec {
    fn default() -> Self {
        Self {
            cert: String::new(),
            key: String::new(),
            protocols: vec!["TLSv1.2".into(), "TLSv1.3".into()],
            ciphers: None,
            hsts: true,
            hsts_max_age: default_hsts_age(),
            redirect_http: false,
            redirect_from_port: default_redirect_port(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LocationSpec {
    /// Request path or regex.
    #[serde(default = "default_slash")]
    pub path: String,
    /// `prefix` | `exact` | `prefix_priority` | `regex` | `regex_ci`
    #[serde(default = "default_modifier")]
    pub modifier: String,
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
    #[serde(default)]
    pub proxy_buffering: Option<bool>,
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

fn default_modifier() -> String {
    "prefix".into()
}
fn default_slash() -> String {
    "/".into()
}

impl Default for LocationSpec {
    fn default() -> Self {
        Self {
            path: default_slash(),
            modifier: "prefix".into(),
            target: TargetSpec::default(),
            proxy_headers: ProxyHeadersSpec::default(),
            proxy_connect_timeout: None,
            proxy_read_timeout: None,
            proxy_send_timeout: None,
            proxy_buffering: None,
            proxy_cache: None,
            proxy_cache_valid: None,
            websocket: false,
            limit_req_zone: None,
            limit_req_burst: None,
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
pub struct TargetSpec {
    /// `upstream` | `proxy_pass` | `static` | `return` | `redirect`
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub upstream: Option<String>,
    #[serde(default)]
    pub proxy_pass: Option<String>,
    #[serde(default)]
    pub root: Option<String>,
    #[serde(default)]
    pub try_files: Option<String>,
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
    #[serde(default = "default_true")]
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

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SecuritySpec {
    #[serde(default)]
    pub rate_limit_zones: Vec<RateLimitZoneSpec>,
    #[serde(default)]
    pub conn_limit_zones: Vec<ConnLimitZoneSpec>,
    #[serde(default)]
    pub allow: Vec<String>,
    #[serde(default)]
    pub deny: Vec<String>,
    #[serde(default)]
    pub headers: Vec<HeaderSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RateLimitZoneSpec {
    #[serde(default)]
    pub name: String,
    /// e.g. `10r/s`, `1m/s`
    #[serde(default = "default_rate")]
    pub rate: String,
    #[serde(default = "default_rate_key")]
    pub key: String,
}

fn default_rate_key() -> String {
    "$binary_remote_addr".into()
}
fn default_rate() -> String {
    "10r/s".into()
}

impl Default for RateLimitZoneSpec {
    fn default() -> Self {
        Self {
            name: String::new(),
            rate: default_rate(),
            key: "$binary_remote_addr".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ConnLimitZoneSpec {
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_conn_key")]
    pub key: String,
    #[serde(default = "default_u32_fn")]
    pub max: u32,
}

fn default_conn_key() -> String {
    "$binary_remote_addr".into()
}
fn default_u32_fn() -> u32 {
    20
}

impl Default for ConnLimitZoneSpec {
    fn default() -> Self {
        Self {
            name: String::new(),
            key: default_conn_key(),
            max: default_u32_fn(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PerformanceSpec {
    #[serde(default)]
    pub cache_zones: Vec<CacheZoneSpec>,
    #[serde(default)]
    pub gzip_types: Vec<String>,
    #[serde(default)]
    pub log_formats: Vec<LogFormatSpec>,
    #[serde(default)]
    pub access_log_format: Option<String>,
    #[serde(default)]
    pub maps: Vec<MapSpec>,
    #[serde(default)]
    pub geos: Vec<GeoSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CacheZoneSpec {
    #[serde(default)]
    pub name: String,
    /// Must be under `/tmp/` because nginz runs as uid 10001.
    #[serde(default = "default_cache_path")]
    pub path: String,
    #[serde(default = "default_cache_size")]
    pub max_size: String,
    #[serde(default = "default_cache_inactive")]
    pub inactive: String,
}

fn default_cache_path() -> String {
    "/tmp/nginz_cache".into()
}
fn default_cache_size() -> String {
    "100m".into()
}
fn default_cache_inactive() -> String {
    "60m".into()
}

impl Default for CacheZoneSpec {
    fn default() -> Self {
        Self {
            name: String::new(),
            path: default_cache_path(),
            max_size: default_cache_size(),
            inactive: default_cache_inactive(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LogFormatSpec {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub format: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MapSpec {
    #[serde(default)]
    pub variable: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub default: Option<String>,
    #[serde(default)]
    pub entries: Vec<MapEntrySpec>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MapEntrySpec {
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub value: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct GeoSpec {
    #[serde(default)]
    pub variable: String,
    #[serde(default)]
    pub default: Option<String>,
    #[serde(default)]
    pub entries: Vec<MapEntrySpec>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AdvancedSpec {
    #[serde(default)]
    pub resolver: Option<String>,
    /// Verbatim http-level nginx directives (admin escape hatch).
    #[serde(default)]
    pub raw_http_snippets: Vec<String>,
}

/// Validate and compile a structured spec into a self-contained Minijinja
/// template. The result is suitable for `validate_template` and `TemplateStore`.
pub fn compile_spec(spec: &TemplateSpec) -> Result<String, TemplateError> {
    validate_spec(spec)?;
    let mut out = String::new();
    out.push_str("# nginz GUI-generated template (spec v1)\n");
    out.push_str(&format!(
        "# preset: {}\n\n",
        safe("basics.preset", &spec.basics.preset)?
    ));

    let basics = &spec.basics;
    out.push_str("sendfile ");
    out.push_str(bool_str(basics.sendfile));
    out.push_str(";\ntcp_nopush ");
    out.push_str(bool_str(basics.tcp_nopush));
    out.push_str(";\nkeepalive_timeout ");
    out.push_str(&basics.keepalive_timeout.to_string());
    out.push_str("s;\nclient_max_body_size ");
    out.push_str(&safe(
        "basics.client_max_body_size",
        &basics.client_max_body_size,
    )?);
    out.push_str(";\nserver_tokens ");
    out.push_str(bool_str(basics.server_tokens));
    out.push_str(";\n");
    if basics.gzip {
        out.push_str(&format!("gzip on;\ngzip_level {};\n", basics.gzip_level));
        if !spec.performance.gzip_types.is_empty() {
            let types = spec
                .performance
                .gzip_types
                .iter()
                .map(|t| safe("performance.gzip_types", t))
                .collect::<Result<Vec<_>, _>>()?;
            out.push_str(&format!("gzip_types {};\n", types.join(" ")));
        }
    }
    if let Some(resolver) = &spec.advanced.resolver {
        out.push_str(&format!(
            "resolver {};\n",
            safe("advanced.resolver", resolver)?
        ));
    }

    for zone in &spec.security.rate_limit_zones {
        out.push_str(&format!(
            "limit_req_zone {} zone={}:10m rate={};\n",
            safe("security.rate_limit_zones.key", &zone.key)?,
            ident("security.rate_limit_zones.name", &zone.name)?,
            safe("security.rate_limit_zones.rate", &zone.rate)?
        ));
    }
    for zone in &spec.security.conn_limit_zones {
        out.push_str(&format!(
            "limit_conn_zone {} zone={}:10m;\n",
            safe("security.conn_limit_zones.key", &zone.key)?,
            ident("security.conn_limit_zones.name", &zone.name)?
        ));
    }
    for zone in &spec.performance.cache_zones {
        out.push_str(&format!(
            "proxy_cache_path {} levels=1:2 keys_zone={}:10m max_size={} inactive={} use_temp_path=off;\n",
            safe_cache_path(&zone.path)?,
            ident("performance.cache_zones.name", &zone.name)?,
            safe("performance.cache_zones.max_size", &zone.max_size)?,
            safe("performance.cache_zones.inactive", &zone.inactive)?
        ));
    }
    for format in &spec.performance.log_formats {
        out.push_str(&format!(
            "log_format {} {};\n",
            ident("performance.log_formats.name", &format.name)?,
            safe("performance.log_formats.format", &format.format)?
        ));
    }
    for map in &spec.performance.maps {
        out.push_str(&format!(
            "map {} ${} {{\n",
            safe("performance.maps.source", &map.source)?,
            ident("performance.maps.variable", &map.variable)?
        ));
        if let Some(default) = &map.default {
            out.push_str(&format!(
                "    default {};\n",
                safe("performance.maps.default", default)?
            ));
        }
        for entry in &map.entries {
            out.push_str(&format!(
                "    {} {};\n",
                safe("performance.maps.entries.key", &entry.key)?,
                safe("performance.maps.entries.value", &entry.value)?
            ));
        }
        out.push_str("}\n");
    }
    for geo in &spec.performance.geos {
        out.push_str(&format!(
            "geo ${} {{\n",
            ident("performance.geos.variable", &geo.variable)?
        ));
        if let Some(default) = &geo.default {
            out.push_str(&format!(
                "    default {};\n",
                safe("performance.geos.default", default)?
            ));
        }
        for entry in &geo.entries {
            out.push_str(&format!(
                "    {} {};\n",
                safe("performance.geos.entries.key", &entry.key)?,
                safe("performance.geos.entries.value", &entry.value)?
            ));
        }
        out.push_str("}\n");
    }
    for cidr in &spec.security.allow {
        out.push_str(&format!("allow {};\n", safe("security.allow", cidr)?));
    }
    for cidr in &spec.security.deny {
        out.push_str(&format!("deny {};\n", safe("security.deny", cidr)?));
    }
    for header in &spec.security.headers {
        out.push_str(&render_header("security.headers", header)?);
    }
    for snippet in &spec.advanced.raw_http_snippets {
        let snippet = safe_snippet(snippet)?;
        out.push_str(&snippet);
        if !snippet.ends_with('\n') {
            out.push('\n');
        }
    }
    out.push('\n');

    if basics.include_dynamic_routes {
        out.push_str("# Dynamic label-discovered routes\n");
        out.push_str("{% for entry in dispatch %}\n");
        out.push_str("upstream {{ entry.upstream_name }} {\n    server {{ entry.upstream }};\n}\n");
        out.push_str("{% endfor %}\n\n");
        out.push_str("map \"$nginz_forwarded_port|$host|$request_uri\" $nginz_upstream {\n    default \"\";\n");
        out.push_str("{% for entry in dispatch %}    ~^{{ entry.pattern }}{{ entry.suffix }} {{ entry.upstream_name }};\n{% endfor %}\n}\n\n");
        out.push_str(&format!(
            "server {{\n    listen {} default_server;\n    server_name _;\n    if ($nginz_upstream = \"\") {{ return 404; }}\n    location / {{\n        proxy_pass http://$nginz_upstream;\n        proxy_http_version 1.1;\n        proxy_set_header Host $host;\n        proxy_set_header X-Real-IP $remote_addr;\n        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;\n        proxy_set_header X-Forwarded-Proto $forwarded_proto;\n        proxy_set_header X-Forwarded-Port $nginz_forwarded_port;\n        proxy_set_header X-Forwarded-Host $host;\n        proxy_set_header Upgrade $http_upgrade;\n        proxy_set_header Connection $connection_upgrade;\n        proxy_read_timeout 60s;\n        proxy_buffering off;\n    }}\n}}\n\n",
            basics.dynamic_listen_port
        ));
    }

    for upstream in &spec.upstreams {
        out.push_str(&render_upstream(upstream)?);
        out.push('\n');
    }
    for server in &spec.servers {
        out.push_str(&render_server(server, &spec.performance.access_log_format)?);
        out.push('\n');
    }
    Ok(out)
}

fn bool_str(value: bool) -> &'static str {
    if value {
        "on"
    } else {
        "off"
    }
}

fn render_upstream(upstream: &UpstreamSpec) -> Result<String, TemplateError> {
    let name = ident("upstreams.name", &upstream.name)?;
    let mut out = format!("upstream {name} {{\n");
    match upstream.algorithm.as_str() {
        "round_robin" | "" => {}
        "least_conn" => out.push_str("    least_conn;\n"),
        "ip_hash" => out.push_str("    ip_hash;\n"),
        "hash" => out.push_str(&format!(
            "    hash {} consistent;\n",
            safe(
                "upstreams.hash_key",
                upstream.hash_key.as_deref().unwrap_or("$remote_addr")
            )?
        )),
        other => return Err(invalid(format!("upstreams.algorithm: unknown '{other}'"))),
    }
    for server in &upstream.servers {
        let address = safe_address("upstreams.servers.address", &server.address)?;
        out.push_str(&format!("    server {address}"));
        if server.weight != 1 {
            out.push_str(&format!(" weight={}", server.weight));
        }
        if server.max_fails != 1 || server.fail_timeout != "10s" {
            out.push_str(&format!(
                " max_fails={} fail_timeout={}",
                server.max_fails,
                safe("upstreams.servers.fail_timeout", &server.fail_timeout)?
            ));
        }
        if server.backup {
            out.push_str(" backup");
        }
        if server.down {
            out.push_str(" down");
        }
        out.push_str(";\n");
    }
    if upstream.keepalive > 0 {
        out.push_str(&format!("    keepalive {};\n", upstream.keepalive));
    }
    if let Some(resolver) = &upstream.resolver {
        out.push_str(&format!(
            "    resolver {};\n",
            safe("upstreams.resolver", resolver)?
        ));
    }
    out.push_str("}\n");
    Ok(out)
}

fn render_server(
    server: &ServerSpec,
    default_access_format: &Option<String>,
) -> Result<String, TemplateError> {
    let field = format!("servers[{}]", server.name);
    let mut out = String::new();
    if let Some(tls) = &server.tls {
        let cert = file_name("tls.cert", &tls.cert)?;
        let key = file_name("tls.key", &tls.key)?;
        let names = server_names(&field, &server.server_names)?;
        if tls.redirect_http {
            out.push_str(&format!(
                "server {{\n    listen {};\n    server_name {};\n    return 301 https://$host$request_uri;\n}}\n\n",
                port("tls.redirect_from_port", tls.redirect_from_port)?,
                names
            ));
        }
        out.push_str("server {\n");
        for listen_port in &server.listen_ports {
            let p = port("listen_ports", *listen_port)?;
            out.push_str(&format!(
                "    listen {p} ssl{}{};\n",
                if server.default_server {
                    " default_server"
                } else {
                    ""
                },
                if server.http2 { " http2" } else { "" }
            ));
        }
        out.push_str(&format!("    server_name {names};\n"));
        out.push_str(&format!("    ssl_certificate /config/certs/{cert};\n"));
        out.push_str(&format!("    ssl_certificate_key /config/certs/{key};\n"));
        if !tls.protocols.is_empty() {
            let protocols = tls
                .protocols
                .iter()
                .map(|p| safe("tls.protocols", p))
                .collect::<Result<Vec<_>, _>>()?;
            out.push_str(&format!("    ssl_protocols {};\n", protocols.join(" ")));
        }
        if let Some(ciphers) = &tls.ciphers {
            out.push_str(&format!(
                "    ssl_ciphers {};\n",
                safe("tls.ciphers", ciphers)?
            ));
            out.push_str("    ssl_prefer_server_ciphers on;\n");
        }
        if tls.hsts {
            out.push_str(&format!(
                "    add_header Strict-Transport-Security \"max-age={}\" always;\n",
                tls.hsts_max_age
            ));
        }
    } else {
        out.push_str("server {\n");
        for listen_port in &server.listen_ports {
            let p = port("listen_ports", *listen_port)?;
            out.push_str(&format!(
                "    listen {p}{}{};\n",
                if server.default_server {
                    " default_server"
                } else {
                    ""
                },
                if server.http2 { " http2" } else { "" }
            ));
        }
        let names = server_names(&field, &server.server_names)?;
        out.push_str(&format!("    server_name {names};\n"));
    }
    if let Some(size) = &server.client_max_body_size {
        out.push_str(&format!(
            "    client_max_body_size {};\n",
            safe("client_max_body_size", size)?
        ));
    }
    match &server.access_log {
        Some(target) => out.push_str(&format!(
            "    access_log {};\n",
            safe("access_log", target)?
        )),
        None => match default_access_format {
            Some(format) => out.push_str(&format!(
                "    access_log /dev/stdout {};\n",
                ident("performance.access_log_format", format)?
            )),
            None => {}
        },
    }
    if let Some(target) = &server.error_log {
        out.push_str(&format!("    error_log {};\n", safe("error_log", target)?));
    }
    for location in &server.locations {
        out.push_str(&render_location(location)?);
    }
    out.push_str("}\n");
    Ok(out)
}

fn server_names(field: &str, names: &[String]) -> Result<String, TemplateError> {
    if names.is_empty() {
        return Ok("_".to_string());
    }
    let mut out = Vec::new();
    for name in names {
        if name == "_" {
            out.push("_".to_string());
            continue;
        }
        validate_host(name)
            .map_err(|error| invalid(format!("{field}.server_names: {}", error.message)))?;
        out.push(safe("server_names", name)?);
    }
    Ok(out.join(" "))
}

fn render_location(location: &LocationSpec) -> Result<String, TemplateError> {
    let path = safe_location_path(&location.path)?;
    let modifier = match location.modifier.as_str() {
        "prefix" | "" => String::new(),
        "exact" => "= ".to_string(),
        "prefix_priority" => "^~ ".to_string(),
        "regex" => "~ ".to_string(),
        "regex_ci" => "~* ".to_string(),
        other => return Err(invalid(format!("locations.modifier: unknown '{other}'"))),
    };
    let mut out = format!("    location {modifier}{path} {{\n");
    for cidr in &location.allow {
        out.push_str(&format!(
            "        allow {};\n",
            safe("locations.allow", cidr)?
        ));
    }
    for cidr in &location.deny {
        out.push_str(&format!(
            "        deny {};\n",
            safe("locations.deny", cidr)?
        ));
    }
    if let Some(realm) = &location.auth_basic {
        out.push_str(&format!(
            "        auth_basic \"{}\";\n",
            safe("locations.auth_basic", realm)?
        ));
    }
    if let Some(file) = &location.auth_basic_file {
        out.push_str(&format!(
            "        auth_basic_user_file /config/auth/{};\n",
            file_name("locations.auth_basic_file", file)?
        ));
    }
    if let Some(uri) = &location.auth_request {
        out.push_str(&format!(
            "        auth_request {};\n",
            safe("locations.auth_request", uri)?
        ));
    }
    if let Some(zone) = &location.limit_req_zone {
        out.push_str(&format!(
            "        limit_req zone={}{} nodelay;\n",
            ident("locations.limit_req_zone", zone)?,
            match location.limit_req_burst {
                Some(burst) => format!(" burst={burst}"),
                None => String::new(),
            }
        ));
    }
    match location.target.kind.as_str() {
        "upstream" => out.push_str(&format!(
            "        proxy_pass http://{};\n",
            ident(
                "locations.target.upstream",
                location.target.upstream.as_deref().unwrap_or("")
            )?
        )),
        "proxy_pass" => out.push_str(&format!(
            "        proxy_pass {};\n",
            safe_proxy_pass(location.target.proxy_pass.as_deref().unwrap_or(""))?
        )),
        "static" => {
            out.push_str(&format!(
                "        root {};\n",
                safe_path(
                    "locations.target.root",
                    location.target.root.as_deref().unwrap_or("")
                )?
            ));
            if let Some(try_files) = &location.target.try_files {
                out.push_str(&format!(
                    "        try_files {};\n",
                    safe("locations.target.try_files", try_files)?
                ));
            }
        }
        "return" => {
            let status = location.target.status.unwrap_or(404);
            if !(200..=599).contains(&status) {
                return Err(invalid("locations.target.status: must be 200-599"));
            }
            let text = location.target.body_or_url.as_deref().unwrap_or("");
            out.push_str(&format!(
                "        return {status} \"{}\";\n",
                safe("locations.target.body_or_url", text)?
            ));
        }
        "redirect" => {
            let code = location.target.redirect_code.unwrap_or(301);
            if ![301, 302, 307, 308].contains(&code) {
                return Err(invalid(
                    "locations.target.redirect_code: must be 301, 302, 307 or 308",
                ));
            }
            out.push_str(&format!(
                "        return {code} {};\n",
                safe(
                    "locations.target.body_or_url",
                    location.target.body_or_url.as_deref().unwrap_or("")
                )?
            ));
        }
        other => return Err(invalid(format!("locations.target.kind: unknown '{other}'"))),
    }
    let headers = &location.proxy_headers;
    if headers.host {
        out.push_str("        proxy_set_header Host $host;\n");
    }
    if headers.real_ip {
        out.push_str("        proxy_set_header X-Real-IP $remote_addr;\n");
    }
    if headers.forwarded {
        out.push_str("        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;\n");
        out.push_str("        proxy_set_header X-Forwarded-Proto $forwarded_proto;\n");
        out.push_str("        proxy_set_header X-Forwarded-Port $nginz_forwarded_port;\n");
        out.push_str("        proxy_set_header X-Forwarded-Host $host;\n");
    }
    if headers.upgrade || location.websocket {
        out.push_str("        proxy_http_version 1.1;\n");
        out.push_str("        proxy_set_header Upgrade $http_upgrade;\n");
        out.push_str("        proxy_set_header Connection $connection_upgrade;\n");
    }
    if let Some(value) = &location.proxy_connect_timeout {
        out.push_str(&format!(
            "        proxy_connect_timeout {};\n",
            safe("proxy_connect_timeout", value)?
        ));
    }
    if let Some(value) = &location.proxy_read_timeout {
        out.push_str(&format!(
            "        proxy_read_timeout {};\n",
            safe("proxy_read_timeout", value)?
        ));
    }
    if let Some(value) = &location.proxy_send_timeout {
        out.push_str(&format!(
            "        proxy_send_timeout {};\n",
            safe("proxy_send_timeout", value)?
        ));
    }
    if let Some(buffering) = location.proxy_buffering {
        out.push_str(&format!(
            "        proxy_buffering {};\n",
            bool_str(buffering)
        ));
    }
    if let Some(zone) = &location.proxy_cache {
        out.push_str(&format!(
            "        proxy_cache {};\n",
            ident("locations.proxy_cache", zone)?
        ));
        if let Some(valid) = &location.proxy_cache_valid {
            out.push_str(&format!(
                "        proxy_cache_valid {};\n",
                safe("locations.proxy_cache_valid", valid)?
            ));
        }
    }
    for rewrite in &location.rewrites {
        out.push_str(&format!(
            "        rewrite \"{}\" \"{}\"{};\n",
            safe("locations.rewrites.pattern", &rewrite.pattern)?,
            safe("locations.rewrites.replacement", &rewrite.replacement)?,
            match rewrite.flag.as_deref() {
                Some(flag @ ("last" | "break" | "redirect" | "permanent")) => format!(" {flag}"),
                Some(other) =>
                    return Err(invalid(format!(
                        "locations.rewrites.flag: unknown '{other}'"
                    ))),
                None => String::new(),
            }
        ));
    }
    if let Some(cors) = &location.cors {
        out.push_str(&format!(
            "        add_header Access-Control-Allow-Origin \"{}\" always;\n",
            safe("locations.cors.allow_origin", &cors.allow_origin)?
        ));
        out.push_str(&format!(
            "        add_header Access-Control-Allow-Methods \"{}\" always;\n",
            safe("locations.cors.allow_methods", &cors.allow_methods)?
        ));
        out.push_str(&format!(
            "        add_header Access-Control-Allow-Headers \"{}\" always;\n",
            safe("locations.cors.allow_headers", &cors.allow_headers)?
        ));
    }
    for header in &location.headers {
        let line = render_header("locations.headers", header)?;
        out.push_str(&format!("        {}", line.trim_start()));
    }
    out.push_str("    }\n");
    Ok(out)
}

fn render_header(field: &str, header: &HeaderSpec) -> Result<String, TemplateError> {
    let name = safe_header_name(&header.name)?;
    let value = safe(&format!("{field}.value"), &header.value)?;
    Ok(format!(
        "add_header {name} \"{value}\"{};\n",
        if header.always { " always" } else { "" }
    ))
}

fn invalid(message: impl Into<String>) -> TemplateError {
    TemplateError::Invalid(message.into())
}

fn safe(field: &str, value: &str) -> Result<String, TemplateError> {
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

fn ident(field: &str, value: &str) -> Result<String, TemplateError> {
    validate_slug(value).map_err(|error| invalid(format!("{field}: {}", error.message)))?;
    Ok(value.to_string())
}

fn file_name(field: &str, value: &str) -> Result<String, TemplateError> {
    ident(field, value)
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

fn safe_cache_path(value: &str) -> Result<String, TemplateError> {
    let path = safe_path("performance.cache_zones.path", value)?;
    if !path.starts_with("/tmp/") {
        return Err(invalid(
            "performance.cache_zones.path: must be under /tmp/ (non-root container)",
        ));
    }
    Ok(path)
}

fn safe_location_path(value: &str) -> Result<String, TemplateError> {
    let value = safe("locations.path", value)?;
    if value.chars().any(|ch| ch.is_whitespace()) {
        return Err(invalid("locations.path: may not contain whitespace"));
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
    let value = safe("locations.target.proxy_pass", value)?;
    if !(value.starts_with("http://") || value.starts_with("https://")) {
        return Err(invalid(
            "locations.target.proxy_pass: must start with http:// or https://",
        ));
    }
    Ok(value)
}

fn safe_snippet(value: &str) -> Result<String, TemplateError> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.len() > 16_384 {
        return Err(invalid(
            "advanced.raw_http_snippets: must be 1-16384 characters",
        ));
    }
    if trimmed
        .chars()
        .any(|ch| ch.is_control() && ch != '\n' && ch != '\t')
    {
        return Err(invalid(
            "advanced.raw_http_snippets: contains a control character",
        ));
    }
    Ok(trimmed.to_string())
}

fn port(field: &str, value: u16) -> Result<u16, TemplateError> {
    if value == 0 || value == 8081 {
        return Err(invalid(format!(
            "{field}: port {value} is reserved or invalid"
        )));
    }
    Ok(value)
}

fn validate_spec(spec: &TemplateSpec) -> Result<(), TemplateError> {
    if spec.version != 1 {
        return Err(invalid("version: unsupported spec version"));
    }
    let basics = &spec.basics;
    port("basics.dynamic_listen_port", basics.dynamic_listen_port)?;
    if basics.gzip_level > 9 {
        return Err(invalid("basics.gzip_level: must be 0-9"));
    }
    if !basics.include_dynamic_routes && spec.servers.is_empty() {
        return Err(invalid(
            "servers: add at least one virtual host or enable dynamic routes",
        ));
    }

    let mut upstream_names = HashSet::new();
    for upstream in &spec.upstreams {
        let name = ident("upstreams.name", &upstream.name)?;
        if !upstream_names.insert(name.clone()) {
            return Err(invalid(format!("upstreams.name: duplicate '{name}'")));
        }
        if upstream.servers.is_empty() {
            return Err(invalid(format!(
                "upstreams[{}].servers: add at least one server",
                upstream.name
            )));
        }
        for server in &upstream.servers {
            safe_address("upstreams.servers.address", &server.address)?;
            safe("upstreams.servers.fail_timeout", &server.fail_timeout)?;
        }
    }

    let rate_zones: HashSet<&str> = spec
        .security
        .rate_limit_zones
        .iter()
        .map(|zone| zone.name.as_str())
        .collect();
    for zone in &spec.security.rate_limit_zones {
        ident("security.rate_limit_zones.name", &zone.name)?;
        safe("security.rate_limit_zones.rate", &zone.rate)?;
        safe("security.rate_limit_zones.key", &zone.key)?;
    }
    for zone in &spec.security.conn_limit_zones {
        ident("security.conn_limit_zones.name", &zone.name)?;
        safe("security.conn_limit_zones.key", &zone.key)?;
    }
    for cidr in &spec.security.allow {
        safe("security.allow", cidr)?;
    }
    for cidr in &spec.security.deny {
        safe("security.deny", cidr)?;
    }
    for header in &spec.security.headers {
        render_header("security.headers", header)?;
    }

    let cache_zones: HashSet<&str> = spec
        .performance
        .cache_zones
        .iter()
        .map(|zone| zone.name.as_str())
        .collect();
    for zone in &spec.performance.cache_zones {
        ident("performance.cache_zones.name", &zone.name)?;
        safe_cache_path(&zone.path)?;
        safe("performance.cache_zones.max_size", &zone.max_size)?;
        safe("performance.cache_zones.inactive", &zone.inactive)?;
    }
    let log_formats: HashSet<&str> = spec
        .performance
        .log_formats
        .iter()
        .map(|format| format.name.as_str())
        .collect();
    for format in &spec.performance.log_formats {
        ident("performance.log_formats.name", &format.name)?;
        safe("performance.log_formats.format", &format.format)?;
    }
    if let Some(format) = &spec.performance.access_log_format {
        if !log_formats.contains(format.as_str()) {
            return Err(invalid(format!(
                "performance.access_log_format: unknown log format '{format}'"
            )));
        }
    }
    for map in &spec.performance.maps {
        ident("performance.maps.variable", &map.variable)?;
        safe("performance.maps.source", &map.source)?;
    }
    for geo in &spec.performance.geos {
        ident("performance.geos.variable", &geo.variable)?;
    }

    let mut default_ports = HashSet::new();
    if basics.include_dynamic_routes {
        default_ports.insert(basics.dynamic_listen_port);
    }
    for server in &spec.servers {
        if server.listen_ports.is_empty() {
            return Err(invalid(format!(
                "servers[{}].listen_ports: add a port",
                server.name
            )));
        }
        server_names(&format!("servers[{}]", server.name), &server.server_names)?;
        for &listen_port in &server.listen_ports {
            port("listen_ports", listen_port)?;
            if server.default_server && !default_ports.insert(listen_port) {
                return Err(invalid(format!(
                    "servers[{}].default_server: port {listen_port} already has a default server",
                    server.name
                )));
            }
        }
        if let Some(tls) = &server.tls {
            file_name("tls.cert", &tls.cert)?;
            file_name("tls.key", &tls.key)?;
            port("tls.redirect_from_port", tls.redirect_from_port)?;
            for protocol in &tls.protocols {
                safe("tls.protocols", protocol)?;
            }
        }
        for location in &server.locations {
            validate_location(location, &upstream_names, &rate_zones, &cache_zones)?;
        }
    }

    if let Some(resolver) = &spec.advanced.resolver {
        safe("advanced.resolver", resolver)?;
    }
    for snippet in &spec.advanced.raw_http_snippets {
        safe_snippet(snippet)?;
    }
    Ok(())
}

fn validate_location(
    location: &LocationSpec,
    upstreams: &HashSet<String>,
    rate_zones: &HashSet<&str>,
    cache_zones: &HashSet<&str>,
) -> Result<(), TemplateError> {
    safe_location_path(&location.path)?;
    match location.modifier.as_str() {
        "prefix" | "" | "exact" | "prefix_priority" | "regex" | "regex_ci" => {}
        other => return Err(invalid(format!("locations.modifier: unknown '{other}'"))),
    }
    match location.target.kind.as_str() {
        "upstream" => {
            let name = location.target.upstream.as_deref().unwrap_or("");
            let name = ident("locations.target.upstream", name)?;
            if !upstreams.contains(&name) {
                return Err(invalid(format!(
                    "locations.target.upstream: upstream '{name}' is not defined"
                )));
            }
        }
        "proxy_pass" => {
            safe_proxy_pass(location.target.proxy_pass.as_deref().unwrap_or(""))?;
        }
        "static" => {
            safe_path(
                "locations.target.root",
                location.target.root.as_deref().unwrap_or(""),
            )?;
        }
        "return" => {
            let status = location.target.status.unwrap_or(404);
            if !(200..=599).contains(&status) {
                return Err(invalid("locations.target.status: must be 200-599"));
            }
            safe(
                "locations.target.body_or_url",
                location.target.body_or_url.as_deref().unwrap_or(""),
            )?;
        }
        "redirect" => {
            let code = location.target.redirect_code.unwrap_or(301);
            if ![301, 302, 307, 308].contains(&code) {
                return Err(invalid(
                    "locations.target.redirect_code: must be 301, 302, 307 or 308",
                ));
            }
            safe(
                "locations.target.body_or_url",
                location.target.body_or_url.as_deref().unwrap_or(""),
            )?;
        }
        other => return Err(invalid(format!("locations.target.kind: unknown '{other}'"))),
    }
    for key in [
        "proxy_connect_timeout",
        "proxy_read_timeout",
        "proxy_send_timeout",
    ] {
        if let Some(value) = match key {
            "proxy_connect_timeout" => &location.proxy_connect_timeout,
            "proxy_read_timeout" => &location.proxy_read_timeout,
            _ => &location.proxy_send_timeout,
        } {
            safe(key, value)?;
        }
    }
    if let Some(valid) = &location.proxy_cache_valid {
        safe("locations.proxy_cache_valid", valid)?;
    }
    if let Some(zone) = &location.limit_req_zone {
        if !rate_zones.contains(zone.as_str()) {
            return Err(invalid(format!(
                "locations.limit_req_zone: rate limit zone '{zone}' is not defined"
            )));
        }
    }
    if let Some(zone) = &location.proxy_cache {
        if !cache_zones.contains(zone.as_str()) {
            return Err(invalid(format!(
                "locations.proxy_cache: cache zone '{zone}' is not defined"
            )));
        }
    }
    for cidr in &location.allow {
        safe("locations.allow", cidr)?;
    }
    for cidr in &location.deny {
        safe("locations.deny", cidr)?;
    }
    if let Some(realm) = &location.auth_basic {
        safe("locations.auth_basic", realm)?;
    }
    if let Some(file) = &location.auth_basic_file {
        file_name("locations.auth_basic_file", file)?;
    }
    if let Some(uri) = &location.auth_request {
        safe("locations.auth_request", uri)?;
    }
    for header in &location.headers {
        render_header("locations.headers", header)?;
    }
    if let Some(cors) = &location.cors {
        safe("locations.cors.allow_origin", &cors.allow_origin)?;
        safe("locations.cors.allow_methods", &cors.allow_methods)?;
        safe("locations.cors.allow_headers", &cors.allow_headers)?;
    }
    for rewrite in &location.rewrites {
        safe("locations.rewrites.pattern", &rewrite.pattern)?;
        safe("locations.rewrites.replacement", &rewrite.replacement)?;
        if let Some(flag) = &rewrite.flag {
            if !matches!(flag.as_str(), "last" | "break" | "redirect" | "permanent") {
                return Err(invalid(format!(
                    "locations.rewrites.flag: unknown '{flag}'"
                )));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::validate_template;

    fn sample_spec() -> TemplateSpec {
        let mut spec = TemplateSpec::default();
        spec.upstreams.push(UpstreamSpec {
            name: "app_pool".into(),
            algorithm: "least_conn".into(),
            servers: vec![
                UpstreamServerSpec {
                    address: "app:8080".into(),
                    ..Default::default()
                },
                UpstreamServerSpec {
                    address: "app2:8080".into(),
                    weight: 2,
                    backup: true,
                    ..Default::default()
                },
            ],
            keepalive: 32,
            ..Default::default()
        });
        spec.security.rate_limit_zones.push(RateLimitZoneSpec {
            name: "per_ip".into(),
            ..Default::default()
        });
        spec.performance.cache_zones.push(CacheZoneSpec {
            name: "page_cache".into(),
            ..Default::default()
        });
        let mut server = ServerSpec {
            name: "public".into(),
            listen_ports: vec![8443],
            server_names: vec!["app.example.com".into()],
            tls: Some(TlsSpec {
                cert: "wildcard".into(),
                key: "wildcard".into(),
                redirect_http: true,
                ..Default::default()
            }),
            ..Default::default()
        };
        server.locations.push(LocationSpec {
            target: TargetSpec {
                kind: "upstream".into(),
                upstream: Some("app_pool".into()),
                ..Default::default()
            },
            proxy_cache: Some("page_cache".into()),
            limit_req_zone: Some("per_ip".into()),
            websocket: true,
            ..Default::default()
        });
        spec.servers.push(server);
        spec
    }

    #[test]
    fn compiles_and_validates_full_spec() {
        let body = compile_spec(&sample_spec()).unwrap();
        validate_template(&body).unwrap();
        assert!(body.contains("{% for entry in dispatch %}"));
        assert!(body.contains("upstream app_pool {"));
        assert!(body.contains("least_conn;"));
        assert!(body.contains("server app:8080;"));
        assert!(body.contains("server app2:8080 weight=2 backup;"));
        assert!(body.contains("limit_req_zone $binary_remote_addr zone=per_ip:10m rate=10r/s;"));
        assert!(body.contains("proxy_cache_path /tmp/nginz_cache"));
        assert!(body.contains("ssl_certificate /config/certs/wildcard;"));
        assert!(body.contains("return 301 https://$host$request_uri;"));
        assert!(body.contains("proxy_pass http://app_pool;"));
        assert!(body.contains("proxy_cache page_cache;"));
        assert!(body.contains("limit_req zone=per_ip nodelay;"));
    }

    #[test]
    fn static_mode_without_dynamic_routes_compiles() {
        let mut spec = sample_spec();
        spec.basics.include_dynamic_routes = false;
        let body = compile_spec(&spec).unwrap();
        validate_template(&body).unwrap();
        assert!(!body.contains("{% for entry in dispatch %}"));
    }

    #[test]
    fn default_gui_spec_compiles() {
        let body = compile_spec(&TemplateSpec::default()).unwrap();
        validate_template(&body).unwrap();
        assert!(body.contains("listen 8080 default_server;"));
    }

    #[test]
    fn rejects_invalid_ports_references_and_injection() {
        let mut spec = sample_spec();
        spec.servers[0].listen_ports = vec![8081];
        assert!(compile_spec(&spec)
            .unwrap_err()
            .to_string()
            .contains("8081"));

        let mut spec = sample_spec();
        spec.servers[0].locations[0].target.upstream = Some("ghost".into());
        assert!(compile_spec(&spec)
            .unwrap_err()
            .to_string()
            .contains("not defined"));

        let mut spec = sample_spec();
        spec.servers[0].locations[0].path = "/; return 200".into();
        assert!(compile_spec(&spec).is_err());

        let mut spec = sample_spec();
        spec.performance.cache_zones[0].path = "/etc/nginx/cache".into();
        assert!(compile_spec(&spec)
            .unwrap_err()
            .to_string()
            .contains("/tmp/"));

        let mut spec = sample_spec();
        spec.servers[0].tls.as_mut().unwrap().cert = "../secret".into();
        assert!(compile_spec(&spec).is_err());

        let mut spec = sample_spec();
        spec.servers[0].default_server = true;
        spec.servers.push(ServerSpec {
            name: "dup".into(),
            listen_ports: vec![8443],
            default_server: true,
            ..Default::default()
        });
        assert!(compile_spec(&spec).is_err());
    }
}
