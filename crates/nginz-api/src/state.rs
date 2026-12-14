//! Shared application state.
//!
//! Single-writer discipline: the reconcile task is the only writer of
//! `published`; the stats loop is the only writer of the stats ring. Handlers
//! only read. `published` is an `ArcSwap`, so readers always get a consistent
//! snapshot without contending on a lock (the control-plane analogue of
//! Traefik's atomic pointer swap).

use arc_swap::ArcSwap;
use nginz_domain::Discovery;
use nginz_stats::{now_ms, StatsStore};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::{mpsc, RwLock};

use crate::dto::{
    ApplyStatusDto, ConfigDto, HealthDto, RouteDto, RoutesResponse, SampleDto, StatsResponse,
};

#[derive(Debug, Clone, Default)]
pub struct Published {
    pub routes: Vec<RouteDto>,
    pub issues: Vec<crate::dto::IssueDto>,
    pub render_hash: Option<String>,
    pub last_reconcile_ms: Option<u64>,
    pub source_error: Option<String>,
}

pub struct AppState {
    published: ArcSwap<Published>,
    apply: RwLock<Option<ApplyStatusDto>>,
    pub stats: Arc<StatsStore>,
    pub config_dir: PathBuf,
    pub source_label: String,
    pub stale_after_ms: u64,
    pub reconcile_tx: mpsc::Sender<()>,
    pub admin: Option<AdminAuth>,
    pub version: &'static str,
}

/// HTTP Basic credentials for the admin console. `None` on `AppState` means
/// authentication is disabled (development only).
#[derive(Clone)]
pub struct AdminAuth {
    pub user: String,
    pub password: String,
}

impl std::fmt::Debug for AdminAuth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AdminAuth")
            .field("user", &self.user)
            .field("password", &"<redacted>")
            .finish()
    }
}

impl AppState {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        config_dir: PathBuf,
        source_label: String,
        stale_after_ms: u64,
        stats: Arc<StatsStore>,
        reconcile_tx: mpsc::Sender<()>,
        admin: Option<AdminAuth>,
    ) -> Self {
        Self {
            published: ArcSwap::from_pointee(Published::default()),
            apply: RwLock::new(None),
            stats,
            config_dir,
            source_label,
            stale_after_ms,
            reconcile_tx,
            admin,
            version: env!("CARGO_PKG_VERSION"),
        }
    }

    /// Replace the published discovery snapshot (reconcile task only).
    pub fn publish(&self, discovery: &Discovery, render_hash: Option<String>) {
        let published = Published {
            routes: discovery.routes.iter().map(RouteDto::from).collect(),
            issues: discovery
                .issues
                .iter()
                .map(crate::dto::IssueDto::from)
                .collect(),
            render_hash,
            last_reconcile_ms: Some(now_ms()),
            source_error: None,
        };
        self.published.store(Arc::new(published));
    }

    /// Keep serving the last good snapshot, but surface that discovery failed.
    pub fn publish_source_error(&self, message: String) {
        let current = self.published.load_full();
        let mut next = (*current).clone();
        next.source_error = Some(message);
        self.published.store(Arc::new(next));
    }

    pub fn render_hash(&self) -> Option<String> {
        self.published.load().render_hash.clone()
    }

    pub fn routes_response(&self) -> RoutesResponse {
        let published = self.published.load();
        let stale = match published.last_reconcile_ms {
            Some(ms) => now_ms().saturating_sub(ms) > self.stale_after_ms,
            None => true,
        };
        RoutesResponse {
            routes: published.routes.clone(),
            issues: published.issues.clone(),
            render_hash: published.render_hash.clone(),
            last_reconcile_ms: published.last_reconcile_ms,
            stale,
            source_error: published.source_error.clone(),
        }
    }

    pub async fn stats_response(&self) -> StatsResponse {
        let snapshot = self.stats.snapshot().await;
        StatsResponse {
            latest: snapshot.latest.as_ref().map(SampleDto::from_sample),
            series: snapshot.series.iter().map(SampleDto::from_sample).collect(),
        }
    }

    pub async fn status_response(&self) -> ApplyStatusDto {
        self.apply.read().await.clone().unwrap_or_default()
    }

    pub async fn set_apply(&self, status: ApplyStatusDto) {
        *self.apply.write().await = Some(status);
    }

    pub fn health_response(&self) -> HealthDto {
        HealthDto {
            status: "ok".to_string(),
            version: self.version.to_string(),
            source: self.source_label.clone(),
        }
    }

    /// The configuration nginx is actually running. The hash is computed from
    /// the content itself so the UI never pairs a config body with a
    /// mismatched (merely desired) hash.
    pub async fn config_response(&self) -> ConfigDto {
        let path = self.config_dir.join("active").join("nginz.conf");
        let content = tokio::fs::read_to_string(path).await.unwrap_or_default();
        let hash = if content.is_empty() {
            None
        } else {
            Some(nginz_nginx::sha256_hex(&content))
        };
        ConfigDto { hash, content }
    }
}
