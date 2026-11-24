//! Per-run egress proxy (allowlist) on an internal Docker network.
//!
//! The proxy is tinyproxy (`jobless-developer/proxy:<hash>`, built from `assets/`) with
//! `FilterDefaultDeny Yes`: only hosts in the run's allowlist (exact host or any subdomain) are
//! reachable, HTTPS only via CONNECT to port 443. The filter file is generated per run and uploaded
//! into the proxy container before it starts; the container carries the allowlist hash in a label
//! so `Runtime::ensure_run_network` recreates it when the allowlist changes.

use super::image::short_hash;

/// Port tinyproxy listens on.
pub const PROXY_PORT: u16 = 8888;
/// Label holding the allowlist hash on proxy containers.
pub const LABEL_ALLOWLIST: &str = "dev.jobless-developer.allowlist";
/// Path of the filter file inside the proxy container.
pub const FILTER_PATH: &str = "etc/tinyproxy/filter";

#[derive(Debug, Clone)]
pub struct RunNetwork {
    /// Docker network name, `jd-run-<run id>`.
    pub network: String,
    /// Value for HTTP_PROXY/HTTPS_PROXY inside agent containers, e.g. `http://jd-proxy-<id>:8888`.
    pub proxy_url: String,
}

impl RunNetwork {
    pub fn for_run(run_id: &str) -> Self {
        Self { network: network_name(run_id), proxy_url: format!("http://{}:{PROXY_PORT}", proxy_name(run_id)) }
    }
}

pub fn network_name(run_id: &str) -> String {
    format!("jd-run-{run_id}")
}

pub fn proxy_name(run_id: &str) -> String {
    format!("jd-proxy-{run_id}")
}

/// Normalize allowlist entries: lowercase, strip scheme/port/path and a leading `*.`/`.`; drop
/// entries that are not plain host names. Sorted and deduplicated.
pub fn normalize_allowlist(allowlist: &[String]) -> Vec<String> {
    let mut hosts: Vec<String> = allowlist
        .iter()
        .filter_map(|raw| {
            let mut h = raw.trim().to_ascii_lowercase();
            if let Some(i) = h.find("://") {
                h = h[i + 3..].to_owned();
            }
            if let Some(i) = h.find('/') {
                h.truncate(i);
            }
            if let Some(i) = h.rfind(':') {
                h.truncate(i);
            }
            let h = h.trim_start_matches("*.").trim_start_matches('.').trim_end_matches('.').to_owned();
            let valid = !h.is_empty()
                && h.split('.').all(|label| {
                    !label.is_empty() && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                });
            if !valid {
                tracing::warn!("ignoring invalid allowlist entry {raw:?}");
            }
            valid.then_some(h)
        })
        .collect();
    hosts.sort();
    hosts.dedup();
    hosts
}

/// tinyproxy filter file: one anchored extended regex per host, matching the host and its subdomains.
pub fn filter_file(hosts: &[String]) -> String {
    hosts.iter().map(|h| format!("^(.+\\.)?{}$\n", h.replace('.', "\\."))).collect()
}

pub fn allowlist_hash(hosts: &[String]) -> String {
    short_hash(&[hosts.join("\n").as_bytes()])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_and_filters() {
        let hosts = normalize_allowlist(&[
            "API.anthropic.com".into(),
            "https://registry.npmjs.org/".into(),
            "*.github.com".into(),
            "bad host".into(),
            "api.anthropic.com".into(),
        ]);
        assert_eq!(hosts, vec!["api.anthropic.com", "github.com", "registry.npmjs.org"]);
        assert_eq!(filter_file(&hosts[..1]), "^(.+\\.)?api\\.anthropic\\.com$\n");
    }
}
