//! Reuse of the user's pi login (`~/.pi/agent/auth.json`).
//!
//! Containers never mount the host file. Per stage the host:
//! 1. Under a process-wide mutex, refreshes OAuth credentials expiring within 60 minutes (using pi's
//!    own refresh code — `ModelRuntime.getAuth` from the installed pi package — inside a short-lived
//!    container on the default bridge network, against a temp copy of auth.json) and writes changed
//!    credentials back to the host file atomically (temp file + rename, mode 0600).
//! 2. Copies auth.json (+ models.json / models-store.json if present) into the stage's pi dir with a
//!    minimal settings.json.
//!
//! API-key credentials need no refresh. After the stage, `writeback` merges any credential pi
//! refreshed mid-stage (newer `expires`) back into the host file under the same mutex.

use std::collections::HashMap;
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use bollard::models::{ContainerCreateBody, HostConfig, Mount, MountType};
use bollard::query_parameters::{
    CreateContainerOptionsBuilder, RemoveContainerOptionsBuilder, WaitContainerOptionsBuilder,
};
use futures_util::StreamExt;
use serde_json::{Map, Value, json};

use crate::runtime::LABEL_APP;
use crate::runtime::docker::{LABEL_KIND, Runtime};

const REFRESH_SCRIPT: &str = include_str!("../../assets/pi-auth-refresh.mjs");
/// Refresh OAuth credentials that expire within this window.
const REFRESH_WINDOW_MS: i64 = 60 * 60 * 1000;
const REFRESH_TIMEOUT: Duration = Duration::from_secs(120);

pub struct PiAuth {
    /// `~/.pi/agent` (or `$PI_CODING_AGENT_DIR`).
    pub host_dir: PathBuf,
    lock: tokio::sync::Mutex<()>,
}

impl PiAuth {
    pub fn new(host_dir: PathBuf) -> Self {
        Self {
            host_dir,
            lock: tokio::sync::Mutex::new(()),
        }
    }

    /// `$PI_CODING_AGENT_DIR` or `~/.pi/agent`.
    pub fn default_host_dir() -> PathBuf {
        std::env::var_os("PI_CODING_AGENT_DIR")
            .map(PathBuf::from)
            .or_else(|| dirs::home_dir().map(|h| h.join(".pi/agent")))
            .unwrap_or_else(|| PathBuf::from(".pi/agent"))
    }

    fn auth_path(&self) -> PathBuf {
        self.host_dir.join("auth.json")
    }

    /// Ensure fresh credentials and populate `dest` (created if missing). `image` is any agent image
    /// with pi installed, used for refreshing.
    pub async fn prepare_stage_dir(
        &self,
        runtime: &Runtime,
        image: &str,
        dest: &Path,
    ) -> Result<()> {
        let _guard = self.lock.lock().await;
        let auth_path = self.auth_path();
        let mut auth = read_auth(&auth_path)?;

        if let Some(data) = &auth {
            let now = chrono::Utc::now().timestamp_millis();
            let expiring: Vec<String> = data
                .iter()
                .filter(|(_, c)| {
                    is_oauth(c) && expires(c).is_some_and(|e| e - now < REFRESH_WINDOW_MS)
                })
                .map(|(p, _)| p.clone())
                .collect();
            if !expiring.is_empty() {
                tracing::info!("refreshing pi OAuth credentials for {expiring:?}");
                match self.refresh(runtime, image, data, &expiring).await {
                    Ok(refreshed) => {
                        let merged = merge_newer(data, &refreshed, false);
                        if let Some(merged) = merged {
                            write_auth_atomic(&auth_path, &merged)?;
                            tracing::info!("pi credentials refreshed and written back");
                            auth = Some(merged);
                        }
                    }
                    Err(e) => {
                        // Expired credentials make the stage fail anyway; near-expiry ones still work.
                        let expired: Vec<&String> = expiring
                            .iter()
                            .filter(|p| data.get(*p).and_then(expires).is_some_and(|e| e <= now))
                            .collect();
                        if !expired.is_empty() {
                            return Err(e.context(format!(
                                "pi login for {expired:?} expired and could not be refreshed"
                            )));
                        }
                        tracing::warn!(
                            "pi credential refresh failed (credentials still valid): {e:#}"
                        );
                    }
                }
                if let Some(data) = &auth {
                    let now = chrono::Utc::now().timestamp_millis();
                    for p in &expiring {
                        if data.get(p).and_then(expires).is_some_and(|e| e <= now) {
                            bail!(
                                "pi login for {p} is expired and the refresh did not renew it; run `pi` on the host and /login"
                            );
                        }
                    }
                }
            }
        } else {
            tracing::warn!(
                "no pi login at {}; agents can only use models configured in models.json",
                auth_path.display()
            );
        }

        tokio::fs::create_dir_all(dest)
            .await
            .with_context(|| format!("creating {}", dest.display()))?;
        if let Some(data) = &auth {
            write_auth_atomic(&dest.join("auth.json"), data)?;
        }
        for extra in ["models.json", "models-store.json"] {
            let src = self.host_dir.join(extra);
            if src.is_file() {
                tokio::fs::copy(&src, dest.join(extra))
                    .await
                    .with_context(|| format!("copying {extra}"))?;
            }
        }
        let settings = json!({
            "defaultProjectTrust": "never",
            "quietStartup": true,
            "enableInstallTelemetry": false,
        });
        tokio::fs::write(
            dest.join("settings.json"),
            serde_json::to_vec_pretty(&settings)?,
        )
        .await
        .context("writing settings.json")?;
        Ok(())
    }

    /// Merge newer credentials from `stage_dir/auth.json` back into the host auth.json.
    pub async fn writeback(&self, stage_dir: &Path) -> Result<()> {
        let _guard = self.lock.lock().await;
        let Some(stage) = read_auth(&stage_dir.join("auth.json"))? else {
            return Ok(());
        };
        let host_path = self.auth_path();
        let Some(host) = read_auth(&host_path)? else {
            return Ok(());
        };
        if let Some(merged) = merge_newer(&host, &stage, true) {
            write_auth_atomic(&host_path, &merged)?;
            tracing::info!(
                "merged credentials refreshed during the stage into {}",
                host_path.display()
            );
        }
        Ok(())
    }

    /// Run pi's refresh code in a container over a temp copy; returns the refreshed auth data.
    async fn refresh(
        &self,
        runtime: &Runtime,
        image: &str,
        data: &Map<String, Value>,
        providers: &[String],
    ) -> Result<Map<String, Value>> {
        let tmp = runtime
            .data_dir
            .join("tmp")
            .join(format!("auth-refresh-{}", nanoid::nanoid!(10, &ALNUM)));
        std::fs::create_dir_all(&tmp).with_context(|| format!("creating {}", tmp.display()))?;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o700))?;
        let result = async {
            write_auth_atomic(&tmp.join("auth.json"), data)?;
            std::fs::write(tmp.join("refresh.mjs"), REFRESH_SCRIPT)?;
            let output = run_refresh_container(runtime, image, &tmp, providers).await?;
            let line = output
                .lines()
                .rev()
                .find(|l| l.trim_start().starts_with('{'))
                .unwrap_or_default();
            let report: Value = serde_json::from_str(line)
                .with_context(|| format!("unexpected refresh output: {}", tail(&output, 2000)))?;
            let mut failures = Vec::new();
            for r in report
                .get("results")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                if r.get("ok").and_then(Value::as_bool) != Some(true) {
                    failures.push(format!(
                        "{}: {}",
                        r.get("provider").and_then(Value::as_str).unwrap_or("?"),
                        r.get("error")
                            .and_then(Value::as_str)
                            .unwrap_or("unknown error")
                    ));
                }
            }
            let refreshed =
                read_auth(&tmp.join("auth.json"))?.context("refreshed auth.json missing")?;
            if !failures.is_empty() {
                tracing::warn!("pi refresh reported: {}", failures.join("; "));
                // A refreshed (rotated) credential must still be persisted, so only fail when
                // nothing changed.
                if merge_newer(data, &refreshed, false).is_none() {
                    bail!("pi OAuth refresh failed: {}", failures.join("; "));
                }
            }
            Ok(refreshed)
        }
        .await;
        let _ = std::fs::remove_dir_all(&tmp);
        result
    }
}

const ALNUM: [char; 36] = [
    'a', 'b', 'c', 'd', 'e', 'f', 'g', 'h', 'i', 'j', 'k', 'l', 'm', 'n', 'o', 'p', 'q', 'r', 's',
    't', 'u', 'v', 'w', 'x', 'y', 'z', '0', '1', '2', '3', '4', '5', '6', '7', '8', '9',
];

async fn run_refresh_container(
    runtime: &Runtime,
    image: &str,
    dir: &Path,
    providers: &[String],
) -> Result<String> {
    let docker = &runtime.docker;
    let name = format!("jd-auth-refresh-{}", nanoid::nanoid!(8, &ALNUM));
    let mut cmd = vec![
        "/jd/refresh.mjs".to_owned(),
        "/jd/auth.json".to_owned(),
        REFRESH_WINDOW_MS.to_string(),
    ];
    cmd.extend(providers.iter().cloned());
    let body = ContainerCreateBody {
        image: Some(image.to_owned()),
        entrypoint: Some(vec!["/opt/jd-node/bin/node".into()]),
        cmd: Some(cmd),
        env: Some(vec![
            "PI_CODING_AGENT_DIR=/jd".into(),
            "PI_OFFLINE=1".into(),
            "PI_TELEMETRY=0".into(),
        ]),
        working_dir: Some("/jd".into()),
        labels: Some(HashMap::from([
            (LABEL_APP.to_owned(), "1".to_owned()),
            (LABEL_KIND.to_owned(), "auth-refresh".to_owned()),
        ])),
        host_config: Some(HostConfig {
            // Needs the provider's OAuth endpoint: default bridge, not the run proxy.
            network_mode: Some("bridge".into()),
            mounts: Some(vec![Mount {
                source: Some(dir.to_string_lossy().into_owned()),
                target: Some("/jd".into()),
                typ: Some(MountType::BIND),
                read_only: Some(false),
                ..Default::default()
            }]),
            ..Default::default()
        }),
        ..Default::default()
    };
    let id = docker
        .create_container(
            Some(CreateContainerOptionsBuilder::default().name(&name).build()),
            body,
        )
        .await
        .context("creating auth refresh container")?
        .id;
    let result = async {
        docker
            .start_container(&id, None)
            .await
            .context("starting auth refresh container")?;
        let opts = WaitContainerOptionsBuilder::default()
            .condition("not-running")
            .build();
        let code = match tokio::time::timeout(
            REFRESH_TIMEOUT,
            docker.wait_container(&id, Some(opts)).next(),
        )
        .await
        {
            Err(_) => bail!(
                "auth refresh timed out after {}s",
                REFRESH_TIMEOUT.as_secs()
            ),
            Ok(Some(Ok(r))) => r.status_code,
            Ok(Some(Err(bollard::errors::Error::DockerContainerWaitError { code, .. }))) => code,
            Ok(Some(Err(e))) => return Err(e).context("waiting for auth refresh"),
            Ok(None) => bail!("auth refresh wait stream ended"),
        };
        let logs = runtime.container_logs(&id, 200).await;
        if code != 0 {
            bail!("auth refresh exited with {code}: {}", tail(&logs, 2000));
        }
        Ok(logs)
    }
    .await;
    let _ = docker
        .remove_container(
            &id,
            Some(RemoveContainerOptionsBuilder::default().force(true).build()),
        )
        .await;
    result
}

fn tail(s: &str, max: usize) -> &str {
    let mut start = s.len().saturating_sub(max);
    while !s.is_char_boundary(start) {
        start += 1;
    }
    &s[start..]
}

fn read_auth(path: &Path) -> Result<Option<Map<String, Value>>> {
    match std::fs::read(path) {
        Ok(bytes) if bytes.iter().all(u8::is_ascii_whitespace) => Ok(Some(Map::new())),
        Ok(bytes) => {
            let v: Value = serde_json::from_slice(&bytes)
                .with_context(|| format!("parsing {}", path.display()))?;
            match v {
                Value::Object(m) => Ok(Some(m)),
                _ => bail!("{} is not a JSON object", path.display()),
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
    }
}

/// Write `data` to `path` via a temp file in the same dir + rename, mode 0600.
fn write_auth_atomic(path: &Path, data: &Map<String, Value>) -> Result<()> {
    let dir = path.parent().context("auth path has no parent")?;
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(".auth.json.jd-{}", nanoid::nanoid!(8, &ALNUM)));
    let write = || -> Result<()> {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp)?;
        f.write_all(&serde_json::to_vec_pretty(data)?)?;
        f.write_all(b"\n")?;
        f.sync_all()?;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    };
    write()
        .inspect_err(|_| drop(std::fs::remove_file(&tmp)))
        .with_context(|| format!("writing {}", path.display()))
}

fn is_oauth(c: &Value) -> bool {
    c.get("type").and_then(Value::as_str) == Some("oauth")
}

fn expires(c: &Value) -> Option<i64> {
    c.get("expires")
        .and_then(|e| e.as_i64().or_else(|| e.as_f64().map(|f| f as i64)))
}

/// `base` with every OAuth credential from `newer` that has a later `expires` than `base`'s.
/// Providers missing from `base` are added only when `existing_only` is false. Returns `None` when
/// nothing changes.
fn merge_newer(
    base: &Map<String, Value>,
    newer: &Map<String, Value>,
    existing_only: bool,
) -> Option<Map<String, Value>> {
    let mut merged = base.clone();
    let mut changed = false;
    for (provider, cred) in newer {
        if !is_oauth(cred) {
            continue;
        }
        let take = match base.get(provider) {
            Some(old) => cred != old && expires(cred).unwrap_or(0) > expires(old).unwrap_or(0),
            None => !existing_only,
        };
        if take {
            merged.insert(provider.clone(), cred.clone());
            changed = true;
        }
    }
    changed.then_some(merged)
}
