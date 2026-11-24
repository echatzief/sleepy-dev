use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, bail};

use crate::db::Db;
use crate::pipeline::{EventSink, Orchestrator};
use crate::runtime::{PiAuth, Runtime};
use crate::types::DockerStatus;

/// Managed Tauri state.
pub struct AppState {
    /// `~/Library/Application Support/jobless-developer`
    pub data_dir: PathBuf,
    pub db: Db,
    pub runtime: Arc<LazyRuntime>,
    pub pi_auth: Arc<PiAuth>,
    pub orchestrator: Arc<Orchestrator>,
}

impl AppState {
    /// Open the DB, recover interrupted runs, scrub leftover stage pi dirs (they hold credential
    /// copies) and build the orchestrator. Docker is connected lazily (see `LazyRuntime`), so a
    /// missing Docker never prevents startup.
    pub async fn init(data_dir: PathBuf, sink: Arc<dyn EventSink>) -> Result<Self> {
        std::fs::create_dir_all(&data_dir).with_context(|| format!("creating {}", data_dir.display()))?;
        let db = Db::open(&data_dir.join("db.sqlite"))?;
        let recovered = db.recover_interrupted().await?;
        if !recovered.is_empty() {
            tracing::warn!("marked interrupted runs as failed: {recovered:?}");
        }
        scrub_stage_pi_dirs(&data_dir);
        let settings = db.get_settings().await?;
        let runtime = Arc::new(LazyRuntime::new(data_dir.clone()));
        let pi_auth = Arc::new(PiAuth::new(PiAuth::default_host_dir()));
        let orchestrator = Arc::new(Orchestrator::new(
            data_dir.clone(),
            db.clone(),
            runtime.clone(),
            pi_auth.clone(),
            sink,
            settings.max_concurrent_containers,
        ));
        // Connect (and clean up orphans) in the background so startup never waits on Docker.
        let rt = runtime.clone();
        tokio::spawn(async move {
            if let Err(e) = rt.get().await {
                tracing::warn!("Docker not available at startup: {e:#}");
            }
        });
        Ok(Self { data_dir, db, runtime, pi_auth, orchestrator })
    }
}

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
        Self { data_dir, slot: tokio::sync::Mutex::new(None) }
    }

    pub async fn get(&self) -> Result<Runtime> {
        let mut slot = self.slot.lock().await;
        if let Some(rt) = slot.as_ref() {
            return Ok(rt.clone());
        }
        let rt = Runtime::connect(self.data_dir.clone()).await.context("connecting to Docker")?;
        let status = rt.status().await;
        if !status.available {
            bail!("Docker is not available ({}); start Docker Desktop and try again", status.error.unwrap_or_default());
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
            Err(e) => DockerStatus { available: false, version: None, error: Some(format!("{e:#}")) },
        }
    }
}

/// `~/Library/Application Support/jobless-developer`
pub fn data_dir() -> PathBuf {
    dirs::data_dir().expect("no data dir").join("jobless-developer")
}

/// Run workspace: `<data>/runs/<id>/workspace`; artifacts: `<data>/runs/<id>/artifacts`;
/// per-stage pi dirs: `<data>/runs/<id>/pi/<stage id>`; base-branch snapshot of
/// `.jobless-developer/`: `<data>/runs/<id>/base`.
pub fn run_dir(data_dir: &Path, run_id: &str) -> PathBuf {
    data_dir.join("runs").join(run_id)
}

/// Remove `runs/*/pi` (per-stage pi dirs with auth.json copies) left by a crash, and `tmp/`.
fn scrub_stage_pi_dirs(data_dir: &Path) {
    let _ = std::fs::remove_dir_all(data_dir.join("tmp"));
    let Ok(entries) = std::fs::read_dir(data_dir.join("runs")) else { return };
    for entry in entries.flatten() {
        let pi = entry.path().join("pi");
        if pi.exists()
            && let Err(e) = std::fs::remove_dir_all(&pi)
        {
            tracing::warn!("removing {}: {e}", pi.display());
        }
    }
}
