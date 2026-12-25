//! Persistent operator settings.
//!
//! The settings file is part of the shared `/config` volume so both the
//! control plane and the nginx ACME agent can use the same source of truth.
//! DNS credentials deliberately live in a separate file and are never returned
//! by the HTTP API.

use nginz_domain::{validate_slug, Addresses};
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::RwLock;

pub const SETTINGS_FILE: &str = "settings.json";
pub const DNS_CREDENTIALS_FILE: &str = "acme/dns-credentials.ini";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Comma-separated names and/or IPs accepted by the deployment.
    pub addresses: String,
    pub console_tls: bool,
    pub console_cert: Option<String>,
    pub acme_email: Option<String>,
    pub acme_staging: bool,
    pub acme_renew_days: u64,
    /// Certbot provider suffix, for example `cloudflare`.
    pub acme_dns_provider: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            addresses: String::new(),
            console_tls: false,
            console_cert: None,
            acme_email: None,
            acme_staging: false,
            acme_renew_days: 30,
            acme_dns_provider: None,
        }
    }
}

impl Settings {
    /// Normalize user input and enforce the same safety rules used by route
    /// discovery before settings are persisted.
    pub fn normalized(mut self) -> Result<Self, SettingsError> {
        self.addresses = Addresses::parse(&self.addresses)
            .map_err(|error| SettingsError::Invalid(format!("addresses: {error}")))?
            .describe();
        self.console_cert = non_empty(self.console_cert);
        self.acme_email = non_empty(self.acme_email);
        self.acme_dns_provider = non_empty(self.acme_dns_provider).and_then(|provider| {
            let provider = provider.strip_prefix("certbot-dns-").unwrap_or(&provider);
            (!provider.is_empty()).then(|| provider.to_string())
        });

        if let Some(cert) = &self.console_cert {
            validate_slug(cert)
                .map_err(|error| SettingsError::Invalid(format!("console certificate: {error}")))?;
        }
        if self.console_tls && self.console_cert.is_none() {
            return Err(SettingsError::Invalid(
                "console TLS requires a certificate slug".to_string(),
            ));
        }
        if let Some(email) = &self.acme_email {
            if email.len() > 254
                || email.chars().any(|ch| ch.is_whitespace())
                || !email.contains('@')
            {
                return Err(SettingsError::Invalid(
                    "ACME email must be a valid address".to_string(),
                ));
            }
        }
        if self.acme_renew_days == 0 || self.acme_renew_days > 365 {
            return Err(SettingsError::Invalid(
                "ACME renewal interval must be between 1 and 365 days".to_string(),
            ));
        }
        if let Some(provider) = &self.acme_dns_provider {
            let valid = provider.bytes().enumerate().all(|(index, byte)| {
                byte.is_ascii_lowercase()
                    || byte.is_ascii_digit()
                    || (byte == b'-' && index > 0 && index + 1 < provider.len())
            });
            if !valid || provider.starts_with('-') || provider.ends_with('-') {
                return Err(SettingsError::Invalid(
                    "DNS provider must contain only lowercase letters, numbers, and hyphens"
                        .to_string(),
                ));
            }
        }
        Ok(self)
    }

    pub fn parsed_addresses(&self) -> Result<Addresses, SettingsError> {
        Addresses::parse(&self.addresses)
            .map_err(|error| SettingsError::Invalid(format!("addresses: {error}")))
    }
}

fn non_empty(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

#[derive(Debug)]
pub enum SettingsError {
    Invalid(String),
    Io(std::io::Error),
    Json(serde_json::Error),
}

impl std::fmt::Display for SettingsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(message) => write!(f, "{message}"),
            Self::Io(error) => write!(f, "io: {error}"),
            Self::Json(error) => write!(f, "json: {error}"),
        }
    }
}

impl std::error::Error for SettingsError {}

impl From<std::io::Error> for SettingsError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<serde_json::Error> for SettingsError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}

pub struct SettingsStore {
    path: PathBuf,
    credentials_path: PathBuf,
    current: RwLock<Settings>,
}

impl std::fmt::Debug for SettingsStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SettingsStore")
            .field("path", &self.path)
            .field("credentials_path", &self.credentials_path)
            .finish_non_exhaustive()
    }
}

impl SettingsStore {
    pub fn load(config_dir: impl Into<PathBuf>) -> Result<Self, SettingsError> {
        let config_dir = config_dir.into();
        let path = config_dir.join(SETTINGS_FILE);
        let credentials_path = config_dir.join(DNS_CREDENTIALS_FILE);
        let missing = !path.exists();
        let current = match fs::read_to_string(&path) {
            Ok(raw) => serde_json::from_str::<Settings>(&raw)?.normalized()?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                Settings::default().normalized()?
            }
            Err(error) => return Err(error.into()),
        };
        let store = Self {
            path,
            credentials_path,
            current: RwLock::new(current.clone()),
        };
        if missing {
            store.write_settings(&current)?;
        }
        Ok(store)
    }

    pub async fn snapshot(&self) -> Settings {
        self.current.read().await.clone()
    }

    pub fn credentials_configured(&self) -> bool {
        fs::metadata(&self.credentials_path)
            .map(|metadata| metadata.is_file() && metadata.len() > 0)
            .unwrap_or(false)
    }

    pub async fn update(
        &self,
        settings: Settings,
        credentials: Option<String>,
    ) -> Result<Settings, SettingsError> {
        let settings = settings.normalized()?;
        let mut current = self.current.write().await;
        self.write_settings(&settings)?;
        if let Some(credentials) = credentials {
            if credentials.trim().is_empty() {
                if let Err(error) = fs::remove_file(&self.credentials_path) {
                    if error.kind() != std::io::ErrorKind::NotFound {
                        return Err(error.into());
                    }
                }
            } else {
                write_atomic(&self.credentials_path, credentials.as_bytes())?;
            }
        }
        *current = settings.clone();
        Ok(settings)
    }

    fn write_settings(&self, settings: &Settings) -> Result<(), SettingsError> {
        let bytes = serde_json::to_vec_pretty(settings)?;
        write_atomic(&self.path, &bytes)?;
        Ok(())
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), std::io::Error> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let tmp = parent.join(format!(
        ".{}.tmp.{}",
        path.file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("settings"),
        std::process::id()
    ));
    let mut file = {
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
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
    file.write_all(bytes)?;
    file.sync_all()?;
    fs::rename(tmp, path)?;
    Ok(())
}

pub type SharedSettingsStore = Arc<SettingsStore>;

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("nginz-settings-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn defaults_are_created_and_normalized() {
        let dir = temp_dir("defaults");
        let store = SettingsStore::load(&dir).unwrap();
        assert!(dir.join(SETTINGS_FILE).is_file());
        assert_eq!(
            futures::executor::block_on(store.snapshot()),
            Settings::default()
        );
        fs::remove_dir_all(dir).ok();
    }

    #[tokio::test]
    async fn credentials_are_written_separately_and_redacted_from_settings() {
        let dir = temp_dir("credentials");
        let store = SettingsStore::load(&dir).unwrap();
        let mut settings = Settings::default();
        settings.acme_dns_provider = Some("cloudflare".to_string());
        store
            .update(settings, Some("dns_api_token = secret\n".to_string()))
            .await
            .unwrap();

        assert!(store.credentials_configured());
        assert!(!fs::read_to_string(dir.join(SETTINGS_FILE))
            .unwrap()
            .contains("secret"));
        assert_eq!(
            fs::read_to_string(dir.join(DNS_CREDENTIALS_FILE)).unwrap(),
            "dns_api_token = secret\n"
        );

        store
            .update(Settings::default(), Some(String::new()))
            .await
            .unwrap();
        assert!(!store.credentials_configured());
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn rejects_console_tls_without_certificate() {
        let settings = Settings {
            console_tls: true,
            ..Settings::default()
        };
        assert!(settings.normalized().is_err());
    }
}
