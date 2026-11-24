use std::path::PathBuf;
use std::time::Duration;

use anyhow::Result;

use super::image::ImageSpec;
use super::pi_rpc::PiSession;
use super::proxy::RunNetwork;
use crate::types::{DockerStatus, ModelInfo, PruneReport};

/// Docker connection plus app paths. Cheap to clone.
#[derive(Clone)]
pub struct Runtime {
    pub docker: bollard::Docker,
    /// `~/Library/Application Support/jobless-developer`
    pub data_dir: PathBuf,
}

/// Bind mount `host -> container`.
#[derive(Debug, Clone)]
pub struct Mount {
    pub host: PathBuf,
    pub container: String,
    pub read_only: bool,
}

#[derive(Debug, Clone)]
pub struct AgentContainerSpec {
    pub run_id: String,
    pub stage_id: i64,
    pub image: String,
    pub network: RunNetwork,
    /// Host path mounted at `/workspace`.
    pub workspace: PathBuf,
    /// Host path mounted at `/jobless-developer/run`.
    pub artifacts_dir: PathBuf,
    /// Host path mounted at `/jobless-developer/pi` (prepared by `PiAuth::prepare_stage_dir`).
    pub pi_dir: PathBuf,
    /// Extra mounts, e.g. the git common dir of a worktree at its identical host path.
    pub extra_mounts: Vec<Mount>,
    /// pi model reference `provider/id`.
    pub model: String,
    pub thinking: String,
    /// Full system prompt text; written to the pi dir and passed via `--system-prompt <file>`.
    pub system_prompt: String,
    pub cpus: f64,
    pub memory_mb: u64,
}

/// A running agent container with an attached pi RPC session.
pub struct AgentContainer {
    pub container_id: String,
    pub pi: PiSession,
}

#[derive(Debug, Clone)]
pub struct ExecResult {
    pub exit_code: i64,
    /// Combined stdout+stderr, truncated to the last 64 KiB.
    pub output: String,
    pub timed_out: bool,
}

impl Runtime {
    /// Connect via the local Docker socket (Docker Desktop `desktop-linux` context or `DOCKER_HOST`).
    pub async fn connect(data_dir: PathBuf) -> Result<Self> {
        todo!()
    }

    pub async fn status(&self) -> DockerStatus {
        todo!()
    }

    /// Build (or reuse cached) agent image for a workspace; returns the image tag.
    /// `log` receives build output lines.
    pub async fn ensure_agent_image(&self, spec: &ImageSpec, log: &(dyn Fn(String) + Send + Sync)) -> Result<String> {
        todo!()
    }

    /// Create the run's internal network and (re)start its proxy with `allowlist`. Idempotent.
    pub async fn ensure_run_network(&self, run_id: &str, allowlist: &[String]) -> Result<RunNetwork> {
        todo!()
    }

    /// Remove the run's proxy container and network.
    pub async fn teardown_run_network(&self, run_id: &str) -> Result<()> {
        todo!()
    }

    /// Create + start an agent container running `pi --mode rpc --no-session` and attach to it.
    pub async fn start_agent(&self, spec: &AgentContainerSpec) -> Result<AgentContainer> {
        todo!()
    }

    /// Run `sh -lc <command>` in `/workspace` of a running container.
    pub async fn exec(&self, container_id: &str, command: &str, timeout: Duration) -> Result<ExecResult> {
        todo!()
    }

    /// Stop (10s grace) and remove a container. Missing containers are not an error.
    pub async fn remove_container(&self, container_id: &str) -> Result<()> {
        todo!()
    }

    /// Start a short-lived pi RPC container from `image` with `pi_dir` and return `get_available_models`.
    pub async fn list_models(&self, image: &str, pi_dir: &std::path::Path) -> Result<Vec<ModelInfo>> {
        todo!()
    }

    /// Remove app-built images not used by any container.
    pub async fn prune_images(&self) -> Result<PruneReport> {
        todo!()
    }

    /// On startup: remove containers labeled `dev.jobless-developer` left from a previous app session.
    pub async fn cleanup_orphans(&self) -> Result<()> {
        todo!()
    }
}
