//! The server-side ViewModel: view-shaped DTOs plus the mapping from the
//! domain Model. These are the only types that cross to React, and TypeScript
//! bindings are generated from them (`ts-rs`), so the UI cannot drift.

use nginz_domain::{ContainerStat, Issue, Route};
use nginz_nginx::spec::{RouteTemplateSpec, TemplateSource};
use nginz_stats::{NginxStats, Sample};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::settings::Settings;

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct IssueDto {
    pub container: String,
    pub code: String,
    pub message: String,
}

impl From<&Issue> for IssueDto {
    fn from(issue: &Issue) -> Self {
        Self {
            container: issue.container.clone(),
            code: issue.code.clone(),
            message: issue.message.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RouteDto {
    pub id: String,
    pub container: String,
    pub host: String,
    pub port: u16,
    pub path: String,
    pub tls: bool,
    pub cert: Option<String>,
    pub upstream: String,
    /// Saved template assigned to this route (defaults to `default`).
    pub template_id: String,
    pub template_name: Option<String>,
}

impl From<&Route> for RouteDto {
    fn from(route: &Route) -> Self {
        Self {
            id: route.id.clone(),
            container: route.container.clone(),
            host: route.host.clone(),
            port: route.port,
            path: route.path.clone(),
            tls: route.tls,
            cert: route.cert.clone(),
            upstream: route.upstream.clone(),
            template_id: nginz_nginx::templates::DEFAULT_ID.to_string(),
            template_name: None,
        }
    }
}

/// Request body for assigning (or clearing, with `null`) a route's template.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AssignRouteTemplateDto {
    pub template_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RoutesResponse {
    pub routes: Vec<RouteDto>,
    pub issues: Vec<IssueDto>,
    pub render_hash: Option<String>,
    #[ts(type = "number")]
    pub last_reconcile_ms: Option<u64>,
    pub stale: bool,
    pub source_error: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ApplyStatusDto {
    /// `None` means no agent response yet (still pending).
    pub ok: Option<bool>,
    pub hash: Option<String>,
    pub error: Option<String>,
    #[ts(type = "number")]
    pub checked_ms: Option<u64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct NginxStatsDto {
    #[ts(type = "number")]
    pub active: u64,
    #[ts(type = "number")]
    pub accepts: u64,
    #[ts(type = "number")]
    pub handled: u64,
    #[ts(type = "number")]
    pub requests: u64,
    #[ts(type = "number")]
    pub reading: u64,
    #[ts(type = "number")]
    pub writing: u64,
    #[ts(type = "number")]
    pub waiting: u64,
}

impl From<&NginxStats> for NginxStatsDto {
    fn from(stats: &NginxStats) -> Self {
        Self {
            active: stats.active,
            accepts: stats.accepts,
            handled: stats.handled,
            requests: stats.requests,
            reading: stats.reading,
            writing: stats.writing,
            waiting: stats.waiting,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ContainerStatDto {
    pub id: String,
    pub name: String,
    pub cpu_percent: Option<f64>,
    #[ts(type = "number | null")]
    pub mem_used: Option<u64>,
    #[ts(type = "number | null")]
    pub mem_limit: Option<u64>,
    #[ts(type = "number")]
    pub net_rx: u64,
    #[ts(type = "number")]
    pub net_tx: u64,
}

impl From<&ContainerStat> for ContainerStatDto {
    fn from(stat: &ContainerStat) -> Self {
        Self {
            id: stat.id.clone(),
            name: stat.name.clone(),
            cpu_percent: stat.cpu_percent,
            mem_used: stat.mem_used,
            mem_limit: stat.mem_limit,
            net_rx: stat.net_rx,
            net_tx: stat.net_tx,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SampleDto {
    #[ts(type = "number")]
    pub ts_ms: u64,
    pub nginx: Option<NginxStatsDto>,
    pub containers: Vec<ContainerStatDto>,
}

impl SampleDto {
    pub fn from_sample(sample: &Sample) -> Self {
        Self {
            ts_ms: sample.ts_ms,
            nginx: sample.nginx.as_ref().map(NginxStatsDto::from),
            containers: sample
                .containers
                .iter()
                .map(ContainerStatDto::from)
                .collect(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct StatsResponse {
    pub latest: Option<SampleDto>,
    pub series: Vec<SampleDto>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct HealthDto {
    pub status: String,
    pub version: String,
    pub source: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ReconcileResponse {
    pub queued: bool,
}

/// Credentials submitted by the first-run setup screen or the login screen.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CredentialsDto {
    pub username: String,
    pub password: String,
}

/// Public session state used by the React app to decide which screen to show.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SessionDto {
    pub authenticated: bool,
    pub needs_setup: bool,
    pub username: Option<String>,
}

/// Operator-facing deployment settings. DNS credentials are never included;
/// `dns_credentials_configured` only reports whether a credentials file exists.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SettingsDto {
    pub addresses: String,
    pub console_tls: bool,
    pub console_cert: Option<String>,
    pub acme_email: Option<String>,
    pub acme_staging: bool,
    #[ts(type = "number")]
    pub acme_renew_days: u64,
    pub acme_dns_provider: Option<String>,
    pub dns_credentials_configured: bool,
}

impl SettingsDto {
    pub fn from_settings(settings: &Settings, dns_credentials_configured: bool) -> Self {
        Self {
            addresses: settings.addresses.clone(),
            console_tls: settings.console_tls,
            console_cert: settings.console_cert.clone(),
            acme_email: settings.acme_email.clone(),
            acme_staging: settings.acme_staging,
            acme_renew_days: settings.acme_renew_days,
            acme_dns_provider: settings.acme_dns_provider.clone(),
            dns_credentials_configured,
        }
    }
}

/// Settings submitted by the admin console. A missing `dns_credentials` keeps
/// the existing secret; an empty string removes it.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct UpdateSettingsDto {
    pub addresses: String,
    pub console_tls: bool,
    pub console_cert: Option<String>,
    pub acme_email: Option<String>,
    pub acme_staging: bool,
    #[ts(type = "number")]
    pub acme_renew_days: u64,
    pub acme_dns_provider: Option<String>,
    #[ts(optional)]
    pub dns_credentials: Option<String>,
}

/// Summary of a saved config template (no body, for list/dropdown views).
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TemplateSummaryDto {
    pub id: String,
    pub name: String,
    pub hash: String,
    #[ts(type = "number")]
    pub lines: usize,
    #[ts(type = "number | null")]
    pub updated_ms: Option<u64>,
    pub source: TemplateSourceDto,
    /// How many discovered routes currently use this template.
    #[ts(type = "number")]
    pub route_count: usize,
}

/// A saved config template including its Minijinja body.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TemplateDto {
    pub id: String,
    pub name: String,
    pub body: String,
    #[ts(optional)]
    pub upstream_body: Option<String>,
    pub hash: String,
    #[ts(type = "number")]
    pub lines: usize,
    #[ts(type = "number | null")]
    pub updated_ms: Option<u64>,
    pub source: TemplateSourceDto,
    pub spec: Option<RouteTemplateSpec>,
    /// How many discovered routes currently use this template.
    #[ts(type = "number")]
    pub route_count: usize,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum TemplateSourceDto {
    Script,
    Gui,
}

impl From<TemplateSource> for TemplateSourceDto {
    fn from(source: TemplateSource) -> Self {
        match source {
            TemplateSource::Script => Self::Script,
            TemplateSource::Gui => Self::Gui,
        }
    }
}

impl From<nginz_nginx::templates::TemplateRecord> for TemplateDto {
    fn from(record: nginz_nginx::templates::TemplateRecord) -> Self {
        Self {
            id: record.id,
            name: record.name,
            body: record.body,
            upstream_body: record.upstream_body,
            hash: record.hash,
            lines: record.lines,
            updated_ms: record.updated_ms,
            source: record.source.into(),
            spec: record.spec,
            route_count: 0,
        }
    }
}

impl From<&TemplateDto> for TemplateSummaryDto {
    fn from(template: &TemplateDto) -> Self {
        Self {
            id: template.id.clone(),
            name: template.name.clone(),
            hash: template.hash.clone(),
            lines: template.lines,
            updated_ms: template.updated_ms,
            source: template.source,
            route_count: template.route_count,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TemplatesResponse {
    pub default_template_id: String,
    pub templates: Vec<TemplateSummaryDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CreateTemplateDto {
    pub name: String,
    #[ts(optional)]
    pub body: Option<String>,
    #[ts(optional)]
    pub spec: Option<RouteTemplateSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct UpdateTemplateDto {
    pub name: Option<String>,
    #[ts(optional)]
    pub body: Option<String>,
    #[ts(optional)]
    pub spec: Option<RouteTemplateSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ValidateTemplateDto {
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PreviewTemplateDto {
    pub spec: RouteTemplateSpec,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TemplatePreviewDto {
    pub body: String,
    #[ts(optional)]
    pub upstream_body: Option<String>,
}
