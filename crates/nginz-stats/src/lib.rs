//! Traffic and resource telemetry for the admin console.
//!
//! v1 sources: nginx `stub_status` (global) + Podman container stats. The
//! access-log parser (per-route breakdown) is a deliberate v1.5 follow-up.
//! Samples live in a bounded in-memory ring buffer: lossy on purpose, never a
//! source of truth.

use nginz_domain::ContainerStat;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::RwLock;

#[derive(Debug, thiserror::Error)]
pub enum StatsError {
    #[error("http: {0}")]
    Http(#[from] reqwest::Error),
    #[error("parse: {0}")]
    Parse(String),
}

/// The counters nginx exposes at `stub_status`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NginxStats {
    pub active: u64,
    pub accepts: u64,
    pub handled: u64,
    pub requests: u64,
    pub reading: u64,
    pub writing: u64,
    pub waiting: u64,
}

/// Parse the three-line `stub_status` body:
/// ```text
/// Active connections: 291
/// server accepts handled requests
///  16630948 16630948 31070465
/// Reading: 6 Writing: 179 Waiting: 106
/// ```
pub fn parse_stub_status(body: &str) -> Result<NginxStats, StatsError> {
    let mut stats = NginxStats::default();
    let mut saw_counters = false;

    for line in body.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if let Some(rest) = line.strip_prefix("Active connections:") {
            stats.active = rest
                .trim()
                .parse()
                .map_err(|_| StatsError::Parse(format!("active connections: '{rest}'")))?;
        } else if let Some(rest) = line.strip_prefix("Reading:") {
            // "Reading: 6 Writing: 179 Waiting: 106"
            let mut parts = rest.split_whitespace();
            let reading = parts.next().unwrap_or_default();
            let _writing_label = parts.next();
            let writing = parts.next().unwrap_or_default();
            let _waiting_label = parts.next();
            let waiting = parts.next().unwrap_or_default();
            stats.reading = reading
                .parse()
                .map_err(|_| StatsError::Parse(format!("reading: '{reading}'")))?;
            stats.writing = writing
                .parse()
                .map_err(|_| StatsError::Parse(format!("writing: '{writing}'")))?;
            stats.waiting = waiting
                .parse()
                .map_err(|_| StatsError::Parse(format!("waiting: '{waiting}'")))?;
        } else if line.starts_with("server accepts handled requests") {
            continue;
        } else {
            let nums: Vec<&str> = line.split_whitespace().collect();
            if nums.len() == 3 && nums.iter().all(|n| n.parse::<u64>().is_ok()) {
                stats.accepts = nums[0].parse().unwrap_or(0);
                stats.handled = nums[1].parse().unwrap_or(0);
                stats.requests = nums[2].parse().unwrap_or(0);
                saw_counters = true;
            }
        }
    }

    if !saw_counters && stats.active == 0 && stats.requests == 0 {
        return Err(StatsError::Parse("no stub_status counters found".into()));
    }
    Ok(stats)
}

pub async fn fetch_stub_status(
    client: &reqwest::Client,
    url: &str,
) -> Result<NginxStats, StatsError> {
    let body = client
        .get(url)
        .timeout(Duration::from_secs(2))
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    parse_stub_status(&body)
}

/// Owns the HTTP client so binaries don't need a `reqwest` dependency.
pub struct StubStatusPoller {
    client: reqwest::Client,
    url: String,
}

impl StubStatusPoller {
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            client: reqwest::Client::new(),
            url: url.into(),
        }
    }

    pub async fn fetch(&self) -> Result<NginxStats, StatsError> {
        fetch_stub_status(&self.client, &self.url).await
    }
}

/// One point in time: nginx counters + the containers behind them.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Sample {
    pub ts_ms: u64,
    pub nginx: Option<NginxStats>,
    pub containers: Vec<ContainerStat>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct StatsSnapshot {
    pub latest: Option<Sample>,
    pub series: Vec<Sample>,
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Bounded ring buffer. `capacity` is in samples.
pub struct StatsStore {
    capacity: usize,
    inner: RwLock<VecDeque<Sample>>,
}

impl StatsStore {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            inner: RwLock::new(VecDeque::with_capacity(capacity.max(1))),
        }
    }

    pub async fn push(&self, sample: Sample) {
        let mut ring = self.inner.write().await;
        if ring.len() == self.capacity {
            ring.pop_front();
        }
        ring.push_back(sample);
    }

    pub async fn snapshot(&self) -> StatsSnapshot {
        let ring = self.inner.read().await;
        let latest = ring.back().cloned();
        let series = ring.iter().cloned().collect();
        StatsSnapshot { latest, series }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BODY: &str = "Active connections: 291\nserver accepts handled requests\n 16630948 16630948 31070465\nReading: 6 Writing: 179 Waiting: 106\n";

    #[test]
    fn parses_stub_status() {
        let s = parse_stub_status(BODY).unwrap();
        assert_eq!(s.active, 291);
        assert_eq!(s.accepts, 16_630_948);
        assert_eq!(s.requests, 31_070_465);
        assert_eq!(s.reading, 6);
        assert_eq!(s.writing, 179);
        assert_eq!(s.waiting, 106);
    }

    #[tokio::test]
    async fn ring_buffer_is_bounded() {
        let store = StatsStore::new(2);
        for i in 0..5 {
            store
                .push(Sample {
                    ts_ms: i,
                    ..Default::default()
                })
                .await;
        }
        let snap = store.snapshot().await;
        assert_eq!(snap.series.len(), 2);
        assert_eq!(snap.latest.unwrap().ts_ms, 4);
    }
}
