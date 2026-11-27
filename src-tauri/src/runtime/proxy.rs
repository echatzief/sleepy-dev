//! Default-deny tinyproxy. The allowlist hash label on the proxy container makes
//! `Runtime::ensure_run_network` recreate it when the allowlist changes.

use super::image::short_hash;

pub const PROXY_PORT: u16 = 8888;
pub const LABEL_ALLOWLIST: &str = "dev.jobless-developer.allowlist";
pub const FILTER_PATH: &str = "etc/tinyproxy/filter";

#[derive(Debug, Clone)]
pub struct RunNetwork {
    pub network: String,
    pub proxy_url: String,
}

impl RunNetwork {
    pub fn for_run(run_id: &str) -> Self {
        Self {
            network: network_name(run_id),
            proxy_url: format!("http://{}:{PROXY_PORT}", proxy_name(run_id)),
        }
    }
}

pub fn network_name(run_id: &str) -> String {
    format!("jd-run-{run_id}")
}

pub fn proxy_name(run_id: &str) -> String {
    format!("jd-proxy-{run_id}")
}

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
            let h = h
                .trim_start_matches("*.")
                .trim_start_matches('.')
                .trim_end_matches('.')
                .to_owned();
            let valid = !h.is_empty()
                && h.split('.').all(|label| {
                    !label.is_empty()
                        && label
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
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

pub fn filter_file(hosts: &[String]) -> String {
    hosts
        .iter()
        .map(|h| format!("^(.+\\.)?{}$\n", h.replace('.', "\\.")))
        .collect()
}

pub fn allowlist_hash(hosts: &[String]) -> String {
    short_hash(&[hosts.join("\n").as_bytes()])
}
