//! Shared application state.
//!
//! Single-writer discipline: the reconcile task is the only writer of
//! `published`; the stats loop is the only writer of the stats ring. Handlers
//! only read. `published` is an `ArcSwap`, so readers always get a consistent
//! snapshot without contending on a lock (the control-plane analogue of
//! Traefik's atomic pointer swap).
//!
//! Admin credentials are different: they are written once from the first-run
//! setup endpoint, stored as a bcrypt hash on the shared config volume, and
//! read on every login. Sessions are random tokens kept only in memory.

use arc_swap::ArcSwap;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as BASE64_URL_SAFE_NO_PAD;
use base64::Engine as _;
use nginz_domain::Discovery;
use nginz_nginx::templates::{RouteTemplateStore, TemplateError, TemplateStore, DEFAULT_ID};
use nginz_stats::{now_ms, StatsStore};
use rand::rngs::OsRng;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt;
use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::{mpsc, RwLock};

#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};

use crate::dto::{
    ApplyStatusDto, HealthDto, RouteDto, RoutesResponse, SampleDto, SettingsDto, StatsResponse,
    TemplateDto, TemplateSummaryDto, TemplatesResponse,
};
use crate::settings::{Settings, SettingsError, SettingsStore};

pub const SESSION_COOKIE: &str = "nginz_session";
pub const SESSION_TTL_SECONDS: u64 = 8 * 60 * 60;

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
    pub credentials: Arc<CredentialStore>,
    pub sessions: Arc<SessionStore>,
    pub templates: Arc<TemplateStore>,
    pub assignments: Arc<RouteTemplateStore>,
    pub settings: Arc<SettingsStore>,
    pub version: &'static str,
}

#[derive(Clone, Serialize, Deserialize)]
struct CredentialFile {
    username: String,
    password_hash: String,
}

impl fmt::Debug for CredentialFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CredentialFile")
            .field("username", &self.username)
            .field("password_hash", &"<redacted>")
            .finish()
    }
}

#[derive(Debug)]
pub enum AuthError {
    AlreadyConfigured,
    Bcrypt(bcrypt::BcryptError),
    Io(std::io::Error),
    Json(serde_json::Error),
}

impl fmt::Display for AuthError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AlreadyConfigured => write!(f, "admin credentials are already configured"),
            Self::Bcrypt(error) => write!(f, "bcrypt: {error}"),
            Self::Io(error) => write!(f, "io: {error}"),
            Self::Json(error) => write!(f, "json: {error}"),
        }
    }
}

impl std::error::Error for AuthError {}

impl From<bcrypt::BcryptError> for AuthError {
    fn from(error: bcrypt::BcryptError) -> Self {
        Self::Bcrypt(error)
    }
}

impl From<std::io::Error> for AuthError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<serde_json::Error> for AuthError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}

/// One-time admin credential persisted as a bcrypt hash on the config volume.
/// The plaintext password exists only for the duration of the setup request.
pub struct CredentialStore {
    path: PathBuf,
    current: RwLock<Option<CredentialFile>>,
}

impl fmt::Debug for CredentialStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CredentialStore")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

impl CredentialStore {
    pub fn load(path: impl Into<PathBuf>) -> Result<Self, AuthError> {
        let path = path.into();
        let current = match fs::read_to_string(&path) {
            Ok(raw) => Some(serde_json::from_str::<CredentialFile>(&raw)?),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => return Err(error.into()),
        };
        Ok(Self {
            path,
            current: RwLock::new(current),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub async fn is_configured(&self) -> bool {
        self.current.read().await.is_some()
    }

    pub async fn username(&self) -> Option<String> {
        self.current
            .read()
            .await
            .as_ref()
            .map(|cred| cred.username.clone())
    }

    /// Create the credential exactly once. The write lock makes concurrent
    /// setup requests safe: only the first one reaches the disk write.
    pub async fn setup(&self, username: String, password: String) -> Result<(), AuthError> {
        let mut current = self.current.write().await;
        if current.is_some() {
            return Err(AuthError::AlreadyConfigured);
        }
        let hash = bcrypt::hash(password.as_bytes(), bcrypt::DEFAULT_COST)?;
        let credential = CredentialFile {
            username,
            password_hash: hash,
        };
        self.write_file(&credential)?;
        *current = Some(credential);
        Ok(())
    }

    pub async fn verify(&self, username: &str, password: &str) -> bool {
        let current = self.current.read().await;
        let Some(credential) = current.as_ref() else {
            return false;
        };
        constant_time_eq(username, &credential.username)
            && bcrypt::verify(password.as_bytes(), &credential.password_hash).unwrap_or(false)
    }

    fn write_file(&self, credential: &CredentialFile) -> Result<(), AuthError> {
        let parent = self.path.parent().unwrap_or_else(|| Path::new("."));

        #[cfg(unix)]
        {
            let mut builder = fs::DirBuilder::new();
            builder.recursive(true);
            builder.mode(0o700);
            builder.create(parent)?;
        }
        #[cfg(not(unix))]
        fs::create_dir_all(parent)?;

        let tmp = self.path.with_extension("json.tmp");
        let mut file = {
            #[cfg(unix)]
            {
                OpenOptions::new()
                    .write(true)
                    .create(true)
                    .truncate(true)
                    .mode(0o600)
                    .open(&tmp)?
            }
            #[cfg(not(unix))]
            {
                OpenOptions::new()
                    .write(true)
                    .create(true)
                    .truncate(true)
                    .open(&tmp)?
            }
        };
        serde_json::to_writer(&mut file, credential)?;
        file.sync_all()?;
        fs::rename(&tmp, &self.path)?;
        Ok(())
    }
}

/// Random, opaque session tokens. Tokens never leave the server except in an
/// HttpOnly cookie; revoke-on-logout is a simple hash-map removal.
pub struct SessionStore {
    sessions: RwLock<HashMap<String, u64>>,
}

impl SessionStore {
    pub fn new() -> Self {
        Self {
            sessions: RwLock::new(HashMap::new()),
        }
    }

    pub async fn create(&self) -> String {
        let mut bytes = [0u8; 32];
        OsRng.fill_bytes(&mut bytes);
        let token = BASE64_URL_SAFE_NO_PAD.encode(bytes);

        let mut sessions = self.sessions.write().await;
        let now = now_ms();
        sessions.retain(|_, expires| *expires > now);
        sessions.insert(token.clone(), now + SESSION_TTL_SECONDS * 1_000);
        token
    }

    pub async fn valid(&self, token: &str) -> bool {
        let mut sessions = self.sessions.write().await;
        let now = now_ms();
        sessions.retain(|_, expires| *expires > now);
        sessions.contains_key(token)
    }

    pub async fn remove(&self, token: &str) {
        self.sessions.write().await.remove(token);
    }
}

impl Default for SessionStore {
    fn default() -> Self {
        Self::new()
    }
}

/// Compare without an early exit. Not a substitute for TLS, but it keeps the
/// username out of a timing side channel for free.
fn constant_time_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut diff = (a.len() ^ b.len()) as u32;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= u32::from(x ^ y);
    }
    diff == 0
}

impl AppState {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        config_dir: PathBuf,
        source_label: String,
        stale_after_ms: u64,
        stats: Arc<StatsStore>,
        reconcile_tx: mpsc::Sender<()>,
        credentials: Arc<CredentialStore>,
        templates: Arc<TemplateStore>,
        assignments: Arc<RouteTemplateStore>,
        settings: Arc<SettingsStore>,
    ) -> Self {
        Self {
            published: ArcSwap::from_pointee(Published::default()),
            apply: RwLock::new(None),
            stats,
            config_dir,
            source_label,
            stale_after_ms,
            reconcile_tx,
            credentials,
            sessions: Arc::new(SessionStore::new()),
            templates,
            assignments,
            settings,
            version: env!("CARGO_PKG_VERSION"),
        }
    }

    fn template_names(&self) -> HashMap<String, String> {
        self.templates
            .list()
            .map(|records| {
                records
                    .into_iter()
                    .map(|record| (record.id, record.name))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Replace the published discovery snapshot (reconcile task only).
    pub fn publish(&self, discovery: &Discovery, render_hash: Option<String>) {
        let assignments = self.assignments.all();
        let names = self.template_names();
        let routes = discovery
            .routes
            .iter()
            .map(|route| {
                let mut dto = RouteDto::from(route);
                let template_id = assignments
                    .get(&route.id)
                    .cloned()
                    .unwrap_or_else(|| DEFAULT_ID.to_string());
                dto.template_name = names.get(&template_id).cloned();
                dto.template_id = template_id;
                dto
            })
            .collect();
        let published = Published {
            routes,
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
        // Re-read assignments on every response so a template selection is
        // visible immediately, before the asynchronous reconcile completes.
        let assignments = self.assignments.all();
        let names = self.template_names();
        let routes = published
            .routes
            .iter()
            .map(|route| {
                let mut enriched = route.clone();
                let template_id = assignments
                    .get(&route.id)
                    .cloned()
                    .unwrap_or_else(|| DEFAULT_ID.to_string());
                enriched.template_name = names.get(&template_id).cloned();
                enriched.template_id = template_id;
                enriched
            })
            .collect();
        RoutesResponse {
            routes,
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

    pub async fn settings_response(&self) -> SettingsDto {
        let settings = self.settings.snapshot().await;
        SettingsDto::from_settings(&settings, self.settings.credentials_configured())
    }

    pub async fn update_settings(
        &self,
        settings: Settings,
        credentials: Option<String>,
    ) -> Result<SettingsDto, SettingsError> {
        let settings = self.settings.update(settings, credentials).await?;
        let _ = self.reconcile_tx.send(()).await;
        Ok(SettingsDto::from_settings(
            &settings,
            self.settings.credentials_configured(),
        ))
    }

    /// Count how many discovered routes currently resolve to `template_id`,
    /// including routes with no explicit assignment (they use `default`).
    fn template_usage(&self, template_id: &str) -> usize {
        let assignments = self.assignments.all();
        self.published
            .load()
            .routes
            .iter()
            .filter(|route| {
                assignments
                    .get(&route.id)
                    .map(String::as_str)
                    .unwrap_or(DEFAULT_ID)
                    == template_id
            })
            .count()
    }

    pub fn templates_response(&self) -> Result<TemplatesResponse, TemplateError> {
        let mut templates: Vec<TemplateSummaryDto> = self
            .templates
            .list()?
            .into_iter()
            .map(|record| {
                let mut dto = TemplateDto::from(record);
                dto.route_count = self.template_usage(&dto.id);
                TemplateSummaryDto::from(&dto)
            })
            .collect();
        templates.sort_by(|a, b| {
            (a.id != DEFAULT_ID)
                .cmp(&(b.id != DEFAULT_ID))
                .then(a.name.cmp(&b.name))
        });
        Ok(TemplatesResponse {
            default_template_id: DEFAULT_ID.to_string(),
            templates,
        })
    }

    pub fn template_dto(&self, id: &str) -> Result<TemplateDto, TemplateError> {
        let mut dto = TemplateDto::from(self.templates.get(id)?);
        dto.route_count = self.template_usage(&dto.id);
        Ok(dto)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("nginz-{name}-{}-{}", std::process::id(), now_ms()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[tokio::test]
    async fn credential_store_hashes_and_persists_without_plaintext() {
        let dir = temp_dir("auth-store");
        let path = dir.join("auth/admin.json");
        let store = CredentialStore::load(&path).unwrap();
        assert!(!store.is_configured().await);

        store
            .setup("admin".to_string(), "correct-horse-battery".to_string())
            .await
            .unwrap();

        assert!(store.is_configured().await);
        assert_eq!(store.username().await.as_deref(), Some("admin"));
        assert!(store.verify("admin", "correct-horse-battery").await);
        assert!(!store.verify("admin", "wrong-password").await);
        assert!(!store.verify("other", "correct-horse-battery").await);

        let raw = fs::read_to_string(&path).unwrap();
        assert!(!raw.contains("correct-horse-battery"));
        assert!(raw.contains("$2"));

        let result = store
            .setup("again".to_string(), "another-secret".to_string())
            .await;
        assert!(matches!(result, Err(AuthError::AlreadyConfigured)));

        fs::remove_dir_all(dir).ok();
    }
}
