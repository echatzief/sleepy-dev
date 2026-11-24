use std::path::PathBuf;
use std::sync::Arc;

use crate::db::Db;
use crate::pipeline::Orchestrator;
use crate::runtime::{PiAuth, Runtime};

/// Managed Tauri state.
pub struct AppState {
    /// `~/Library/Application Support/jobless-developer`
    pub data_dir: PathBuf,
    pub db: Db,
    pub runtime: Runtime,
    pub pi_auth: Arc<PiAuth>,
    pub orchestrator: Arc<Orchestrator>,
}

/// `~/Library/Application Support/jobless-developer`
pub fn data_dir() -> PathBuf {
    dirs::data_dir().expect("no data dir").join("jobless-developer")
}

/// Run workspace: `<data>/runs/<id>/workspace`; artifacts: `<data>/runs/<id>/artifacts`;
/// per-stage pi dirs: `<data>/runs/<id>/pi/<stage id>`.
pub fn run_dir(data_dir: &std::path::Path, run_id: &str) -> PathBuf {
    data_dir.join("runs").join(run_id)
}
