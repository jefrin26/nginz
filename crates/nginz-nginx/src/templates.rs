//! Per-route nginx config templates and route -> template assignments stored
//! on the shared config volume.
//!
//! Layout under `NGINZ_CONFIG_DIR`:
//!   - `templates/<id>.json`   -> `{ "name", "body", "upstream_body", "source", "spec" }`
//!   - `route-templates.json`  -> `{ "<route_id>": "<template_id>" }`
//!
//! Templates are fragments rendered inside the compiled-in global skeleton:
//! `body` supplies location directives for one route, `upstream_body` optionally
//! overrides that route's `upstream {}` server list. Every template is compiled
//! and dry-run before it is persisted, and nginx still gets the final say with
//! `nginx -t`.

use crate::spec::{compile_route_spec, RouteTemplateSpec, TemplateSource};
use crate::{
    sha256_hex, validate_route_template, validate_upstream_template, DEFAULT_ROUTE_TEMPLATE,
};
use nginz_domain::validate_slug;
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::Mutex;

pub const MAX_TEMPLATE_BYTES: usize = 256 * 1024;
pub const DEFAULT_ID: &str = "default";
const ROUTE_ASSIGNMENTS_FILE: &str = "route-templates.json";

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
    upstream_body: Option<String>,
    #[serde(default)]
    source: TemplateSource,
    #[serde(default)]
    spec: Option<RouteTemplateSpec>,
}

#[derive(Debug, Clone)]
pub struct TemplateRecord {
    pub id: String,
    pub name: String,
    pub body: String,
    pub upstream_body: Option<String>,
    pub hash: String,
    pub lines: usize,
    pub updated_ms: Option<u64>,
    pub source: TemplateSource,
    pub spec: Option<RouteTemplateSpec>,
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

    /// Create the storage directory and seed the compiled-in default fragment.
    pub async fn init(&self) -> Result<(), TemplateError> {
        let _guard = self.lock.lock().await;
        fs::create_dir_all(self.dir())?;

        let default_path = self.path(DEFAULT_ID)?;
        if !default_path.exists() {
            atomic_write(
                &default_path,
                &TemplateFile {
                    name: "Default".into(),
                    body: DEFAULT_ROUTE_TEMPLATE.into(),
                    upstream_body: None,
                    source: TemplateSource::Script,
                    spec: None,
                },
            )?;
        }
        Ok(())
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
        records.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
        Ok(records)
    }

    pub fn get(&self, id: &str) -> Result<TemplateRecord, TemplateError> {
        self.read(id)
    }

    pub fn builtin(&self) -> TemplateRecord {
        TemplateRecord {
            id: "builtin".to_string(),
            name: "Built-in default".to_string(),
            body: DEFAULT_ROUTE_TEMPLATE.to_string(),
            upstream_body: None,
            hash: sha256_hex(DEFAULT_ROUTE_TEMPLATE),
            lines: DEFAULT_ROUTE_TEMPLATE.lines().count(),
            updated_ms: None,
            source: TemplateSource::Script,
            spec: None,
        }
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

    /// Create a template from either a structured GUI spec or a raw Minijinja
    /// fragment. A spec always wins and produces the saved body.
    pub async fn create(
        &self,
        name: &str,
        body: Option<&str>,
        spec: Option<&RouteTemplateSpec>,
    ) -> Result<TemplateRecord, TemplateError> {
        let id = slugify(name)?;
        let (body, upstream_body, source, stored_spec) = compile_input(body, spec)?;
        validate_name(name, &body, upstream_body.as_deref())?;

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
                upstream_body,
                source,
                spec: stored_spec,
            },
        )?;
        self.read(&id)
    }

    /// Update a template. Supplying a body converts to script ownership and
    /// clears the spec; supplying a spec converts to GUI ownership.
    pub async fn update(
        &self,
        id: &str,
        name: Option<&str>,
        body: Option<&str>,
        spec: Option<&RouteTemplateSpec>,
    ) -> Result<TemplateRecord, TemplateError> {
        let _guard = self.lock.lock().await;
        let mut current = self.read(id)?;
        let name = name.unwrap_or(&current.name);
        let (new_body, new_upstream, new_source, new_spec) = match compile_input(body, spec)? {
            (b, u, TemplateSource::Script, _) => (b, u, TemplateSource::Script, None),
            (b, u, TemplateSource::Gui, s) => (b, u, TemplateSource::Gui, s),
        };
        validate_name(name, &new_body, new_upstream.as_deref())?;
        if new_body != current.body || new_upstream != current.upstream_body {
            validate_route_template(&new_body)?;
            if let Some(upstream) = &new_upstream {
                validate_upstream_template(upstream)?;
            }
        }
        current.name = name.trim().to_string();
        current.body = new_body;
        current.upstream_body = new_upstream;
        current.source = new_source;
        current.spec = new_spec;
        atomic_write(
            &self.path(id)?,
            &TemplateFile {
                name: current.name.clone(),
                body: current.body.clone(),
                upstream_body: current.upstream_body.clone(),
                source: current.source,
                spec: current.spec.clone(),
            },
        )?;
        self.read(id)
    }

    pub async fn delete(&self, id: &str) -> Result<(), TemplateError> {
        let _guard = self.lock.lock().await;
        if id == DEFAULT_ID {
            return Err(TemplateError::Invalid(
                "the default template cannot be deleted".into(),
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
}

fn compile_input(
    body: Option<&str>,
    spec: Option<&RouteTemplateSpec>,
) -> Result<
    (
        String,
        Option<String>,
        TemplateSource,
        Option<RouteTemplateSpec>,
    ),
    TemplateError,
> {
    match spec {
        Some(spec) => {
            let (body, upstream) = compile_route_spec(spec)?;
            Ok((body, upstream, TemplateSource::Gui, Some(spec.clone())))
        }
        None => Ok((
            body.ok_or_else(|| TemplateError::Invalid("body or spec is required".into()))?
                .to_string(),
            None,
            TemplateSource::Script,
            None,
        )),
    }
}

fn validate_name(name: &str, body: &str, upstream_body: Option<&str>) -> Result<(), TemplateError> {
    let name = name.trim();
    if name.is_empty() || name.len() > 64 {
        return Err(TemplateError::Invalid(
            "template name must be 1-64 characters".into(),
        ));
    }
    if body.len() > MAX_TEMPLATE_BYTES
        || upstream_body.is_some_and(|s| s.len() > MAX_TEMPLATE_BYTES)
    {
        return Err(TemplateError::Invalid("template is too large".into()));
    }
    validate_route_template(body)?;
    if let Some(upstream) = upstream_body {
        validate_upstream_template(upstream)?;
    }
    Ok(())
}

/// Persisted mapping from a route id (container name) to a saved template id.
/// Absent entries fall back to the `default` template.
#[derive(Debug, Clone)]
pub struct RouteTemplateStore {
    path: PathBuf,
    lock: Arc<Mutex<()>>,
}

impl RouteTemplateStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            path: PathBuf::from(root.into()).join(ROUTE_ASSIGNMENTS_FILE),
            lock: Arc::new(Mutex::new(())),
        }
    }

    pub async fn init(&self) -> Result<(), TemplateError> {
        let _guard = self.lock.lock().await;
        if !self.path.exists() {
            atomic_write(&self.path, &HashMap::<String, String>::new())?;
        }
        Ok(())
    }

    pub fn all(&self) -> HashMap<String, String> {
        read_assignments(&self.path)
    }

    pub fn get(&self, route_id: &str) -> Option<String> {
        read_assignments(&self.path).get(route_id).cloned()
    }

    /// Assign a template to a route, or clear the assignment with `None`.
    pub async fn set(
        &self,
        route_id: &str,
        template_id: Option<&str>,
    ) -> Result<(), TemplateError> {
        if let Err(error) = validate_slug(route_id) {
            return Err(TemplateError::Invalid(error.message));
        }
        if let Some(id) = template_id {
            if let Err(error) = validate_slug(id) {
                return Err(TemplateError::Invalid(error.message));
            }
        }
        let _guard = self.lock.lock().await;
        let mut map = read_assignments(&self.path);
        match template_id {
            Some(id) => {
                map.insert(route_id.to_string(), id.to_string());
            }
            None => {
                map.remove(route_id);
            }
        }
        atomic_write(&self.path, &map)
    }
}

fn read_assignments(path: &Path) -> HashMap<String, String> {
    let Ok(raw) = fs::read_to_string(path) else {
        return HashMap::new();
    };
    serde_json::from_str::<HashMap<String, String>>(&raw).unwrap_or_default()
}

fn record(id: &str, file: TemplateFile, path: &Path) -> TemplateRecord {
    let updated_ms = fs::metadata(path)
        .ok()
        .and_then(|meta| meta.modified().ok())
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis() as u64);
    let hash_source = match &file.upstream_body {
        Some(upstream) => format!("{}\n--upstream--\n{}", file.body, upstream),
        None => file.body.clone(),
    };
    TemplateRecord {
        id: id.to_string(),
        name: file.name,
        body: file.body,
        upstream_body: file.upstream_body,
        hash: sha256_hex(&hash_source),
        lines: hash_source.lines().count(),
        updated_ms,
        source: file.source,
        spec: file.spec,
    }
}

fn slugify(name: &str) -> Result<String, TemplateError> {
    let mut slug = name
        .trim()
        .to_lowercase()
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '-' })
        .collect::<String>();
    while slug.contains("--") {
        slug = slug.replace("--", "-");
    }
    let slug = slug.trim_matches('-').to_string();
    if slug.is_empty() {
        return Err(TemplateError::Invalid(
            "template name has no usable characters".into(),
        ));
    }
    if let Err(error) = validate_slug(&slug) {
        return Err(TemplateError::Invalid(error.message));
    }
    Ok(slug)
}

fn atomic_write<T: serde::Serialize>(path: &Path, value: &T) -> Result<(), TemplateError> {
    let tmp = path.with_extension("json.tmp");
    {
        let mut file = fs::File::create(&tmp)?;
        serde_json::to_writer(&mut file, value)?;
        file.write_all(b"\n")?;
        file.sync_all()?;
    }
    fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "nginz-{name}-{}-{}",
            std::process::id(),
            crate::sha256_hex(&format!("{:?}", std::thread::current().id()))
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[tokio::test]
    async fn seeds_default_and_persists_route_assignments() {
        let dir = temp_dir("templates");
        let templates = TemplateStore::new(&dir);
        templates.init().await.unwrap();
        assert_eq!(templates.list().unwrap().len(), 1);
        assert_eq!(
            templates.get(DEFAULT_ID).unwrap().body,
            DEFAULT_ROUTE_TEMPLATE
        );

        let assignments = RouteTemplateStore::new(&dir);
        assignments.init().await.unwrap();
        assert!(assignments.get("api").is_none());

        let created = templates
            .create("Fast Cache", None, Some(&RouteTemplateSpec::default()))
            .await
            .unwrap();
        assert_eq!(created.source, TemplateSource::Gui);
        assignments.set("api", Some(&created.id)).await.unwrap();
        assert_eq!(assignments.get("api").as_deref(), Some(created.id.as_str()));

        assignments.set("api", None).await.unwrap();
        assert!(assignments.get("api").is_none());

        templates.delete(&created.id).await.unwrap();
        assert_eq!(templates.list().unwrap().len(), 1);
        assert!(templates.delete(DEFAULT_ID).await.is_err());

        fs::remove_dir_all(dir).ok();
    }
}
