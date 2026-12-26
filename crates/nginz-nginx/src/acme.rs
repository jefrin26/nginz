//! ACME certificate intent and status shared between the Rust control plane
//! and the certbot daemon in the nginx image.
//!
//! The control plane owns *intent*: it derives which certificate slugs need
//! which SANs from the route labels and the console vhost, and writes
//! `/config/acme/desired.json` atomically. The certbot daemon owns *issuance*:
//! it reads that file, obtains/renews certs into `/config/letsencrypt/live/<slug>/`,
//! and publishes `/config/acme/status.json`. Both live on the shared config
//! volume so neither process needs to signal the other.

use crate::{cert_ready, ConsoleVhost};
use nginz_domain::{Issue, Route};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesiredCert {
    pub slug: String,
    pub domains: Vec<String>,
    /// `http-01` for exact DNS names, `dns-01` when any SAN is a wildcard.
    pub challenge: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesiredCerts {
    pub certs: Vec<DesiredCert>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CertStatus {
    pub slug: String,
    /// `ok`, `pending`, or `error`.
    pub status: String,
    #[serde(default)]
    pub domains: Vec<String>,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AcmeStatus {
    #[serde(default)]
    pub certs: Vec<CertStatus>,
}

/// Derive the desired certificates from the deployment's TLS config. Each
/// `nginz.cert=<slug>` (and the console certificate setting) names one SAN
/// certificate; all TLS hostnames using that slug become its SANs.
pub fn desired_certs(routes: &[Route], console: Option<&ConsoleVhost>) -> DesiredCerts {
    let mut by_slug: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for route in routes {
        if route.tls {
            if let Some(cert) = &route.cert {
                let names = by_slug.entry(cert.clone()).or_default();
                if !names.contains(&route.host) {
                    names.push(route.host.clone());
                }
            }
        }
    }
    if let Some(console) = console {
        if console.tls {
            if let Some(cert) = &console.cert {
                let names = by_slug.entry(cert.clone()).or_default();
                for name in &console.names {
                    if !names.contains(name) {
                        names.push(name.clone());
                    }
                }
                for target in &console.merged {
                    if !names.contains(&target.host) {
                        names.push(target.host.clone());
                    }
                }
            }
        }
    }

    let certs = by_slug
        .into_iter()
        .filter(|(_, names)| !names.is_empty())
        .map(|(slug, domains)| {
            let challenge = if domains.iter().any(|d| d.starts_with("*.")) {
                "dns-01"
            } else {
                "http-01"
            };
            DesiredCert {
                slug,
                domains,
                challenge: challenge.to_string(),
            }
        })
        .collect();
    DesiredCerts { certs }
}

/// Atomically publish the desired cert set, skipping writes when unchanged.
pub fn write_desired(config_dir: &Path, desired: &DesiredCerts) -> std::io::Result<bool> {
    let dir = config_dir.join("acme");
    fs::create_dir_all(dir.join("www").join(".well-known").join("acme-challenge"))?;
    let path = dir.join("desired.json");
    let json = serde_json::to_string_pretty(desired)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
    if fs::read_to_string(&path).ok().as_deref() == Some(json.as_str()) {
        return Ok(false);
    }
    let tmp = config_dir
        .join(".tmp")
        .join(format!("desired.json.tmp.{}", std::process::id()));
    fs::create_dir_all(tmp.parent().unwrap())?;
    {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(json.as_bytes())?;
        file.sync_all()?;
    }
    fs::rename(&tmp, &path)?;
    Ok(true)
}

pub fn read_status(config_dir: &Path) -> Option<AcmeStatus> {
    let raw = fs::read_to_string(config_dir.join("acme").join("status.json")).ok()?;
    serde_json::from_str(&raw).ok()
}

/// Surface certificate issuance state as route issues so the console never
/// claims a TLS host is ready before certbot has issued its certificate.
pub fn cert_issues(
    config_dir: &Path,
    routes: &[Route],
    console: Option<&ConsoleVhost>,
    status: Option<&AcmeStatus>,
    dns_provider_configured: bool,
) -> Vec<Issue> {
    let status_by_slug: BTreeMap<&str, &CertStatus> = status
        .map(|s| s.certs.iter().map(|c| (c.slug.as_str(), c)).collect())
        .unwrap_or_default();

    let mut claims: Vec<(String, String)> = Vec::new(); // (slug, container)
    for route in routes {
        if route.tls {
            if let Some(cert) = &route.cert {
                claims.push((cert.clone(), route.container.clone()));
            }
        }
    }
    if let Some(console) = console {
        if console.tls {
            if let Some(cert) = &console.cert {
                claims.push((cert.clone(), "nginz-control".to_string()));
            }
        }
    }

    let mut issues = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for (slug, container) in claims {
        if !seen.insert(slug.clone()) {
            continue;
        }
        if cert_ready(config_dir, &slug) {
            continue;
        }
        let entry = status_by_slug.get(slug.as_str()).copied();
        let (code, message) = match entry.and_then(|c| c.error.as_deref()).filter(|e| !e.is_empty())
        {
            Some(error) => ("certificate_error", error.to_string()),
            None => (
                "awaiting_certificate",
                format!(
                    "certificate '{slug}' has not been issued yet; TLS is disabled until certbot completes"
                ),
            ),
        };
        issues.push(Issue {
            container,
            code: code.to_string(),
            message,
        });
        let wildcard = entry
            .map(|status| status.challenge_uses_dns())
            .unwrap_or_else(|| {
                routes.iter().any(|route| {
                    route.tls
                        && route.cert.as_deref() == Some(slug.as_str())
                        && route.host.starts_with("*.")
                }) || console.is_some_and(|console| {
                    console.tls
                        && console.cert.as_deref() == Some(slug.as_str())
                        && (console.names.iter().any(|name| name.starts_with("*."))
                            || console
                                .merged
                                .iter()
                                .any(|target| target.host.starts_with("*.")))
                })
            });
        if wildcard && !dns_provider_configured {
            issues.push(Issue {
                container: "nginz-acme".to_string(),
                code: "acme_dns_provider_missing".to_string(),
                message: format!(
                    "certificate '{slug}' needs DNS-01 (wildcard); configure a DNS provider and credentials in Settings"
                ),
            });
        }
    }
    issues
}

impl CertStatus {
    fn challenge_uses_dns(&self) -> bool {
        self.domains.iter().any(|d| d.starts_with("*."))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RenderOptions;
    use std::collections::HashMap;

    fn tls_route(container: &str, host: &str, cert: &str) -> Route {
        Route {
            id: container.into(),
            container: container.into(),
            host: host.into(),
            port: 443,
            upstream_port: 8080,
            path: "/".into(),
            tls: true,
            cert: Some(cert.into()),
            upstream: format!("{container}:8080"),
        }
    }

    #[test]
    fn derives_sans_per_cert_slug() {
        let routes = vec![
            tls_route("a", "a.example.com", "wildcard"),
            tls_route("b", "b.example.com", "wildcard"),
            tls_route("c", "c.other.net", "other"),
        ];
        let desired = desired_certs(&routes, None);
        assert_eq!(desired.certs.len(), 2);
        assert_eq!(desired.certs[0].slug, "other");
        assert_eq!(desired.certs[0].domains, ["c.other.net"]);
        assert_eq!(desired.certs[1].slug, "wildcard");
        assert_eq!(desired.certs[1].domains, ["a.example.com", "b.example.com"]);
        assert_eq!(desired.certs[1].challenge, "http-01");
    }

    #[test]
    fn wildcard_sans_require_dns_01() {
        let routes = vec![tls_route("a", "*.example.com", "wild")];
        let desired = desired_certs(&routes, None);
        assert_eq!(desired.certs[0].challenge, "dns-01");
        let config = crate::render_routes(
            &routes,
            &RenderOptions {
                assignments: &HashMap::new(),
                lookup: &|_| Ok((crate::DEFAULT_ROUTE_TEMPLATE.to_string(), None)),
                console: None,
                http_port: 80,
                config_dir: Path::new("/config"),
                cert_ready: &|_| true,
                fallback_tls: None,
            },
        )
        .unwrap();
        assert!(config.contains("listen 443 ssl;"));
        assert!(config.contains("ssl_certificate /config/letsencrypt/live/wild/fullchain.pem;"));
    }

    #[test]
    fn reports_awaiting_certificate_without_issuing_tls() {
        let dir = std::env::temp_dir().join(format!("nginz-acme-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let routes = vec![tls_route("a", "a.example.com", "wild")];
        let desired = desired_certs(&routes, None);
        assert!(write_desired(&dir, &desired).unwrap());
        assert!(!write_desired(&dir, &desired).unwrap());
        let status = read_status(&dir);
        assert!(status.is_none());
        let issues = cert_issues(&dir, &routes, None, status.as_ref(), false);
        assert_eq!(issues[0].code, "awaiting_certificate");
        let config = crate::render_routes(
            &routes,
            &RenderOptions {
                assignments: &HashMap::new(),
                lookup: &|_| Ok((crate::DEFAULT_ROUTE_TEMPLATE.to_string(), None)),
                console: None,
                http_port: 80,
                config_dir: &dir,
                cert_ready: &|slug| cert_ready(&dir, slug),
                fallback_tls: None,
            },
        )
        .unwrap();
        assert!(!config.contains("listen 443 ssl;"));
        assert!(config.contains("listen 443;"));
        let _ = fs::remove_dir_all(&dir);
    }
}
