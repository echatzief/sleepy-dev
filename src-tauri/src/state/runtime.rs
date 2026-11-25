use std::path::PathBuf;

use anyhow::{Context, Result, bail};

use crate::runtime::Runtime;
use crate::types::DockerStatus;

/// Docker runtime connected on first use. Until a connection succeeds every `get` retries, so the
/// app keeps working (and reports the problem) while Docker Desktop is stopped. The first
/// successful connection removes containers/networks orphaned by a previous app session; it runs
/// under the slot lock, so no stage can start a container before the cleanup finished.
pub struct LazyRuntime {
    data_dir: PathBuf,
    slot: tokio::sync::Mutex<Option<Runtime>>,
}

impl LazyRuntime {
    pub fn new(data_dir: PathBuf) -> Self {
        Self {
            data_dir,
            slot: tokio::sync::Mutex::new(None),
        }
    }

    pub async fn get(&self) -> Result<Runtime> {
        let mut slot = self.slot.lock().await;
        if let Some(rt) = slot.as_ref() {
            return Ok(rt.clone());
        }
        let rt = Runtime::connect(self.data_dir.clone())
            .await
            .context("connecting to Docker")?;
        let status = rt.status().await;
        if !status.available {
            bail!(
                "Docker is not available ({}); start Docker Desktop and try again",
                status.error.unwrap_or_default()
            );
        }
        if let Err(e) = rt.cleanup_orphans().await {
            tracing::warn!("cleaning up orphaned containers: {e:#}");
        }
        tracing::info!("connected to Docker {}", status.version.unwrap_or_default());
        *slot = Some(rt.clone());
        Ok(rt)
    }

    pub async fn status(&self) -> DockerStatus {
        match self.get().await {
            Ok(rt) => rt.status().await,
            Err(e) => DockerStatus {
                available: false,
                version: None,
                error: Some(format!("{e:#}")),
            },
        }
    }
}
