//! Container discovery and resource sampling via the Podman Docker-compatible
//! API over its unix socket.
//!
//! `ContainerSource` is the seam that makes the rest of the stack testable:
//! the reconciler depends on the trait, not on `bollard`. `StaticSource`
//! provides a deterministic dataset for local development and tests.

use async_trait::async_trait;
use bollard::errors::Error as BollardError;
use bollard::models::{ContainerStatsResponse, ContainerSummaryStateEnum, NetworkCreateRequest};
use bollard::query_parameters::{
    ListContainersOptions, ListContainersOptionsBuilder, StatsOptionsBuilder,
};
use bollard::{ClientVersion, Docker};
use futures::StreamExt;
use nginz_domain::{ContainerInfo, ContainerStat};
use std::collections::{BTreeMap, HashMap};

/// The user-defined network nginz shares with the containers it routes to.
/// Discovery is restricted to this network so a labelled container on another
/// network can never produce an upstream name that breaks `nginx -t`.
pub const NGINZ_NETWORK: &str = "nginz-net";

#[derive(Debug, thiserror::Error)]
pub enum SourceError {
    #[error("podman: {0}")]
    Podman(String),
}

#[async_trait]
pub trait ContainerSource: Send + Sync {
    async fn containers(&self) -> Result<Vec<ContainerInfo>, SourceError>;
    async fn stats(&self) -> Result<Vec<ContainerStat>, SourceError>;
}

pub struct PodmanSource {
    docker: Docker,
}

impl PodmanSource {
    /// Connect to the Podman socket and ensure `nginz-net` exists. Rootless
    /// default is `$XDG_RUNTIME_DIR/podman/podman.sock`; mount it into the
    /// control container and pass that path.
    pub async fn connect(socket_path: &str) -> Result<Self, SourceError> {
        let version = ClientVersion {
            major_version: 1,
            minor_version: 41,
        };
        let docker = Docker::connect_with_unix(socket_path, 120, &version)
            .map_err(|e| SourceError::Podman(e.to_string()))?;
        match docker.inspect_network(NGINZ_NETWORK, None).await {
            Ok(_) => {}
            Err(BollardError::DockerResponseServerError {
                status_code: 404, ..
            }) => {
                docker
                    .create_network(NetworkCreateRequest {
                        name: NGINZ_NETWORK.to_string(),
                        driver: Some("bridge".to_string()),
                        ..Default::default()
                    })
                    .await
                    .map_err(|e| {
                        SourceError::Podman(format!("create network {NGINZ_NETWORK}: {e}"))
                    })?;
                tracing::info!(network = NGINZ_NETWORK, "created nginz network");
            }
            Err(error) => {
                return Err(SourceError::Podman(format!(
                    "inspect network {NGINZ_NETWORK}: {error}"
                )));
            }
        }
        Ok(Self { docker })
    }
}

/// Only running containers attached to `nginz-net` are eligible for routing
/// and resource sampling.
fn list_options() -> ListContainersOptions {
    let mut filters = HashMap::new();
    filters.insert("network", vec![NGINZ_NETWORK]);
    ListContainersOptionsBuilder::new()
        .all(false)
        .filters(&filters)
        .build()
}

#[async_trait]
impl ContainerSource for PodmanSource {
    async fn containers(&self) -> Result<Vec<ContainerInfo>, SourceError> {
        let summary = self
            .docker
            .list_containers(Some(list_options()))
            .await
            .map_err(|e| SourceError::Podman(e.to_string()))?;

        let mut out = Vec::with_capacity(summary.len());
        for container in summary {
            if container.state != Some(ContainerSummaryStateEnum::RUNNING) {
                continue;
            }
            let name = container
                .names
                .and_then(|names| names.into_iter().next())
                .map(|name| name.trim_start_matches('/').to_string())
                .unwrap_or_default();
            if name.is_empty() {
                continue;
            }
            let labels: BTreeMap<String, String> =
                container.labels.unwrap_or_default().into_iter().collect();
            out.push(ContainerInfo {
                id: container.id.unwrap_or_default(),
                name,
                labels,
            });
        }
        Ok(out)
    }

    async fn stats(&self) -> Result<Vec<ContainerStat>, SourceError> {
        let containers = self.containers().await?;
        let mut out = Vec::with_capacity(containers.len());
        for container in containers {
            let options = StatsOptionsBuilder::new()
                .stream(false)
                .one_shot(true)
                .build();
            let mut stream = self.docker.stats(&container.name, Some(options));
            match stream.next().await {
                Some(Ok(stats)) => {
                    out.push(to_container_stat(&container.name, &container.id, &stats))
                }
                Some(Err(error)) => {
                    tracing::warn!(container = %container.name, %error, "podman stats failed");
                }
                None => {}
            }
        }
        Ok(out)
    }
}

fn to_container_stat(name: &str, id: &str, stats: &ContainerStatsResponse) -> ContainerStat {
    let memory = stats.memory_stats.as_ref();
    let (net_rx, net_tx) = stats
        .networks
        .as_ref()
        .map(|nets| {
            nets.values().fold((0u64, 0u64), |(rx, tx), net| {
                (
                    rx.saturating_add(net.rx_bytes.unwrap_or(0)),
                    tx.saturating_add(net.tx_bytes.unwrap_or(0)),
                )
            })
        })
        .unwrap_or((0, 0));

    ContainerStat {
        id: id.to_string(),
        name: name.to_string(),
        cpu_percent: cpu_percent(stats),
        mem_used: memory.and_then(|m| m.usage),
        mem_limit: memory.and_then(|m| m.limit),
        net_rx,
        net_tx,
    }
}

/// Docker's CPU formula: `(cpu_delta / system_delta) * online_cpus * 100`.
/// Returns `None` when the sample lacks a usable delta (e.g. first sample).
fn cpu_percent(stats: &ContainerStatsResponse) -> Option<f64> {
    let current = stats.cpu_stats.as_ref()?;
    let previous = stats.precpu_stats.as_ref()?;
    let total = current.cpu_usage.as_ref()?.total_usage?;
    let previous_total = previous.cpu_usage.as_ref()?.total_usage?;
    let system = current.system_cpu_usage?;
    let previous_system = previous.system_cpu_usage?;
    if system <= previous_system || total < previous_total {
        return None;
    }
    let cpu_delta = (total - previous_total) as f64;
    let system_delta = (system - previous_system) as f64;
    let cpus = current.online_cpus.unwrap_or(1) as f64;
    Some((cpu_delta / system_delta) * cpus * 100.0)
}

/// Deterministic fixture source for `NGINZ_SOURCE=static` and tests.
pub struct StaticSource;

#[async_trait]
impl ContainerSource for StaticSource {
    async fn containers(&self) -> Result<Vec<ContainerInfo>, SourceError> {
        let labels = |pairs: &[(&str, &str)]| -> BTreeMap<String, String> {
            pairs
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect()
        };
        Ok(vec![
            ContainerInfo {
                id: "c0ffee".into(),
                name: "whoami".into(),
                labels: labels(&[
                    (nginz_domain::LABEL_ENABLE, "true"),
                    (nginz_domain::LABEL_HOST, "whoami.nginz.local"),
                    (nginz_domain::LABEL_PORT, "80"),
                ]),
            },
            ContainerInfo {
                id: "c0ffee2".into(),
                name: "api".into(),
                labels: labels(&[
                    (nginz_domain::LABEL_ENABLE, "true"),
                    (nginz_domain::LABEL_HOST, "api.nginz.local"),
                    (nginz_domain::LABEL_PORT, "8080"),
                    (nginz_domain::LABEL_PATH, "/v1"),
                ]),
            },
            ContainerInfo {
                id: "c0ffee3".into(),
                name: "web".into(),
                labels: labels(&[
                    (nginz_domain::LABEL_ENABLE, "true"),
                    (nginz_domain::LABEL_HOST, "web.nginz.local"),
                    (nginz_domain::LABEL_PORT, "3000"),
                    (nginz_domain::LABEL_TLS, "true"),
                    (nginz_domain::LABEL_CERT, "wildcard"),
                ]),
            },
            ContainerInfo {
                id: "c0ffee4".into(),
                name: "broken".into(),
                labels: labels(&[
                    (nginz_domain::LABEL_ENABLE, "true"),
                    (nginz_domain::LABEL_HOST, "bad host; evil"),
                    (nginz_domain::LABEL_PORT, "80"),
                ]),
            },
            ContainerInfo {
                id: "c0ffee5".into(),
                name: "postgres".into(),
                labels: labels(&[("app", "db")]),
            },
        ])
    }

    async fn stats(&self) -> Result<Vec<ContainerStat>, SourceError> {
        Ok(vec![
            ContainerStat {
                id: "c0ffee".into(),
                name: "whoami".into(),
                cpu_percent: Some(0.8),
                mem_used: Some(14_204_928),
                mem_limit: Some(536_870_912),
                net_rx: 1_204_512,
                net_tx: 880_640,
            },
            ContainerStat {
                id: "c0ffee2".into(),
                name: "api".into(),
                cpu_percent: Some(12.4),
                mem_used: Some(96_468_992),
                mem_limit: Some(1_073_741_824),
                net_rx: 9_082_112,
                net_tx: 4_112_720,
            },
            ContainerStat {
                id: "c0ffee3".into(),
                name: "web".into(),
                cpu_percent: Some(2.1),
                mem_used: Some(41_943_040),
                mem_limit: Some(536_870_912),
                net_rx: 2_004_112,
                net_tx: 1_904_512,
            },
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovery_is_scoped_to_nginz_net() {
        let options = list_options();
        assert!(!options.all);
        assert_eq!(
            options.filters.as_ref().and_then(|f| f.get("network")),
            Some(&vec![NGINZ_NETWORK.to_string()])
        );
    }
}
