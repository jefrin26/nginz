//! HTTP surface: the React app's only route into the system.
//!
//! React never talks to Podman or nginx directly. Every response here is a
//! view-shaped DTO; SSE pushes live stats on the same shapes.
//!
//! When `NGINZ_ADMIN_PASSWORD` is set, the whole console and API are behind
//! HTTP Basic auth, except `/api/health` (used by container health checks).

use axum::extract::{Request, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine as _;
use futures::Stream;
use std::convert::Infallible;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;

use crate::dto::{
    ApplyStatusDto, ConfigDto, HealthDto, ReconcileResponse, RoutesResponse, StatsResponse,
};
use crate::state::{AdminAuth, AppState};

pub fn router(state: Arc<AppState>, web_dir: PathBuf) -> Router {
    let api = Router::new()
        .route("/api/health", get(health))
        .route("/api/routes", get(routes))
        .route("/api/status", get(status))
        .route("/api/stats", get(stats))
        .route("/api/stats/stream", get(stats_stream))
        .route("/api/config", get(config))
        .route("/api/reconcile", post(reconcile));

    let index = web_dir.join("index.html");
    let static_files = ServeDir::new(web_dir).fallback(ServeFile::new(index));

    api.fallback_service(static_files)
        .layer(TraceLayer::new_for_http())
        .layer(middleware::from_fn_with_state(state.clone(), require_admin))
        .with_state(state)
}

async fn health(State(state): State<Arc<AppState>>) -> Json<HealthDto> {
    Json(state.health_response())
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

async fn config(State(state): State<Arc<AppState>>) -> Json<ConfigDto> {
    Json(state.config_response().await)
}

async fn reconcile(State(state): State<Arc<AppState>>) -> Json<ReconcileResponse> {
    let queued = state.reconcile_tx.send(()).await.is_ok();
    Json(ReconcileResponse { queued })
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

/// Gate everything behind HTTP Basic auth. `/api/health` stays open so a
/// container health check does not need the password.
async fn require_admin(
    State(state): State<Arc<AppState>>,
    request: Request,
    next: Next,
) -> Response {
    let Some(admin) = state.admin.as_ref() else {
        return next.run(request).await;
    };
    if request.uri().path() == "/api/health" {
        return next.run(request).await;
    }
    if authorized(request.headers(), admin) {
        next.run(request).await
    } else {
        challenge()
    }
}

fn authorized(headers: &HeaderMap, admin: &AdminAuth) -> bool {
    let Some(value) = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
    else {
        return false;
    };
    let Some(encoded) = value
        .strip_prefix("Basic ")
        .or_else(|| value.strip_prefix("basic "))
    else {
        return false;
    };
    let Ok(decoded) = BASE64_STANDARD.decode(encoded.trim()) else {
        return false;
    };
    let Ok(decoded) = String::from_utf8(decoded) else {
        return false;
    };
    let Some((user, password)) = decoded.split_once(':') else {
        return false;
    };
    constant_time_eq(user, &admin.user) && constant_time_eq(password, &admin.password)
}

/// Compare without an early exit. Not a substitute for TLS, but it keeps the
/// password out of a timing side channel for free.
fn constant_time_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut diff = (a.len() ^ b.len()) as u32;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= u32::from(x ^ y);
    }
    diff == 0
}

fn challenge() -> Response {
    (
        StatusCode::UNAUTHORIZED,
        [(
            header::WWW_AUTHENTICATE,
            "Basic realm=\"nginz\", charset=\"UTF-8\"",
        )],
        "authentication required",
    )
        .into_response()
}
