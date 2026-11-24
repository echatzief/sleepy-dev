//! Per-run egress proxy (allowlist) on an internal Docker network.

#[derive(Debug, Clone)]
pub struct RunNetwork {
    /// Docker network name, `jd-run-<run id>`.
    pub network: String,
    /// Value for HTTP_PROXY/HTTPS_PROXY inside agent containers, e.g. `http://jd-proxy-<id>:8888`.
    pub proxy_url: String,
}
