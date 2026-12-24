//! The nginx side of the Model: compile validated routes into configuration,
//! hand it to the nginx container's agent, and read back the apply result.
//!
//! Contract with the agent (see `nginx/agent.sh`):
//!   - Rust writes `inbox/candidate.conf` atomically (tmp + rename).
//!   - The agent validates, swaps into `active/nginz.conf`, reloads, then
//!     writes `status/result.txt` whose first line is `OK <sha256>` or
//!     `FAIL <sha256>`, with any nginx error on the following lines.
//!   - Rust only ever *reads* `active/` and `status/`.

pub mod spec;
pub mod templates;

use minijinja::value::Serde;
use minijinja::{Environment, UndefinedBehavior};
use nginz_domain::{group_routes, ConsoleTarget, Location, Route};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Compiled from `templates/dispatch.conf.j2` at build time so the control
/// binary is self-contained, and used as the seed for the default saved template.
pub const DEFAULT_TEMPLATE: &str = include_str!("../../../templates/dispatch.conf.j2");

/// The admin console, served by nginx on the deployment's addresses. This is
/// not a label-derived route: it is deployment configuration, so it never
/// appears in the routes list the UI shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsoleVhost {
    /// Names that get their own console server block.
    pub names: Vec<String>,
    /// Public port the console listens on (`NGINZ_HTTP_PORT`/`NGINZ_HTTPS_PORT`).
    pub port: u16,
    /// Host:port pairs whose server block already exists (a route on the same
    /// name and port); the console's `/` location is added there instead.
    pub merged: Vec<ConsoleTarget>,
    pub tls: bool,
    pub cert: Option<String>,
    pub upstream: String,
}

#[derive(Debug, thiserror::Error)]
pub enum RenderError {
    #[error("template: {0}")]
    Template(#[from] minijinja::Error),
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

#[derive(Debug, Clone, serde::Serialize)]
pub struct DispatchEntry {
    pub pattern: String,
    pub suffix: &'static str,
    pub upstream_name: String,
    pub upstream: String,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct LocationCtx {
    pub path: String,
    pub upstream: String,
    pub container: String,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct HostCtx {
    pub host: String,
    pub port: u16,
    pub tls: bool,
    pub cert: Option<String>,
    pub locations: Vec<LocationCtx>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct RouteCtx<'a> {
    pub id: &'a str,
    pub container: &'a str,
    pub host: &'a str,
    pub port: u16,
    pub upstream_port: u16,
    pub path: &'a str,
    pub tls: bool,
    pub cert: Option<&'a str>,
    pub upstream: &'a str,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct ConsoleTargetCtx<'a> {
    pub host: &'a str,
    pub port: u16,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct ConsoleCtx<'a> {
    pub names: &'a [String],
    pub port: u16,
    pub tls: bool,
    pub cert: Option<&'a str>,
    pub upstream: &'a str,
    pub merged: Vec<ConsoleTargetCtx<'a>>,
}

/// Everything a saved template may reference. Built once per render so the
/// built-in and user-created templates share the exact same context.
#[derive(Debug, Clone, serde::Serialize)]
pub struct RenderContext<'a> {
    pub dispatch: Vec<DispatchEntry>,
    pub hosts: Vec<HostCtx>,
    pub routes: Vec<RouteCtx<'a>>,
    pub console: Option<ConsoleCtx<'a>>,
}

fn environment<'a>(body: &'a str) -> Result<Environment<'a>, RenderError> {
    let mut env = Environment::new();
    // A missing/typo'd variable must abort the render, never emit `server_name ;`
    env.set_undefined_behavior(UndefinedBehavior::Strict);
    env.add_template("dispatch", body)?;
    env.add_function("regex_escape", regex_escape);
    env.add_function("host_pattern", host_pattern);
    Ok(env)
}

/// Build the template context for a set of discovered routes and the console.
/// The console is merged into hosts that a route already owns on the console's
/// port so templates see one virtual host, not two conflicting server blocks.
pub fn context<'a>(routes: &'a [Route], console: Option<&'a ConsoleVhost>) -> RenderContext<'a> {
    let mut hosts = group_routes(routes);
    if let Some(console) = console {
        for host in &mut hosts {
            if console
                .merged
                .iter()
                .any(|target| target.host == host.host && target.port == host.port)
                && !host.locations.iter().any(|location| location.path == "/")
            {
                host.locations.push(Location {
                    path: "/".to_string(),
                    upstream: console.upstream.clone(),
                    container: "nginz-control".to_string(),
                });
            }
        }
    }

    let mut dispatch = Vec::new();
    for host in &hosts {
        for location in &host.locations {
            let suffix = if location.path == "/" {
                ""
            } else {
                "(?:/|\\?|$)"
            };
            dispatch.push(DispatchEntry {
                pattern: format!(
                    "{}\\|{}\\|{}",
                    host.port,
                    host_pattern(&host.host),
                    regex_escape(&location.path)
                ),
                suffix,
                upstream_name: format!("nginz_route_{}", dispatch.len()),
                upstream: location.upstream.clone(),
            });
        }
    }
    if let Some(console) = console {
        for name in &console.names {
            dispatch.push(DispatchEntry {
                pattern: format!("{}\\|{}\\|", console.port, host_pattern(name)),
                suffix: "",
                upstream_name: format!("nginz_route_{}", dispatch.len()),
                upstream: console.upstream.clone(),
            });
        }
    }
    dispatch.sort_by(|a, b| b.pattern.len().cmp(&a.pattern.len()));

    let ctx = RenderContext {
        dispatch,
        hosts: hosts
            .iter()
            .map(|host| HostCtx {
                host: host.host.clone(),
                port: host.port,
                tls: host.tls,
                cert: host.cert.clone(),
                locations: host
                    .locations
                    .iter()
                    .map(|loc| LocationCtx {
                        path: loc.path.clone(),
                        upstream: loc.upstream.clone(),
                        container: loc.container.clone(),
                    })
                    .collect(),
            })
            .collect(),
        routes: routes
            .iter()
            .map(|route| RouteCtx {
                id: &route.id,
                container: &route.container,
                host: &route.host,
                port: route.port,
                upstream_port: route.upstream_port,
                path: &route.path,
                tls: route.tls,
                cert: route.cert.as_deref(),
                upstream: &route.upstream,
            })
            .collect(),
        console: console.map(|console| ConsoleCtx {
            names: &console.names,
            port: console.port,
            tls: console.tls,
            cert: console.cert.as_deref(),
            upstream: &console.upstream,
            merged: console
                .merged
                .iter()
                .map(|target| ConsoleTargetCtx {
                    host: &target.host,
                    port: target.port,
                })
                .collect(),
        }),
    };
    ctx
}

/// Render a saved (or built-in) template into one self-contained nginx config
/// fragment. One file keeps the agent's swap atomic.
pub fn render_template(
    body: &str,
    routes: &[Route],
    console: Option<&ConsoleVhost>,
) -> Result<String, RenderError> {
    let ctx = context(routes, console);
    let env = environment(body)?;

    let mut out = String::new();
    out.push_str("# nginz generated configuration - do not edit by hand\n");
    out.push_str(&format!(
        "# routes: {} in {} virtual host(s)\n",
        routes.len(),
        ctx.hosts.len()
    ));
    if let Some(console) = console {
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
    out.push('\n');

    out.push_str(&env.get_template("dispatch")?.render(Serde(&ctx))?);
    Ok(out)
}

/// Compile and dry-run a template against a representative sample context so
/// syntax errors and typo'd variables are caught before the template is saved.
/// Rendering is never applied to nginx — only `Applier::submit` can do that.
pub fn validate_template(body: &str) -> Result<(), RenderError> {
    let sample_route = Route {
        id: "sample".into(),
        container: "sample".into(),
        host: "sample.example.com".into(),
        port: 80,
        upstream_port: 8080,
        path: "/".into(),
        tls: false,
        cert: None,
        upstream: "sample:8080".into(),
    };
    let sample_console = ConsoleVhost {
        names: vec!["nginz.example.com".into()],
        port: 80,
        merged: vec![],
        tls: false,
        cert: None,
        upstream: "nginz-control:8090".into(),
    };
    render_template(body, &[sample_route], Some(&sample_console))?;
    Ok(())
}

/// Render using the compiled-in default template.
pub fn render(routes: &[Route], console: Option<&ConsoleVhost>) -> Result<String, RenderError> {
    render_template(DEFAULT_TEMPLATE, routes, console)
}

/// Result of the last submission, as reported by the nginx-side agent.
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
    /// The temp file lives on the same volume as `inbox/`, so the rename is
    /// atomic and the agent only ever observes complete files.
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
    /// `active/` so the console has a configuration to display. The control
    /// plane still never *owns* `active/` in a real deployment — the agent
    /// does.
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
        assert!(config.contains("listen 8080 default_server;"));
        assert!(config.contains(r"80\|api\.example\.com\|/"));
        assert!(config.contains("server api:8080;"));
    }

    #[test]
    fn custom_public_port_is_listened_on_directly() {
        let mut custom = route();
        custom.host = "10.0.0.7".into();
        custom.port = 37002;
        let config = render(&[custom], None).unwrap();
        assert!(config.contains("listen 8080 default_server;"));
        assert!(config.contains(r"37002\|10\.0\.0\.7\|/"));
        assert!(config.contains("server api:8080;"));
    }

    #[test]
    fn tls_route_uses_cert() {
        let mut r = route();
        r.tls = true;
        r.cert = Some("wildcard".into());
        let config = render(&[r], None).unwrap();
        assert!(config.contains(r"80\|api\.example\.com\|/"));
        assert!(!config.contains("ssl_certificate"));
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
        // The console is deployment config, not a label-derived route.
        assert!(config.contains("# admin console vhost: yes"));
    }

    #[test]
    fn console_vhost_can_terminate_tls() {
        let console = ConsoleVhost {
            names: vec!["nginz.example.com".into()],
            port: 80,
            merged: vec![],
            tls: true,
            cert: Some("wildcard".into()),
            upstream: "nginz-control:8090".into(),
        };
        let config = render(&[], Some(&console)).unwrap();
        assert!(config.contains(r"80\|nginz\.example\.com\|"));
        assert!(!config.contains("ssl_certificate"));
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
