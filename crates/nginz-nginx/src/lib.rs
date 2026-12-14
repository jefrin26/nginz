//! The nginx side of the Model: compile validated routes into configuration,
//! hand it to the nginx container's agent, and read back the apply result.
//!
//! Contract with the agent (see `nginx/agent.sh`):
//!   - Rust writes `inbox/candidate.conf` atomically (tmp + rename).
//!   - The agent validates, swaps into `active/nginz.conf`, reloads, then
//!     writes `status/result.txt` whose first line is `OK <sha256>` or
//!     `FAIL <sha256>`, with any nginx error on the following lines.
//!   - Rust only ever *reads* `active/` and `status/`.

use minijinja::value::Serde;
use minijinja::{Environment, UndefinedBehavior};
use nginz_domain::{group_routes, ConsoleTarget, Location, Route};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Compiled from `templates/server.conf.j2` at build time so the control
/// binary is self-contained.
const TEMPLATE: &str = include_str!("../../../templates/server.conf.j2");
const CONSOLE_TEMPLATE: &str = include_str!("../../../templates/console.conf.j2");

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

/// Translate a public port into the port nginx listens on inside the
/// container. The ordinary HTTP/HTTPS listeners stay on 8080/8443; custom
/// ports are published to the container unchanged so nginx can tell them
/// apart. A default TLS vhost keeps the HTTP->HTTPS redirect on 8080.
fn listen_for(public_port: u16, tls: bool) -> (u16, Option<u16>) {
    if public_port == 443 {
        (8443, if tls { Some(8080) } else { None })
    } else if tls && public_port == 80 {
        (8443, Some(8080))
    } else if !tls && public_port == 80 {
        (8080, None)
    } else {
        (public_port, None)
    }
}

/// Render all routes (and optionally the admin console) into one
/// self-contained config fragment. One file keeps the swap atomic; routes
/// sharing a `(port, host)` pair form a genuine virtual host.
pub fn render(routes: &[Route], console: Option<&ConsoleVhost>) -> Result<String, RenderError> {
    let mut env = Environment::new();
    // A missing/typo'd variable must abort the render, never emit `server_name ;`
    env.set_undefined_behavior(UndefinedBehavior::Strict);
    env.add_template("server", TEMPLATE)?;
    env.add_template("console", CONSOLE_TEMPLATE)?;

    #[derive(serde::Serialize)]
    struct Ctx<'a> {
        hosts: &'a [RenderHost<'a>],
    }

    #[derive(serde::Serialize)]
    struct RenderHost<'a> {
        host: &'a str,
        port: u16,
        listen: u16,
        redirect: Option<u16>,
        tls: bool,
        cert: Option<&'a str>,
        locations: &'a [Location],
    }

    #[derive(serde::Serialize)]
    struct ConsoleCtx<'a> {
        names: &'a [String],
        listen: u16,
        redirect: Option<u16>,
        tls: bool,
        cert: Option<&'a str>,
        upstream: &'a str,
    }

    let mut hosts = group_routes(routes);

    // Merge the console into hosts that a route already owns on the console's
    // port, so nginx sees one server block instead of two with the same pair.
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

    let rendered_hosts: Vec<RenderHost<'_>> = hosts
        .iter()
        .map(|host| {
            let (listen, redirect) = listen_for(host.port, host.tls);
            RenderHost {
                host: &host.host,
                port: host.port,
                listen,
                redirect,
                tls: host.tls,
                cert: host.cert.as_deref(),
                locations: &host.locations,
            }
        })
        .collect();

    let mut out = String::new();
    out.push_str("# nginz generated configuration - do not edit by hand\n");
    out.push_str(&format!(
        "# routes: {} in {} virtual host(s)\n",
        routes.len(),
        hosts.len()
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

    if let Some(console) = console {
        if !console.names.is_empty() {
            let (listen, redirect) = listen_for(console.port, console.tls);
            let ctx = ConsoleCtx {
                names: &console.names,
                listen,
                redirect,
                tls: console.tls,
                cert: console.cert.as_deref(),
                upstream: &console.upstream,
            };
            out.push_str(&env.get_template("console")?.render(Serde(ctx))?);
        }
    }
    out.push_str(&env.get_template("server")?.render(Serde(Ctx {
        hosts: &rendered_hosts,
    }))?);
    Ok(out)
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
        assert!(config.contains("server_name api.example.com;"));
        assert!(config.contains("proxy_pass http://api:8080;"));
        assert!(config.contains("listen 8080;"));
    }

    #[test]
    fn custom_public_port_is_listened_on_directly() {
        let mut custom = route();
        custom.host = "10.0.0.7".into();
        custom.port = 37002;
        let config = render(&[custom], None).unwrap();
        assert!(config.contains("listen 37002;"));
        assert!(config.contains("server_name 10.0.0.7;"));
        assert!(config.contains("proxy_pass http://api:8080;"));
    }

    #[test]
    fn tls_route_uses_cert() {
        let mut r = route();
        r.tls = true;
        r.cert = Some("wildcard".into());
        let config = render(&[r], None).unwrap();
        assert!(config.contains("listen 8443 ssl;"));
        assert!(config.contains("ssl_certificate     /etc/nginx/certs/wildcard.crt;"));
    }

    #[test]
    fn same_host_paths_share_one_server_block() {
        let mut second = route();
        second.id = "api-admin".into();
        second.container = "api-admin".into();
        second.path = "/admin".into();
        second.upstream = "api-admin:8080".into();

        let config = render(&[route(), second], None).unwrap();
        assert_eq!(config.matches("server_name api.example.com;").count(), 1);
        assert!(config.contains("location / {"));
        assert!(config.contains("location /admin {"));
        assert!(config.contains("proxy_pass http://api-admin:8080;"));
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
        assert!(config.contains("server_name *.example.com 192.168.1.10;"));
        assert!(config.contains("proxy_pass http://nginz-control:8090;"));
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
        assert!(config.contains("listen 8443 ssl;"));
        assert!(config.contains("ssl_certificate     /etc/nginx/certs/wildcard.crt;"));
        assert!(config.contains("return 301 https://$host$request_uri;"));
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
        assert_eq!(config.matches("server_name api.example.com;").count(), 1);
        assert!(config.contains("location /v1 {"));
        assert!(config.contains("location / {"));
        assert!(config.contains("proxy_pass http://nginz-control:8090;"));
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
