//! Saved nginx config templates stored on the shared config volume.
//!
//! Layout under `NGINZ_CONFIG_DIR`:
//!   - `templates/<id>.json`  -> `{ "name": "...", "body": "<minijinja>" }`
//!   - `active.template`      -> the id of the currently active template
//!
//! The control plane is the only writer. Every template is compiled and
//! dry-run with [`crate::validate_template`] before it is persisted or
//! activated, and nginx still gets the final say with `nginx -t`.

use crate::spec::{compile_spec, TemplateSource, TemplateSpec};
use crate::{sha256_hex, validate_template, DEFAULT_TEMPLATE};
use nginz_domain::validate_slug;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::Mutex;

pub const MAX_TEMPLATE_BYTES: usize = 256 * 1024;
const DEFAULT_ID: &str = "default";
const ACTIVE_FILE: &str = "active.template";

#[derive(Debug, thiserror::Error)]
pub enum TemplateError {
    #[error("template: {0}")]
    Render(#[from] crate::RenderError),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("{0}")]
    Invalid(String),
    #[error("template '{0}' not found")]
    NotFound(String),
    #[error("template '{0}' already exists")]
    AlreadyExists(String),
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct TemplateFile {
    name: String,
    body: String,
    #[serde(default)]
    source: TemplateSource,
    #[serde(default)]
    spec: Option<TemplateSpec>,
}

#[derive(Debug, Clone)]
pub struct TemplateRecord {
    pub id: String,
    pub name: String,
    pub body: String,
    pub hash: String,
    pub lines: usize,
    pub updated_ms: Option<u64>,
    pub source: TemplateSource,
    pub spec: Option<TemplateSpec>,
}

#[derive(Debug, Clone)]
pub struct TemplateStore {
    /// Root of the shared config volume (`/config`), not the templates dir.
    root: PathBuf,
    lock: Arc<Mutex<()>>,
}

impl TemplateStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            lock: Arc::new(Mutex::new(())),
        }
    }

    fn dir(&self) -> PathBuf {
        self.root.join("templates")
    }

    fn path(&self, id: &str) -> Result<PathBuf, TemplateError> {
        if let Err(error) = validate_slug(id) {
            return Err(TemplateError::Invalid(error.message));
        }
        Ok(self.dir().join(format!("{id}.json")))
    }

    fn active_path(&self) -> PathBuf {
        self.root.join(ACTIVE_FILE)
    }

    /// Create the storage directory, seed the compiled-in default template,
    /// and make sure the active pointer refers to an existing template.
    pub async fn init(&self) -> Result<(), TemplateError> {
        let _guard = self.lock.lock().await;
        fs::create_dir_all(self.dir())?;

        let default_path = self.path(DEFAULT_ID)?;
        if !default_path.exists() {
            atomic_write(
                &default_path,
                &TemplateFile {
                    name: "Default".into(),
                    body: DEFAULT_TEMPLATE.into(),
                    source: TemplateSource::Script,
                    spec: None,
                },
            )?;
        }

        let active = fs::read_to_string(self.active_path())
            .unwrap_or_default()
            .trim()
            .to_string();
        if !self.exists(&active).unwrap_or(false) {
            atomic_write_bytes(&self.active_path(), DEFAULT_ID.as_bytes())?;
        }
        Ok(())
    }

    fn exists(&self, id: &str) -> Result<bool, TemplateError> {
        Ok(self.path(id)?.exists())
    }

    fn read(&self, id: &str) -> Result<TemplateRecord, TemplateError> {
        let path = self.path(id)?;
        let raw = fs::read_to_string(&path).map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                TemplateError::NotFound(id.to_string())
            } else {
                TemplateError::Io(error)
            }
        })?;
        let file: TemplateFile = serde_json::from_str(&raw)?;
        Ok(record(id, file, &path))
    }

    pub fn active_id(&self) -> String {
        let id = fs::read_to_string(self.active_path())
            .unwrap_or_default()
            .trim()
            .to_string();
        if self.exists(&id).unwrap_or(false) {
            id
        } else {
            DEFAULT_ID.to_string()
        }
    }

    pub fn active(&self) -> Result<TemplateRecord, TemplateError> {
        self.get(&self.active_id())
    }

    pub fn builtin(&self) -> TemplateRecord {
        TemplateRecord {
            id: "builtin".to_string(),
            name: "Built-in default".to_string(),
            body: DEFAULT_TEMPLATE.to_string(),
            hash: sha256_hex(DEFAULT_TEMPLATE),
            lines: DEFAULT_TEMPLATE.lines().count(),
            updated_ms: None,
            source: TemplateSource::Script,
            spec: None,
        }
    }

    pub fn list(&self) -> Result<Vec<TemplateRecord>, TemplateError> {
        let mut records = Vec::new();
        for entry in fs::read_dir(self.dir())? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("json") || !path.is_file() {
                continue;
            }
            let Some(id) = path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .map(str::to_string)
            else {
                continue;
            };
            if validate_slug(&id).is_err() {
                continue;
            }
            let raw = fs::read_to_string(&path)?;
            let Ok(file) = serde_json::from_str::<TemplateFile>(&raw) else {
                continue;
            };
            records.push(record(&id, file, &path));
        }
        records.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(records)
    }

    pub fn get(&self, id: &str) -> Result<TemplateRecord, TemplateError> {
        self.read(id)
    }

    /// Create a template either from a structured GUI spec or a raw Minijinja
    /// body. A spec always wins and produces the saved body via `compile_spec`.
    pub async fn create(
        &self,
        name: &str,
        body: Option<&str>,
        spec: Option<&TemplateSpec>,
    ) -> Result<TemplateRecord, TemplateError> {
        let id = slugify(name)?;
        let (body, source, stored_spec) = match spec {
            Some(spec) => (compile_spec(spec)?, TemplateSource::Gui, Some(spec.clone())),
            None => (
                body.ok_or_else(|| TemplateError::Invalid("body or spec is required".into()))?
                    .to_string(),
                TemplateSource::Script,
                None,
            ),
        };
        validate_name(name, &body)?;
        validate_template(&body)?;

        let _guard = self.lock.lock().await;
        let path = self.path(&id)?;
        if path.exists() {
            return Err(TemplateError::AlreadyExists(id));
        }
        atomic_write(
            &path,
            &TemplateFile {
                name: name.trim().to_string(),
                body,
                source,
                spec: stored_spec,
            },
        )?;
        self.read(&id)
    }

    /// Update a template's name, spec (GUI save) or body (script edit).
    /// Supplying a body converts the template to script ownership and clears
    /// its spec, because manual script edits cannot be represented in the GUI.
    pub async fn update(
        &self,
        id: &str,
        name: Option<&str>,
        body: Option<&str>,
        spec: Option<&TemplateSpec>,
    ) -> Result<TemplateRecord, TemplateError> {
        let _guard = self.lock.lock().await;
        let mut current = self.read(id)?;
        let name = name.unwrap_or(&current.name);
        let (new_body, new_source, new_spec) = match spec {
            Some(spec) => (compile_spec(spec)?, TemplateSource::Gui, Some(spec.clone())),
            None => match body {
                Some(body) => (body.to_string(), TemplateSource::Script, None),
                None => (current.body.clone(), current.source, current.spec.clone()),
            },
        };
        validate_name(name, &new_body)?;
        if new_body != current.body {
            validate_template(&new_body)?;
        }
        current.name = name.trim().to_string();
        current.body = new_body;
        current.source = new_source;
        current.spec = new_spec;
        atomic_write(
            &self.path(id)?,
            &TemplateFile {
                name: current.name.clone(),
                body: current.body.clone(),
                source: current.source,
                spec: current.spec.clone(),
            },
        )?;
        self.read(id)
    }

    pub async fn delete(&self, id: &str) -> Result<(), TemplateError> {
        let _guard = self.lock.lock().await;
        if id == self.active_id() {
            return Err(TemplateError::Invalid(
                "cannot delete the active template; activate another one first".into(),
            ));
        }
        if self.list()?.len() <= 1 {
            return Err(TemplateError::Invalid(
                "cannot delete the last remaining template".into(),
            ));
        }
        let path = self.path(id)?;
        fs::remove_file(&path).map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                TemplateError::NotFound(id.to_string())
            } else {
                TemplateError::Io(error)
            }
        })
    }

    pub async fn activate(&self, id: &str) -> Result<String, TemplateError> {
        let _guard = self.lock.lock().await;
        let current = self.read(id)?;
        validate_template(&current.body)?;
        atomic_write_bytes(&self.active_path(), id.as_bytes())?;
        Ok(id.to_string())
    }
}

fn record(id: &str, file: TemplateFile, path: &Path) -> TemplateRecord {
    let updated_ms = fs::metadata(path)
        .ok()
        .and_then(|meta| meta.modified().ok())
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis() as u64);
    TemplateRecord {
        id: id.to_string(),
        name: file.name,
        hash: sha256_hex(&file.body),
        lines: file.body.lines().count(),
        body: file.body,
        updated_ms,
        source: file.source,
        spec: file.spec,
    }
}

fn validate_name(name: &str, body: &str) -> Result<(), TemplateError> {
    let name = name.trim();
    if name.is_empty() || name.len() > 64 {
        return Err(TemplateError::Invalid(
            "template name must be 1-64 characters".into(),
        ));
    }
    if name.chars().any(|ch| ch.is_control()) {
        return Err(TemplateError::Invalid(
            "template name may not contain control characters".into(),
        ));
    }
    if body.len() > MAX_TEMPLATE_BYTES {
        return Err(TemplateError::Invalid(format!(
            "template body exceeds {} bytes",
            MAX_TEMPLATE_BYTES
        )));
    }
    Ok(())
}

fn slugify(name: &str) -> Result<String, TemplateError> {
    let mut slug = String::new();
    let mut prev_sep = false;
    for ch in name.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            prev_sep = false;
        } else if !prev_sep {
            slug.push('-');
            prev_sep = true;
        }
    }
    let slug = slug.trim_matches('-');
    validate_slug(slug).map_err(|error| TemplateError::Invalid(error.message))?;
    Ok(slug.to_string())
}

fn atomic_write<T: serde::Serialize>(path: &Path, value: &T) -> Result<(), TemplateError> {
    let bytes = serde_json::to_vec_pretty(value)?;
    atomic_write_bytes(path, &bytes)
}

fn atomic_write_bytes(path: &Path, bytes: &[u8]) -> Result<(), TemplateError> {
    let tmp = path.with_extension(format!(
        "{}.tmp.{}",
        path.extension().and_then(|ext| ext.to_str()).unwrap_or(""),
        std::process::id()
    ));
    {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store(name: &str) -> (PathBuf, TemplateStore) {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "nginz-templates-{name}-{}-{unique}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        let store = TemplateStore::new(&dir);
        (dir, store)
    }

    #[tokio::test]
    async fn seeds_default_and_persists_activation() {
        let (dir, store) = store("seed");
        store.init().await.unwrap();
        assert_eq!(store.active_id(), "default");
        assert_eq!(store.list().unwrap().len(), 1);
        assert_eq!(store.active().unwrap().body, DEFAULT_TEMPLATE);

        let created = store
            .create(
                "My Custom",
                Some("{% for r in routes %}# {{ r.host }}\n{% endfor %}"),
                None,
            )
            .await
            .unwrap();
        assert_eq!(created.id, "my-custom");
        assert_eq!(created.name, "My Custom");
        assert_eq!(store.activate("my-custom").await.unwrap(), "my-custom");
        assert_eq!(TemplateStore::new(&dir).active_id(), "my-custom");

        assert!(store.delete("my-custom").await.is_err());
        store.activate("default").await.unwrap();
        store.delete("my-custom").await.unwrap();
        assert_eq!(store.list().unwrap().len(), 1);
        assert!(store.delete("default").await.is_err());

        fs::remove_dir_all(dir).ok();
    }

    #[tokio::test]
    async fn rejects_bad_templates_and_unsafe_ids() {
        let (dir, store) = store("invalid");
        store.init().await.unwrap();

        assert!(store
            .create("Bad", Some("{{ does_not_exist }}"), None)
            .await
            .is_err());
        assert!(store.create("Bad", Some("{% if %}"), None).await.is_err());
        assert!(store.create("", Some("ok"), None).await.is_err());
        assert!(store
            .create(&"x".repeat(65), Some("ok"), None)
            .await
            .is_err());
        assert!(store.path("../active.template").is_err());
        assert!(store.get("../active.template").is_err());
        assert!(store.get("missing").is_err());

        fs::remove_dir_all(dir).ok();
    }
}
