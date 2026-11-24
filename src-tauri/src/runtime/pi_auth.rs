//! Reuse of the user's pi login (`~/.pi/agent/auth.json`).
//!
//! Containers never mount the host file. Per stage the host:
//! 1. Under a process-wide mutex, refreshes OAuth credentials expiring within 60 minutes (using pi's
//!    own refresh code inside a short-lived container) and writes them back to the host file atomically.
//! 2. Copies auth.json (+ models.json if present) into the stage's pi dir with a minimal settings.json.
//! After the stage, `writeback` merges any credential pi refreshed mid-stage (newer `expires`) back
//! into the host file under the same mutex.

use std::path::{Path, PathBuf};

use anyhow::Result;

use super::docker::Runtime;

pub struct PiAuth {
    /// `~/.pi/agent` (or `$PI_CODING_AGENT_DIR`).
    pub host_dir: PathBuf,
    lock: tokio::sync::Mutex<()>,
}

impl PiAuth {
    pub fn new(host_dir: PathBuf) -> Self {
        Self { host_dir, lock: tokio::sync::Mutex::new(()) }
    }

    /// Ensure fresh credentials and populate `dest` (created if missing). `image` is any agent image
    /// with pi installed, used for refreshing.
    pub async fn prepare_stage_dir(&self, runtime: &Runtime, image: &str, dest: &Path) -> Result<()> {
        todo!()
    }

    /// Merge newer credentials from `stage_dir/auth.json` back into the host auth.json.
    pub async fn writeback(&self, stage_dir: &Path) -> Result<()> {
        todo!()
    }
}
