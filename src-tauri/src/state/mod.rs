//! Managed Tauri state (`AppState`), the lazily connected Docker runtime (`runtime`) and the
//! data-dir layout helpers (`paths`).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};

use crate::db::Database;
use crate::pi::PiAuth;
use crate::pipeline::{EventSink, Orchestrator};

pub mod paths;
pub mod runtime;

pub use paths::*;
pub use runtime::*;

/// Managed Tauri state.
pub struct AppState {
    /// `~/Library/Application Support/jobless-developer`
    pub data_dir: PathBuf,
    pub db: Database,
    pub runtime: Arc<LazyRuntime>,
    pub pi_auth: Arc<PiAuth>,
    pub orchestrator: Arc<Orchestrator>,
}

impl AppState {
    /// Open the DB, recover interrupted runs, scrub leftover stage pi dirs (they hold credential
    /// copies) and build the orchestrator. Docker is connected lazily (see `LazyRuntime`), so a
    /// missing Docker never prevents startup.
    pub async fn init(data_dir: PathBuf, sink: Arc<dyn EventSink>) -> Result<Self> {
        std::fs::create_dir_all(&data_dir)
            .with_context(|| format!("creating {}", data_dir.display()))?;
        let db = Database::open(&data_dir.join("db.sqlite"))?;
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
        Ok(Self {
            data_dir,
            db,
            runtime,
            pi_auth,
            orchestrator,
        })
    }
}

/// Remove `runs/*/pi` (per-stage pi dirs with auth.json copies) left by a crash, and `tmp/`.
fn scrub_stage_pi_dirs(data_dir: &Path) {
    let _ = std::fs::remove_dir_all(data_dir.join("tmp"));
    let Ok(entries) = std::fs::read_dir(data_dir.join("runs")) else {
        return;
    };
    for entry in entries.flatten() {
        let pi = entry.path().join("pi");
        if pi.exists()
            && let Err(e) = std::fs::remove_dir_all(&pi)
        {
            tracing::warn!("removing {}: {e}", pi.display());
        }
    }
}
