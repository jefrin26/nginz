//! HTTP surface: the React app's only route into the system.
//!
//! React never talks to Podman or nginx directly. Every response here is a
//! view-shaped DTO; SSE pushes live stats on the same shapes.
//!
//! The console uses a first-run setup screen and cookie sessions instead of
//! HTTP Basic auth, so browsers never show a native credential prompt. The
//! admin password is stored only as a bcrypt hash in the shared config volume.

use axum::extract::{Path, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use futures::Stream;
use serde_json::json;
use std::convert::Infallible;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;

use crate::dto::{
    ApplyStatusDto, AssignRouteTemplateDto, CreateTemplateDto, CredentialsDto, HealthDto,
    PreviewTemplateDto, ReconcileResponse, RoutesResponse, SessionDto, SettingsDto, StatsResponse,
    TemplateDto, TemplatePreviewDto, TemplatesResponse, UpdateSettingsDto, UpdateTemplateDto,
    ValidateTemplateDto,
};
use crate::settings::Settings;
use crate::state::{AppState, AuthError, SESSION_COOKIE, SESSION_TTL_SECONDS};
use nginz_nginx::templates::{TemplateError, DEFAULT_ID};

pub fn router(state: Arc<AppState>, web_dir: PathBuf) -> Router {
    let public = Router::new()
        .route("/api/health", get(health))
        .route("/api/session", get(session))
        .route("/api/setup", post(setup))
        .route("/api/login", post(login))
        .route("/api/logout", post(logout));

    let protected = Router::new()
        .route("/api/routes", get(routes))
        .route("/api/routes/{id}/template", put(route_template_assign))
        .route("/api/status", get(status))
        .route("/api/stats", get(stats))
        .route("/api/stats/stream", get(stats_stream))
        .route("/api/reconcile", post(reconcile))
        .route("/api/settings", get(settings_get).put(settings_update))
        .route("/api/templates", get(templates_list).post(templates_create))
        .route("/api/templates/builtin", get(template_builtin))
        .route("/api/templates/validate", post(template_validate))
        .route("/api/templates/preview", post(template_preview))
        .route(
            "/api/templates/{id}",
            get(template_get)
                .put(template_update)
                .delete(template_delete),
        )
        .layer(middleware::from_fn_with_state(state.clone(), require_admin));

    let index = web_dir.join("index.html");
    let static_files = ServeDir::new(web_dir).fallback(ServeFile::new(index));

    public
        .merge(protected)
        .fallback_service(static_files)
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

async fn health(State(state): State<Arc<AppState>>) -> Json<HealthDto> {
    Json(state.health_response())
}

async fn session(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Json<SessionDto> {
    let needs_setup = !state.credentials.is_configured().await;
    let username = if needs_setup {
        None
    } else {
        session_user(&state, &headers).await
    };
    Json(SessionDto {
        authenticated: username.is_some(),
        needs_setup,
        username,
    })
}

async fn setup(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(input): Json<CredentialsDto>,
) -> Response {
    if state.credentials.is_configured().await {
        return json_error(
            StatusCode::CONFLICT,
            "admin credentials are already configured",
        );
    }
    let username = match validate_credentials(&input) {
        Ok(username) => username,
        Err(message) => return json_error(StatusCode::BAD_REQUEST, message),
    };

    match state
        .credentials
        .setup(username.clone(), input.password)
        .await
    {
        Ok(()) => {
            let token = state.sessions.create().await;
            let mut response = (
                StatusCode::CREATED,
                Json(SessionDto {
                    authenticated: true,
                    needs_setup: false,
                    username: Some(username),
                }),
            )
                .into_response();
            response
                .headers_mut()
                .insert(header::SET_COOKIE, session_cookie(&token, &headers));
            response
        }
        Err(AuthError::AlreadyConfigured) => json_error(
            StatusCode::CONFLICT,
            "admin credentials are already configured",
        ),
        Err(error) => {
            eprintln!("nginz: failed to store admin credentials: {error}");
            json_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "could not store credentials",
            )
        }
    }
}

async fn login(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(input): Json<CredentialsDto>,
) -> Response {
    if !state.credentials.is_configured().await {
        return needs_setup_response();
    }
    if !state
        .credentials
        .verify(input.username.trim(), &input.password)
        .await
    {
        return json_error(StatusCode::UNAUTHORIZED, "invalid username or password");
    }

    let token = state.sessions.create().await;
    let username = state.credentials.username().await;
    let mut response = (
        StatusCode::OK,
        Json(SessionDto {
            authenticated: true,
            needs_setup: false,
            username,
        }),
    )
        .into_response();
    response
        .headers_mut()
        .insert(header::SET_COOKIE, session_cookie(&token, &headers));
    response
}

async fn logout(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    if let Some(token) = session_token(&headers) {
        state.sessions.remove(token).await;
    }
    let mut response = StatusCode::NO_CONTENT.into_response();
    response
        .headers_mut()
        .insert(header::SET_COOKIE, clear_cookie(&headers));
    response
}

async fn routes(State(state): State<Arc<AppState>>) -> Json<RoutesResponse> {
    Json(state.routes_response())
}

async fn status(State(state): State<Arc<AppState>>) -> Json<ApplyStatusDto> {
    Json(state.status_response().await)
}

async fn stats(State(state): State<Arc<AppState>>) -> Json<StatsResponse> {
    Json(state.stats_response().await)
}

async fn reconcile(State(state): State<Arc<AppState>>) -> Json<ReconcileResponse> {
    let queued = state.reconcile_tx.send(()).await.is_ok();
    Json(ReconcileResponse { queued })
}

async fn settings_get(State(state): State<Arc<AppState>>) -> Json<SettingsDto> {
    Json(state.settings_response().await)
}

async fn settings_update(
    State(state): State<Arc<AppState>>,
    Json(input): Json<UpdateSettingsDto>,
) -> Result<Json<SettingsDto>, Response> {
    let settings = Settings {
        addresses: input.addresses,
        console_tls: input.console_tls,
        console_cert: input.console_cert,
        acme_email: input.acme_email,
        acme_staging: input.acme_staging,
        acme_renew_days: input.acme_renew_days,
        acme_dns_provider: input.acme_dns_provider,
    };
    let settings = settings
        .normalized()
        .map_err(|error| json_error(StatusCode::BAD_REQUEST, &error.to_string()))?;
    state
        .update_settings(settings, input.dns_credentials)
        .await
        .map(Json)
        .map_err(|error| {
            eprintln!("nginz: failed to store settings: {error}");
            json_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "could not store settings",
            )
        })
}

async fn route_template_assign(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(input): Json<AssignRouteTemplateDto>,
) -> Result<Json<RoutesResponse>, Response> {
    if let Some(template_id) = &input.template_id {
        state.templates.get(template_id).map_err(template_error)?;
    }
    state
        .assignments
        .set(&id, input.template_id.as_deref())
        .await
        .map_err(template_error)?;
    let _ = state.reconcile_tx.send(()).await;
    Ok(Json(state.routes_response()))
}

async fn templates_list(
    State(state): State<Arc<AppState>>,
) -> Result<Json<TemplatesResponse>, Response> {
    state.templates_response().map(Json).map_err(template_error)
}

async fn template_builtin(State(state): State<Arc<AppState>>) -> Json<TemplateDto> {
    let mut dto = TemplateDto::from(state.templates.builtin());
    dto.route_count = 0;
    Json(dto)
}

async fn template_validate(Json(input): Json<ValidateTemplateDto>) -> Response {
    match nginz_nginx::validate_route_template(&input.body) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => json_error(StatusCode::BAD_REQUEST, &error.to_string()),
    }
}

async fn template_preview(Json(input): Json<PreviewTemplateDto>) -> Response {
    match nginz_nginx::spec::compile_route_spec(&input.spec) {
        Ok((body, upstream_body)) => Json(TemplatePreviewDto {
            body,
            upstream_body,
        })
        .into_response(),
        Err(error) => json_error(StatusCode::BAD_REQUEST, &error.to_string()),
    }
}

async fn template_get(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<TemplateDto>, Response> {
    state.template_dto(&id).map(Json).map_err(template_error)
}

async fn templates_create(
    State(state): State<Arc<AppState>>,
    Json(input): Json<CreateTemplateDto>,
) -> Result<(StatusCode, Json<TemplateDto>), Response> {
    let record = state
        .templates
        .create(&input.name, input.body.as_deref(), input.spec.as_ref())
        .await
        .map_err(template_error)?;
    let _ = state.reconcile_tx.send(()).await;
    Ok((
        StatusCode::CREATED,
        Json(state.template_dto(&record.id).map_err(template_error)?),
    ))
}

async fn template_update(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(input): Json<UpdateTemplateDto>,
) -> Result<Json<TemplateDto>, Response> {
    state
        .templates
        .update(
            &id,
            input.name.as_deref(),
            input.body.as_deref(),
            input.spec.as_ref(),
        )
        .await
        .map_err(template_error)?;
    let _ = state.reconcile_tx.send(()).await;
    state.template_dto(&id).map(Json).map_err(template_error)
}

async fn template_delete(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<StatusCode, Response> {
    if id == DEFAULT_ID {
        return Err(json_error(
            StatusCode::CONFLICT,
            "the default template cannot be deleted",
        ));
    }
    let assigned: Vec<String> = state
        .assignments
        .all()
        .iter()
        .filter(|(_, template)| template.as_str() == id)
        .map(|(route, _)| route.clone())
        .collect();
    if !assigned.is_empty() {
        return Err(json_error(
            StatusCode::CONFLICT,
            &format!(
                "template '{}' is assigned to {} route(s): {}",
                id,
                assigned.len(),
                assigned.join(", ")
            ),
        ));
    }
    state.templates.delete(&id).await.map_err(template_error)?;
    let _ = state.reconcile_tx.send(()).await;
    Ok(StatusCode::NO_CONTENT)
}

fn template_error(error: TemplateError) -> Response {
    match error {
        TemplateError::NotFound(_) => json_error(StatusCode::NOT_FOUND, &error.to_string()),
        TemplateError::AlreadyExists(_) => json_error(StatusCode::CONFLICT, &error.to_string()),
        TemplateError::Invalid(_) | TemplateError::Render(_) => {
            json_error(StatusCode::BAD_REQUEST, &error.to_string())
        }
        error => {
            eprintln!("nginz: template storage failed: {error}");
            json_error(StatusCode::INTERNAL_SERVER_ERROR, "template storage error")
        }
    }
}

async fn stats_stream(
    State(state): State<Arc<AppState>>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let stream = futures::stream::unfold(state, |state| async move {
        tokio::time::sleep(Duration::from_secs(2)).await;
        let payload = serde_json::to_string(&state.stats_response().await)
            .unwrap_or_else(|_| "{}".to_string());
        let event = Event::default().event("stats").data(payload);
        Some((Ok::<Event, Infallible>(event), state))
    });

    Sse::new(stream).keep_alive(KeepAlive::new().interval(Duration::from_secs(15)))
}

/// Gate the protected API behind a valid session cookie. There is
/// deliberately no `WWW-Authenticate` header: browsers must not open their
/// native credential prompt, they must use the React login screen.
async fn require_admin(
    State(state): State<Arc<AppState>>,
    request: Request,
    next: Next,
) -> Response {
    if !state.credentials.is_configured().await {
        return needs_setup_response();
    }
    if let Some(token) = session_token(request.headers()) {
        if state.sessions.valid(token).await {
            return next.run(request).await;
        }
    }
    json_error(StatusCode::UNAUTHORIZED, "authentication required")
}

fn validate_credentials(input: &CredentialsDto) -> Result<String, &'static str> {
    let username = input.username.trim();
    if username.is_empty() || username.len() > 64 {
        return Err("username must be 1-64 characters");
    }
    if username.chars().any(|ch| ch.is_whitespace() || ch == ';') {
        return Err("username may not contain whitespace or ';'");
    }
    if input.password.len() < 8 {
        return Err("password must be at least 8 characters");
    }
    Ok(username.to_string())
}

fn session_token(headers: &HeaderMap) -> Option<&str> {
    for raw in headers.get_all(header::COOKIE).iter() {
        let raw = raw.to_str().ok()?;
        for part in raw.split(';') {
            if let Some((name, value)) = part.trim().split_once('=') {
                if name == SESSION_COOKIE {
                    return Some(value);
                }
            }
        }
    }
    None
}

async fn session_user(state: &Arc<AppState>, headers: &HeaderMap) -> Option<String> {
    let token = session_token(headers)?;
    if state.sessions.valid(token).await {
        state.credentials.username().await
    } else {
        None
    }
}

fn session_cookie(token: &str, headers: &HeaderMap) -> HeaderValue {
    let mut value = format!(
        "{SESSION_COOKIE}={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age={SESSION_TTL_SECONDS}"
    );
    if is_secure(headers) {
        value.push_str("; Secure");
    }
    HeaderValue::from_str(&value).unwrap_or_else(|_| HeaderValue::from_static(""))
}

fn clear_cookie(headers: &HeaderMap) -> HeaderValue {
    let mut value = format!("{SESSION_COOKIE}=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0");
    if is_secure(headers) {
        value.push_str("; Secure");
    }
    HeaderValue::from_str(&value).unwrap_or_else(|_| HeaderValue::from_static(""))
}

fn is_secure(headers: &HeaderMap) -> bool {
    headers
        .get("x-forwarded-proto")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(',').next())
        .map(|value| value.trim().eq_ignore_ascii_case("https"))
        .unwrap_or(false)
}

fn json_error(status: StatusCode, error: &str) -> Response {
    (status, Json(json!({ "error": error }))).into_response()
}

fn needs_setup_response() -> Response {
    (
        StatusCode::SERVICE_UNAVAILABLE,
        Json(json!({ "error": "initial setup required", "needs_setup": true })),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{to_bytes, Body};
    use axum::http::Method;
    use nginz_stats::StatsStore;
    use serde_json::Value;
    use tokio::sync::mpsc;
    use tower::util::ServiceExt;

    use crate::CredentialStore;
    use nginz_nginx::templates::TemplateStore;

    const PASSWORD: &str = "correct-horse-battery";

    async fn test_app(dir: &std::path::Path) -> Router {
        let credentials = Arc::new(
            CredentialStore::load(dir.join("auth/admin.json")).expect("load credential store"),
        );
        let templates = Arc::new(TemplateStore::new(dir));
        templates.init().await.unwrap();
        let assignments = Arc::new(nginz_nginx::templates::RouteTemplateStore::new(dir));
        assignments.init().await.unwrap();
        let settings = Arc::new(crate::settings::SettingsStore::load(dir).unwrap());
        let state = Arc::new(AppState::new(
            dir.to_path_buf(),
            "test".to_string(),
            10_000,
            Arc::new(StatsStore::new(16)),
            mpsc::channel(8).0,
            credentials,
            templates,
            assignments,
            settings,
        ));
        state.publish(
            &nginz_domain::Discovery {
                routes: vec![nginz_domain::Route {
                    id: "web".into(),
                    container: "web".into(),
                    host: "web.example.com".into(),
                    port: 80,
                    upstream_port: 8080,
                    path: "/".into(),
                    tls: false,
                    cert: None,
                    upstream: "web:8080".into(),
                }],
                issues: vec![],
            },
            Some("initial-hash".into()),
        );
        router(state, dir.join("web"))
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "nginz-http-{name}-{}-{}",
            std::process::id(),
            nginz_stats::now_ms()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn request(
        method: Method,
        uri: &str,
        cookie: Option<&str>,
        body: Option<Value>,
    ) -> Request<Body> {
        let mut builder = Request::builder().method(method).uri(uri);
        if let Some(cookie) = cookie {
            builder = builder.header(header::COOKIE, cookie);
        }
        if body.is_some() {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
        }
        let body = body
            .map(|value| Body::from(value.to_string()))
            .unwrap_or_else(Body::empty);
        builder.body(body).unwrap()
    }

    fn session_cookie_from(response: &Response) -> String {
        response
            .headers()
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_string()
    }

    async fn body_text(response: Response) -> String {
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        String::from_utf8_lossy(&bytes).into_owned()
    }

    #[tokio::test]
    async fn setup_is_required_before_data_is_exposed() {
        let dir = temp_dir("setup-required");
        let app = test_app(&dir).await;

        let health = app
            .clone()
            .oneshot(request(Method::GET, "/api/health", None, None))
            .await
            .unwrap();
        assert_eq!(health.status(), StatusCode::OK);

        let routes = app
            .clone()
            .oneshot(request(Method::GET, "/api/routes", None, None))
            .await
            .unwrap();
        assert_eq!(routes.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert!(body_text(routes).await.contains("initial setup required"));

        std::fs::remove_dir_all(dir).ok();
    }

    #[tokio::test]
    async fn setup_login_and_logout_use_cookie_sessions() {
        let dir = temp_dir("session-flow");
        let app = test_app(&dir).await;
        let credentials = json!({ "username": "admin", "password": PASSWORD });

        let setup = app
            .clone()
            .oneshot(request(
                Method::POST,
                "/api/setup",
                None,
                Some(credentials.clone()),
            ))
            .await
            .unwrap();
        assert_eq!(setup.status(), StatusCode::CREATED);
        assert!(setup
            .headers()
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .contains("HttpOnly"));
        let cookie = session_cookie_from(&setup);

        let routes = app
            .clone()
            .oneshot(request(Method::GET, "/api/routes", Some(&cookie), None))
            .await
            .unwrap();
        assert_eq!(routes.status(), StatusCode::OK);

        let logout = app
            .clone()
            .oneshot(request(Method::POST, "/api/logout", Some(&cookie), None))
            .await
            .unwrap();
        assert_eq!(logout.status(), StatusCode::NO_CONTENT);

        let denied = app
            .clone()
            .oneshot(request(Method::GET, "/api/routes", Some(&cookie), None))
            .await
            .unwrap();
        assert_eq!(denied.status(), StatusCode::UNAUTHORIZED);
        assert!(denied.headers().get(header::WWW_AUTHENTICATE).is_none());

        let login = app
            .clone()
            .oneshot(request(Method::POST, "/api/login", None, Some(credentials)))
            .await
            .unwrap();
        assert_eq!(login.status(), StatusCode::OK);
        let cookie = session_cookie_from(&login);
        let routes = app
            .oneshot(request(Method::GET, "/api/routes", Some(&cookie), None))
            .await
            .unwrap();
        assert_eq!(routes.status(), StatusCode::OK);

        std::fs::remove_dir_all(dir).ok();
    }

    #[tokio::test]
    async fn settings_are_protected_and_credentials_are_redacted() {
        let dir = temp_dir("settings");
        let app = test_app(&dir).await;

        let denied = app
            .clone()
            .oneshot(request(Method::GET, "/api/settings", None, None))
            .await
            .unwrap();
        assert_eq!(denied.status(), StatusCode::SERVICE_UNAVAILABLE);

        let setup = app
            .clone()
            .oneshot(request(
                Method::POST,
                "/api/setup",
                None,
                Some(json!({ "username": "admin", "password": PASSWORD })),
            ))
            .await
            .unwrap();
        let cookie = session_cookie_from(&setup);

        let updated = app
            .clone()
            .oneshot(request(
                Method::PUT,
                "/api/settings",
                Some(&cookie),
                Some(json!({
                    "addresses": "*.example.com",
                    "console_tls": false,
                    "console_cert": null,
                    "acme_email": "admin@example.com",
                    "acme_staging": true,
                    "acme_renew_days": 30,
                    "acme_dns_provider": "cloudflare",
                    "dns_credentials": "dns_cloudflare_api_token = secret"
                })),
            ))
            .await
            .unwrap();
        assert_eq!(updated.status(), StatusCode::OK);
        let updated_body = body_text(updated).await;
        assert!(updated_body.contains("\"dns_credentials_configured\":true"));
        assert!(!updated_body.contains("secret"));
        assert!(!std::fs::read_to_string(dir.join("settings.json"))
            .unwrap()
            .contains("secret"));
        assert_eq!(
            std::fs::read_to_string(dir.join("acme/dns-credentials.ini")).unwrap(),
            "dns_cloudflare_api_token = secret"
        );

        let invalid = app
            .clone()
            .oneshot(request(
                Method::PUT,
                "/api/settings",
                Some(&cookie),
                Some(json!({
                    "addresses": "",
                    "console_tls": true,
                    "console_cert": null,
                    "acme_email": null,
                    "acme_staging": false,
                    "acme_renew_days": 30,
                    "acme_dns_provider": null
                })),
            ))
            .await
            .unwrap();
        assert_eq!(invalid.status(), StatusCode::BAD_REQUEST);

        std::fs::remove_dir_all(dir).ok();
    }

    #[tokio::test]
    async fn templates_are_protected_and_validated() {
        let dir = temp_dir("templates");
        let app = test_app(&dir).await;

        let setup = app
            .clone()
            .oneshot(request(
                Method::POST,
                "/api/setup",
                None,
                Some(json!({ "username": "admin", "password": PASSWORD })),
            ))
            .await
            .unwrap();
        let cookie = session_cookie_from(&setup);

        let unauthenticated = app
            .clone()
            .oneshot(request(Method::GET, "/api/templates", None, None))
            .await
            .unwrap();
        assert_eq!(unauthenticated.status(), StatusCode::UNAUTHORIZED);

        let list = app
            .clone()
            .oneshot(request(Method::GET, "/api/templates", Some(&cookie), None))
            .await
            .unwrap();
        assert_eq!(list.status(), StatusCode::OK);
        let body = body_text(list).await;
        assert!(body.contains("\"default_template_id\":\"default\""));
        assert!(body.contains("\"active\"") == false);

        let bad = app
            .clone()
            .oneshot(request(
                Method::POST,
                "/api/templates",
                Some(&cookie),
                Some(json!({ "name": "Broken", "body": "{{ missing_variable }}" })),
            ))
            .await
            .unwrap();
        assert_eq!(bad.status(), StatusCode::BAD_REQUEST);

        let bad_block = app
            .clone()
            .oneshot(request(
                Method::POST,
                "/api/templates",
                Some(&cookie),
                Some(json!({ "name": "Server", "body": "server { listen 80; }" })),
            ))
            .await
            .unwrap();
        assert_eq!(bad_block.status(), StatusCode::BAD_REQUEST);

        let created = app
            .clone()
            .oneshot(request(
                Method::POST,
                "/api/templates",
                Some(&cookie),
                Some(json!({
                    "name": "Custom",
                    "body": "proxy_pass http://{{ upstream_name }};\nproxy_read_timeout 120s;\n"
                })),
            ))
            .await
            .unwrap();
        assert_eq!(created.status(), StatusCode::CREATED);
        assert!(body_text(created).await.contains("\"id\":\"custom\""));

        let assigned = app
            .clone()
            .oneshot(request(
                Method::PUT,
                "/api/routes/web/template",
                Some(&cookie),
                Some(json!({ "template_id": "custom" })),
            ))
            .await
            .unwrap();
        assert_eq!(assigned.status(), StatusCode::OK);
        let assigned_body = body_text(assigned).await;
        assert!(
            assigned_body.contains("\"template_id\":\"custom\""),
            "assigned routes: {assigned_body}"
        );

        let delete_assigned = app
            .clone()
            .oneshot(request(
                Method::DELETE,
                "/api/templates/custom",
                Some(&cookie),
                None,
            ))
            .await
            .unwrap();
        assert_eq!(delete_assigned.status(), StatusCode::CONFLICT);

        let cleared = app
            .clone()
            .oneshot(request(
                Method::PUT,
                "/api/routes/web/template",
                Some(&cookie),
                Some(json!({ "template_id": null })),
            ))
            .await
            .unwrap();
        assert_eq!(cleared.status(), StatusCode::OK);
        let cleared_body = body_text(cleared).await;
        assert!(cleared_body.contains("\"template_id\":\"default\""));
        assert!(!cleared_body.contains("\"template_id\":\"custom\""));

        let deleted = app
            .clone()
            .oneshot(request(
                Method::DELETE,
                "/api/templates/custom",
                Some(&cookie),
                None,
            ))
            .await
            .unwrap();
        assert_eq!(deleted.status(), StatusCode::NO_CONTENT);

        let delete_default = app
            .clone()
            .oneshot(request(
                Method::DELETE,
                "/api/templates/default",
                Some(&cookie),
                None,
            ))
            .await
            .unwrap();
        assert_eq!(delete_default.status(), StatusCode::CONFLICT);

        std::fs::remove_dir_all(dir).ok();
    }
}
