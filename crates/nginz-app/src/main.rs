//! The nginz control plane binary.
//!
//! Two long-lived tasks:
//!   - reconcile: discover -> validate -> render -> hand to nginx agent
//!   - stats:     poll nginx `stub_status` + Podman stats -> ring buffer
//!
//! plus the axum HTTP server that serves the React admin console and API.

use anyhow::{bail, Context, Result};
use nginz_api::dto::ApplyStatusDto;
use nginz_api::{router, AppState, CredentialStore, Settings, SettingsStore};
use nginz_domain::{build_discovery_with_port, console_hosts, Addresses};
use nginz_nginx::acme;
use nginz_nginx::templates::{RouteTemplateStore, TemplateStore};
use nginz_nginx::{cert_ready, render_routes, sha256_hex, Applier, ConsoleVhost, RenderOptions};
use nginz_podman::{ContainerSource, PodmanSource, StaticSource};
use nginz_stats::{now_ms, Sample, StatsStore, StubStatusPoller};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;
use tracing::{info, warn};
use tracing_subscriber::EnvFilter;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SourceKind {
    Podman,
    Static,
    Auto,
}

/// Everything the reconcile loop needs to turn persisted settings and
/// discovery into configuration.
#[derive(Clone)]
struct EdgeConfig {
    addresses: Addresses,
    http_port: u16,
    https_port: u16,
    console_tls: bool,
    console_cert: Option<String>,
    console_upstream: String,
    acme_dns_provider: bool,
}

const HTTP_PORT: u16 = 80;
const HTTPS_PORT: u16 = 443;
const CONSOLE_UPSTREAM: &str = "nginz-control:8090";

struct Config {
    config_dir: PathBuf,
    listen: SocketAddr,
    web_dir: PathBuf,
    source: SourceKind,
    podman_sock: String,
    stats_url: String,
    reconcile_ms: u64,
    stats_ms: u64,
    stale_after_ms: u64,
    stats_capacity: usize,
    wait_for_apply: bool,
}

impl Config {
    fn from_env() -> Result<Self> {
        let source = match std::env::var("NGINZ_SOURCE").as_deref() {
            Ok("podman") => SourceKind::Podman,
            Ok("static") => SourceKind::Static,
            _ => SourceKind::Auto,
        };
        let reconcile_ms = env_u64("NGINZ_RECONCILE_MS", 3_000);

        Ok(Self {
            config_dir: std::env::var("NGINZ_CONFIG_DIR")
                .unwrap_or_else(|_| "/config".into())
                .into(),
            listen: std::env::var("NGINZ_LISTEN")
                .unwrap_or_else(|_| "0.0.0.0:8090".into())
                .parse()
                .context("NGINZ_LISTEN must be host:port")?,
            web_dir: std::env::var("NGINZ_WEB_DIR")
                .unwrap_or_else(|_| "web/dist".into())
                .into(),
            source,
            podman_sock: std::env::var("NGINZ_PODMAN_SOCK")
                .unwrap_or_else(|_| "/run/podman/podman.sock".into()),
            stats_url: std::env::var("NGINZ_STATS_URL")
                .unwrap_or_else(|_| "http://127.0.0.1:8081/stub_status".into()),
            reconcile_ms,
            stats_ms: env_u64("NGINZ_STATS_MS", 5_000),
            stale_after_ms: env_u64("NGINZ_STALE_MS", reconcile_ms.saturating_mul(4).max(10_000)),
            stats_capacity: env_u64("NGINZ_STATS_CAPACITY", 720) as usize,
            wait_for_apply: !matches!(source, SourceKind::Static),
        })
    }
}

fn env_u64(key: &str, default: u64) -> u64 {
    std::env::var(key)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

fn edge_from_settings(settings: &Settings) -> Result<EdgeConfig> {
    let addresses = settings
        .parsed_addresses()
        .map_err(|error| anyhow::anyhow!("settings: {error}"))?;
    if settings.console_tls && settings.console_cert.is_none() {
        bail!("settings: console TLS requires a certificate slug");
    }
    Ok(EdgeConfig {
        addresses,
        http_port: HTTP_PORT,
        https_port: HTTPS_PORT,
        console_tls: settings.console_tls,
        console_cert: settings.console_cert.clone(),
        console_upstream: CONSOLE_UPSTREAM.to_string(),
        acme_dns_provider: settings.acme_dns_provider.is_some(),
    })
}

async fn build_source(config: &Config) -> Result<(Arc<dyn ContainerSource>, String)> {
    match config.source {
        SourceKind::Static => Ok((Arc::new(StaticSource), "static".to_string())),
        SourceKind::Podman | SourceKind::Auto => {
            let source = PodmanSource::connect(&config.podman_sock)
                .await
                .with_context(|| format!("connect to podman socket {}", config.podman_sock))?;
            Ok((Arc::new(source), "podman".to_string()))
        }
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    init_tracing();
    let config = Config::from_env()?;
    let (source, source_label) = build_source(&config).await?;
    info!(source = %source_label, config_dir = %config.config_dir.display(), "starting nginz");

    let applier = Applier::new(&config.config_dir);
    applier.ensure_dirs().context("create config directories")?;
    let settings =
        Arc::new(SettingsStore::load(&config.config_dir).context("load persistent settings")?);
    let templates = Arc::new(TemplateStore::new(&config.config_dir));
    templates
        .init()
        .await
        .context("initialize template store")?;
    let assignments = Arc::new(RouteTemplateStore::new(&config.config_dir));
    assignments
        .init()
        .await
        .context("initialize route template assignments")?;

    let stats = Arc::new(StatsStore::new(config.stats_capacity));
    let (reconcile_tx, reconcile_rx) = mpsc::channel(8);

    let credential_path = config.config_dir.join("auth").join("admin.json");
    let credentials =
        Arc::new(CredentialStore::load(&credential_path).context("load admin credentials")?);
    if !credentials.is_configured().await {
        info!(
            path = %credential_path.display(),
            "admin password not configured: open the console to set it up"
        );
    }

    let state = Arc::new(AppState::new(
        config.config_dir.clone(),
        source_label,
        config.stale_after_ms,
        stats,
        reconcile_tx,
        credentials,
        templates,
        assignments,
        settings,
    ));

    // Reconcile once before serving so the UI has data immediately.
    reconcile_once(&state, source.as_ref(), &applier, config.wait_for_apply).await;

    tokio::spawn(reconcile_loop(
        state.clone(),
        source.clone(),
        applier,
        reconcile_rx,
        config.reconcile_ms,
        config.wait_for_apply,
    ));
    tokio::spawn(stats_loop(
        state.clone(),
        source,
        config.stats_url.clone(),
        config.stats_ms,
    ));

    let app = router(state.clone(), config.web_dir.clone());
    let listener = tokio::net::TcpListener::bind(config.listen)
        .await
        .with_context(|| format!("bind {}", config.listen))?;
    info!(listen = %config.listen, "control plane ready");

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .context("http server")?;
    Ok(())
}

fn init_tracing() {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("nginz=info,tower_http=warn"));
    tracing_subscriber::fmt().with_env_filter(filter).init();
}

async fn reconcile_once(
    state: &Arc<AppState>,
    source: &dyn ContainerSource,
    applier: &Applier,
    wait_for_apply: bool,
) {
    let settings = state.settings.snapshot().await;
    let edge = match edge_from_settings(&settings) {
        Ok(edge) => edge,
        Err(error) => {
            warn!(%error, "invalid persistent settings");
            state.publish_source_error(error.to_string());
            return;
        }
    };

    let containers = match source.containers().await {
        Ok(containers) => containers,
        Err(error) => {
            warn!(%error, "container discovery failed");
            state.publish_source_error(error.to_string());
            return;
        }
    };

    let mut discovery = build_discovery_with_port(containers, &edge.addresses, edge.http_port);

    // The console vhost is deployment configuration, not a labelled route, so
    // it never shows up in the route list. A name a route already owns is
    // either merged into that route's server block or reported as unusable.
    let console_port = if edge.console_tls {
        edge.https_port
    } else {
        edge.http_port
    };
    let placement = console_hosts(&discovery.routes, &edge.addresses, console_port);
    if !placement.issues.is_empty() {
        discovery.issues.extend(placement.issues);
    }
    let console = if placement.standalone.is_empty() && placement.merged.is_empty() {
        None
    } else {
        Some(ConsoleVhost {
            names: placement.standalone,
            port: console_port,
            merged: placement.merged,
            tls: edge.console_tls,
            cert: edge.console_cert.clone(),
            upstream: edge.console_upstream.clone(),
        })
    };

    // Publish which certificates certbot should issue, and surface issuance
    // state as issues so TLS hosts are never shown as ready before they exist.
    let desired = acme::desired_certs(&discovery.routes, console.as_ref());
    if let Err(error) = acme::write_desired(&state.config_dir, &desired) {
        warn!(%error, "write desired certificates failed");
        state.publish_source_error(format!("write ACME desired certs: {error}"));
        return;
    }
    let acme_status = acme::read_status(&state.config_dir);
    discovery.issues.extend(acme::cert_issues(
        &state.config_dir,
        &discovery.routes,
        console.as_ref(),
        acme_status.as_ref(),
        edge.acme_dns_provider,
    ));
    discovery
        .issues
        .sort_by(|a, b| (&a.container, &a.code).cmp(&(&b.container, &b.code)));
    discovery
        .issues
        .dedup_by(|a, b| a.container == b.container && a.code == b.code && a.message == b.message);

    let templates: HashMap<String, (String, Option<String>)> = match state.templates.list() {
        Ok(records) => records
            .into_iter()
            .map(|record| (record.id, (record.body, record.upstream_body)))
            .collect(),
        Err(error) => {
            warn!(%error, "load templates failed");
            state.publish_source_error(format!("load templates: {error}"));
            return;
        }
    };
    let lookup = |id: &str| {
        templates
            .get(id)
            .cloned()
            .ok_or_else(|| format!("template '{id}' not found"))
    };
    let assignments = state.assignments.all();
    let fallback_cert = state.config_dir.join("ssl/fallback/fullchain.pem");
    let fallback_key = state.config_dir.join("ssl/fallback/privkey.pem");
    let fallback_tls = if fallback_cert.is_file() && fallback_key.is_file() {
        Some((
            fallback_cert.to_string_lossy().into_owned(),
            fallback_key.to_string_lossy().into_owned(),
        ))
    } else {
        None
    };
    let rendered = match render_routes(
        &discovery.routes,
        &RenderOptions {
            assignments: &assignments,
            lookup: &lookup,
            console: console.as_ref(),
            http_port: edge.http_port,
            config_dir: &state.config_dir,
            cert_ready: &|slug| cert_ready(&state.config_dir, slug),
            fallback_tls: fallback_tls
                .as_ref()
                .map(|(cert, key)| (cert.as_str(), key.as_str())),
        },
    ) {
        Ok(rendered) => rendered,
        Err(error) => {
            warn!(%error, "config render failed");
            state.publish_source_error(error.to_string());
            return;
        }
    };
    let hash = sha256_hex(&rendered);

    // Skip the submit+reload entirely when nothing changed *and* the last
    // apply reached a verdict. A submission that never got a response (agent
    // missing, nginx restarting) is retried on the next tick instead of being
    // stuck in "pending" forever.
    let unchanged = state.render_hash().as_deref() == Some(hash.as_str());
    let settled = state.status_response().await.ok.is_some();
    if !(unchanged && settled) {
        match applier.submit(&rendered) {
            Ok(_) if wait_for_apply => {
                let status = wait_for_status(applier, &hash).await;
                state.set_apply(status).await;
            }
            Ok(_) => {
                // No nginx agent in static mode: install directly so the
                // console has something real to show.
                if let Err(error) = applier.install_direct(&rendered) {
                    warn!(%error, "failed to install config directly");
                }
                state
                    .set_apply(ApplyStatusDto {
                        ok: Some(true),
                        hash: Some(hash.clone()),
                        error: None,
                        checked_ms: Some(now_ms()),
                    })
                    .await;
            }
            Err(error) => {
                warn!(%error, "failed to submit candidate config");
                state.publish_source_error(format!("submit failed: {error}"));
                return;
            }
        }
    }

    state.publish(&discovery, Some(hash));
}

async fn wait_for_status(applier: &Applier, hash: &str) -> ApplyStatusDto {
    for _ in 0..30 {
        if let Some(status) = applier.read_status() {
            if status.hash == hash {
                return ApplyStatusDto {
                    ok: Some(status.ok),
                    hash: Some(status.hash),
                    error: status.error,
                    checked_ms: Some(now_ms()),
                };
            }
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    ApplyStatusDto {
        ok: None,
        hash: Some(hash.to_string()),
        error: Some("nginx agent did not respond (is the nginx container running?)".into()),
        checked_ms: Some(now_ms()),
    }
}

async fn reconcile_loop(
    state: Arc<AppState>,
    source: Arc<dyn ContainerSource>,
    applier: Applier,
    mut trigger: mpsc::Receiver<()>,
    interval_ms: u64,
    wait_for_apply: bool,
) {
    let mut ticker = tokio::time::interval(Duration::from_millis(interval_ms.max(100)));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    ticker.tick().await; // consume the immediate first tick
    loop {
        tokio::select! {
            _ = ticker.tick() => {}
            changed = trigger.recv() => {
                if changed.is_none() {
                    return;
                }
            }
        }
        reconcile_once(&state, source.as_ref(), &applier, wait_for_apply).await;
    }
}

async fn stats_loop(
    state: Arc<AppState>,
    source: Arc<dyn ContainerSource>,
    stats_url: String,
    interval_ms: u64,
) {
    let poller = StubStatusPoller::new(stats_url);
    let mut ticker = tokio::time::interval(Duration::from_millis(interval_ms.max(500)));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    ticker.tick().await;
    loop {
        let nginx = match poller.fetch().await {
            Ok(stats) => Some(stats),
            Err(error) => {
                tracing::debug!(%error, "stub_status unavailable");
                None
            }
        };
        let containers = source.stats().await.unwrap_or_default();
        state
            .stats
            .push(Sample {
                ts_ms: now_ms(),
                nginx,
                containers,
            })
            .await;
        ticker.tick().await;
    }
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
    info!("shutdown signal received");
}
