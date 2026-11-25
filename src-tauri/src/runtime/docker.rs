use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use bollard::Docker;
use bollard::container::LogOutput;
use bollard::exec::{CreateExecOptions, StartExecResults};
use bollard::models::{
    ContainerCreateBody, EndpointSettings, HostConfig, Mount as DockerMount, MountType,
    NetworkConnectRequest, NetworkCreateRequest,
};
use bollard::query_parameters::{
    AttachContainerOptionsBuilder, CreateContainerOptionsBuilder, ListContainersOptionsBuilder,
    ListImagesOptionsBuilder, ListNetworksOptionsBuilder, LogsOptionsBuilder,
    RemoveContainerOptionsBuilder, RemoveImageOptionsBuilder, StopContainerOptionsBuilder,
    UploadToContainerOptionsBuilder, WaitContainerOptionsBuilder,
};
use futures_util::StreamExt;
use serde_json::{Value, json};
use tokio::sync::oneshot;

use super::image::{self, IMAGE_REPO_PREFIX, ImageSpec};
use super::proxy::{self, RunNetwork};
use super::{CONTAINER_ARTIFACTS, CONTAINER_PI_DIR, CONTAINER_WORKSPACE, LABEL_APP, LABEL_RUN};
use crate::pi::PiSession;
use crate::types::{DockerStatus, ModelInfo, PruneReport};

/// Label with the stage id on agent containers.
pub const LABEL_STAGE: &str = "dev.jobless-developer.stage";
/// Label with the container kind (`agent`, `proxy`, `models`, `auth-refresh`).
pub const LABEL_KIND: &str = "dev.jobless-developer.kind";
/// File name of the system prompt inside the stage pi dir.
pub const SYSTEM_PROMPT_FILE: &str = "system.md";

/// Request timeout (until response headers) for Docker API calls.
const DOCKER_TIMEOUT_SECS: u64 = 300;
/// `ExecResult::output` keeps this many trailing bytes.
const EXEC_OUTPUT_LIMIT: usize = 64 * 1024;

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

/// Parameters for a container running pi in RPC mode.
struct PiContainer {
    name: String,
    image: String,
    labels: HashMap<String, String>,
    env: Vec<String>,
    args: Vec<String>,
    working_dir: String,
    mounts: Vec<DockerMount>,
    host_config: HostConfig,
}

impl Runtime {
    /// Connect via the local Docker socket (Docker Desktop `desktop-linux` context or `DOCKER_HOST`).
    pub async fn connect(data_dir: PathBuf) -> Result<Self> {
        let desktop = dirs::home_dir().map(|h| h.join(".docker/run/docker.sock"));
        let docker = match desktop.filter(|p| p.exists()) {
            Some(sock) => Docker::connect_with_unix(
                &sock.to_string_lossy(),
                DOCKER_TIMEOUT_SECS,
                bollard::API_DEFAULT_VERSION,
            )
            .with_context(|| format!("connecting to {}", sock.display()))?,
            None => Docker::connect_with_defaults()
                .context("connecting to Docker (DOCKER_HOST or /var/run/docker.sock)")?,
        }
        .with_timeout(Duration::from_secs(DOCKER_TIMEOUT_SECS));
        // Negotiate when the daemon is up; otherwise keep the client default (status reports it).
        let docker =
            match tokio::time::timeout(Duration::from_secs(5), docker.clone().negotiate_version())
                .await
            {
                Ok(Ok(d)) => d,
                Ok(Err(e)) => {
                    tracing::warn!("Docker version negotiation failed: {e}");
                    docker
                }
                Err(_) => {
                    tracing::warn!("Docker version negotiation timed out");
                    docker
                }
            };
        Ok(Self { docker, data_dir })
    }

    pub async fn status(&self) -> DockerStatus {
        match tokio::time::timeout(Duration::from_secs(5), self.docker.version()).await {
            Ok(Ok(v)) => DockerStatus {
                available: true,
                version: v.version,
                error: None,
            },
            Ok(Err(e)) => DockerStatus {
                available: false,
                version: None,
                error: Some(e.to_string()),
            },
            Err(_) => DockerStatus {
                available: false,
                version: None,
                error: Some("Docker did not respond within 5s".into()),
            },
        }
    }

    /// Build (or reuse cached) agent image for a workspace; returns the image tag.
    /// `log` receives build output lines.
    pub async fn ensure_agent_image(
        &self,
        spec: &ImageSpec,
        log: &(dyn Fn(String) + Send + Sync),
    ) -> Result<String> {
        image::ensure_agent_image(&self.docker, spec, log).await
    }

    /// Pi-capable image without a repo (fallback base + pi layer), for model listing and auth refresh.
    pub async fn ensure_tool_image(&self, pi_version: &str) -> Result<String> {
        image::ensure_tool_image(
            &self.docker,
            pi_version,
            &|line| tracing::info!(target: "jd::image", "{line}"),
        )
        .await
    }

    /// Create the run's internal network and (re)start its proxy with `allowlist`. Idempotent.
    pub async fn ensure_run_network(
        &self,
        run_id: &str,
        allowlist: &[String],
    ) -> Result<RunNetwork> {
        let net = RunNetwork::for_run(run_id);
        self.ensure_network(&net.network, run_id).await?;

        let proxy_image = image::ensure_proxy_image(
            &self.docker,
            &|line| tracing::info!(target: "jd::image", "{line}"),
        )
        .await?;
        let hosts = proxy::normalize_allowlist(allowlist);
        let hash = proxy::allowlist_hash(&hosts);
        let name = proxy::proxy_name(run_id);

        match self.docker.inspect_container(&name, None).await {
            Ok(info) => {
                let labels = info
                    .config
                    .as_ref()
                    .and_then(|c| c.labels.clone())
                    .unwrap_or_default();
                let running = info.state.as_ref().and_then(|s| s.running).unwrap_or(false);
                let same_image = info.config.as_ref().and_then(|c| c.image.as_deref())
                    == Some(proxy_image.as_str());
                if running && same_image && labels.get(proxy::LABEL_ALLOWLIST) == Some(&hash) {
                    return Ok(net);
                }
                tracing::info!(
                    "recreating proxy {name} (allowlist or image changed, or not running)"
                );
                self.force_remove(&name).await?;
            }
            Err(e) if is_not_found(&e) => {}
            Err(e) => return Err(e).with_context(|| format!("inspecting {name}")),
        }

        let labels = HashMap::from([
            (LABEL_APP.to_owned(), "1".to_owned()),
            (LABEL_RUN.to_owned(), run_id.to_owned()),
            (LABEL_KIND.to_owned(), "proxy".to_owned()),
            (proxy::LABEL_ALLOWLIST.to_owned(), hash),
        ]);
        let body = ContainerCreateBody {
            image: Some(proxy_image),
            labels: Some(labels),
            host_config: Some(HostConfig {
                network_mode: Some("bridge".into()),
                memory: Some(256 * 1024 * 1024),
                pids_limit: Some(512),
                security_opt: Some(vec!["no-new-privileges:true".into()]),
                ..Default::default()
            }),
            ..Default::default()
        };
        let id = self
            .docker
            .create_container(
                Some(CreateContainerOptionsBuilder::default().name(&name).build()),
                body,
            )
            .await
            .with_context(|| format!("creating proxy container {name}"))?
            .id;
        let result: Result<()> = async {
            let filter = proxy::filter_file(&hosts);
            let tar = image::assets_tar(&[(proxy::FILTER_PATH, filter.as_bytes())])?;
            self.docker
                .upload_to_container(
                    &id,
                    Some(UploadToContainerOptionsBuilder::default().path("/").build()),
                    bollard::body_full(tar.into()),
                )
                .await
                .context("uploading proxy filter")?;
            self.docker
                .connect_network(
                    &net.network,
                    NetworkConnectRequest {
                        container: id.clone(),
                        endpoint_config: Some(EndpointSettings {
                            aliases: Some(vec![name.clone()]),
                            ..Default::default()
                        }),
                    },
                )
                .await
                .with_context(|| format!("connecting proxy to {}", net.network))?;
            self.docker
                .start_container(&id, None)
                .await
                .context("starting proxy")?;
            tokio::time::sleep(Duration::from_millis(300)).await;
            let info = self
                .docker
                .inspect_container(&id, None)
                .await
                .context("inspecting proxy")?;
            if !info.state.and_then(|s| s.running).unwrap_or(false) {
                bail!(
                    "proxy exited right after start:\n{}",
                    self.container_logs(&id, 30).await
                );
            }
            Ok(())
        }
        .await;
        if let Err(e) = result {
            let _ = self.force_remove(&id).await;
            return Err(e);
        }
        tracing::info!("proxy {name} up for {} allowlisted hosts", hosts.len());
        Ok(net)
    }

    /// Remove the run's proxy container and network.
    pub async fn teardown_run_network(&self, run_id: &str) -> Result<()> {
        self.force_remove(&proxy::proxy_name(run_id)).await?;
        let network = proxy::network_name(run_id);
        match self.docker.remove_network(&network).await {
            Ok(()) => Ok(()),
            Err(e) if is_not_found(&e) => Ok(()),
            Err(e) => Err(e).with_context(|| format!("removing network {network}")),
        }
    }

    /// Create + start an agent container running `pi --mode rpc --no-session` and attach to it.
    #[allow(clippy::unnecessary_lazy_evaluations)]
    pub async fn start_agent(&self, spec: &AgentContainerSpec) -> Result<AgentContainer> {
        tokio::fs::create_dir_all(&spec.pi_dir)
            .await
            .with_context(|| format!("creating {}", spec.pi_dir.display()))?;
        tokio::fs::write(spec.pi_dir.join(SYSTEM_PROMPT_FILE), &spec.system_prompt)
            .await
            .context("writing system prompt")?;

        let mut mounts = vec![
            bind(&spec.workspace, CONTAINER_WORKSPACE, false),
            bind(&spec.artifacts_dir, CONTAINER_ARTIFACTS, false),
            bind(&spec.pi_dir, CONTAINER_PI_DIR, false),
        ];
        mounts.extend(
            spec.extra_mounts
                .iter()
                .map(|m| bind(&m.host, &m.container, m.read_only)),
        );

        let proxy_url = &spec.network.proxy_url;
        let mut env = vec![
            format!("HTTP_PROXY={proxy_url}"),
            format!("HTTPS_PROXY={proxy_url}"),
            format!("http_proxy={proxy_url}"),
            format!("https_proxy={proxy_url}"),
            "NO_PROXY=localhost,127.0.0.1".into(),
            "no_proxy=localhost,127.0.0.1".into(),
            "NODE_USE_ENV_PROXY=1".into(),
        ];
        env.extend(pi_env());

        let labels = HashMap::from([
            (LABEL_APP.to_owned(), "1".to_owned()),
            (LABEL_RUN.to_owned(), spec.run_id.clone()),
            (LABEL_STAGE.to_owned(), spec.stage_id.to_string()),
            (LABEL_KIND.to_owned(), "agent".to_owned()),
        ]);
        let args = vec![
            "--mode".into(),
            "rpc".into(),
            "--no-session".into(),
            "--model".into(),
            spec.model.clone(),
            "--thinking".into(),
            spec.thinking.clone(),
            "--system-prompt".into(),
            format!("{CONTAINER_PI_DIR}/{SYSTEM_PROMPT_FILE}"),
        ];
        let host_config = HostConfig {
            network_mode: Some(spec.network.network.clone()),
            nano_cpus: (spec.cpus > 0.0).then(|| (spec.cpus * 1e9) as i64),
            memory: (spec.memory_mb > 0).then(|| (spec.memory_mb * 1024 * 1024) as i64),
            ..Default::default()
        };
        let name = format!("jd-agent-{}-s{}-{}", spec.run_id, spec.stage_id, short_id());
        let (container_id, pi) = self
            .start_pi_container(PiContainer {
                name,
                image: spec.image.clone(),
                labels,
                env,
                args,
                working_dir: CONTAINER_WORKSPACE.into(),
                mounts,
                host_config,
            })
            .await?;
        Ok(AgentContainer { container_id, pi })
    }

    /// Run `sh -lc <command>` in `/workspace` of a running container.
    pub async fn exec(
        &self,
        container_id: &str,
        command: &str,
        timeout: Duration,
    ) -> Result<ExecResult> {
        let pid_file = format!("/tmp/.jd-exec-{}.pid", short_id());
        // Record the pid so a timed-out command can be killed (Docker has no exec kill API).
        let wrapper = format!("echo $$ > {pid_file}; exec sh -lc \"$1\"");
        let exec = self
            .docker
            .create_exec(
                container_id,
                CreateExecOptions::<String> {
                    attach_stdout: Some(true),
                    attach_stderr: Some(true),
                    working_dir: Some(CONTAINER_WORKSPACE.into()),
                    cmd: Some(vec![
                        "sh".into(),
                        "-c".into(),
                        wrapper,
                        "jd-exec".into(),
                        command.into(),
                    ]),
                    ..Default::default()
                },
            )
            .await
            .context("creating exec")?
            .id;
        let StartExecResults::Attached { mut output, .. } = self
            .docker
            .start_exec(&exec, None)
            .await
            .context("starting exec")?
        else {
            bail!("exec unexpectedly detached");
        };
        let mut buf: Vec<u8> = Vec::new();
        let collect = async {
            while let Some(chunk) = output.next().await {
                match chunk {
                    Ok(LogOutput::StdIn { .. }) => {}
                    Ok(o) => {
                        buf.extend_from_slice(o.as_ref());
                        if buf.len() > 2 * EXEC_OUTPUT_LIMIT {
                            buf.drain(..buf.len() - EXEC_OUTPUT_LIMIT);
                        }
                    }
                    Err(e) => {
                        tracing::warn!("exec output stream error: {e}");
                        break;
                    }
                }
            }
        };
        let timed_out = tokio::time::timeout(timeout, collect).await.is_err();
        if timed_out {
            self.kill_exec_tree(container_id, &pid_file).await;
        }
        let exit_code = if timed_out {
            -1
        } else {
            let mut code = None;
            for _ in 0..20 {
                let info = self
                    .docker
                    .inspect_exec(&exec)
                    .await
                    .context("inspecting exec")?;
                if info.running != Some(true) {
                    code = info.exit_code;
                    break;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            code.unwrap_or(-1)
        };
        if !timed_out {
            let _ = self
                .quiet_exec(container_id, vec!["rm".into(), "-f".into(), pid_file])
                .await;
        }
        if buf.len() > EXEC_OUTPUT_LIMIT {
            buf.drain(..buf.len() - EXEC_OUTPUT_LIMIT);
        }
        Ok(ExecResult {
            exit_code,
            output: String::from_utf8_lossy(&buf).into_owned(),
            timed_out,
        })
    }

    /// Stop (10s grace) and remove a container. Missing containers are not an error.
    pub async fn remove_container(&self, container_id: &str) -> Result<()> {
        match self
            .docker
            .stop_container(
                container_id,
                Some(StopContainerOptionsBuilder::default().t(10).build()),
            )
            .await
        {
            Ok(()) => {}
            Err(e) if is_not_found(&e) => return Ok(()),
            // 304: already stopped.
            Err(bollard::errors::Error::DockerResponseServerError {
                status_code: 304, ..
            }) => {}
            Err(e) => tracing::warn!("stopping {container_id}: {e}"),
        }
        self.force_remove(container_id).await
    }

    /// Start a short-lived pi RPC container from `image` with `pi_dir` and return `get_available_models`.
    pub async fn list_models(
        &self,
        image: &str,
        pi_dir: &std::path::Path,
    ) -> Result<Vec<ModelInfo>> {
        let labels = HashMap::from([
            (LABEL_APP.to_owned(), "1".to_owned()),
            (LABEL_KIND.to_owned(), "models".to_owned()),
        ]);
        let (id, mut pi) = self
            .start_pi_container(PiContainer {
                name: format!("jd-models-{}", short_id()),
                image: image.to_owned(),
                labels,
                env: pi_env(),
                args: vec!["--mode".into(), "rpc".into(), "--no-session".into()],
                working_dir: "/tmp".into(),
                mounts: vec![bind(pi_dir, CONTAINER_PI_DIR, false)],
                host_config: HostConfig {
                    network_mode: Some("none".into()),
                    ..Default::default()
                },
            })
            .await?;
        let result = tokio::time::timeout(
            Duration::from_secs(60),
            pi.request(json!({ "type": "get_available_models" })),
        )
        .await
        .map_err(|_| anyhow!("pi get_available_models timed out"))
        .and_then(|r| r);
        let _ = tokio::time::timeout(Duration::from_secs(5), pi.shutdown()).await;
        let _ = self.force_remove(&id).await;
        let data = result?;
        let models = data
            .get("models")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        Ok(models.iter().filter_map(model_info).collect())
    }

    /// Remove app-built images not used by any container.
    pub async fn prune_images(&self) -> Result<PruneReport> {
        let containers = self
            .docker
            .list_containers(Some(
                ListContainersOptionsBuilder::default().all(true).build(),
            ))
            .await
            .context("listing containers")?;
        let used: HashSet<String> = containers.into_iter().filter_map(|c| c.image_id).collect();
        let images = self
            .docker
            .list_images(Some(ListImagesOptionsBuilder::default().all(false).build()))
            .await
            .context("listing images")?;
        let mut candidates: Vec<_> = images
            .into_iter()
            .filter(|img| {
                img.repo_tags
                    .iter()
                    .any(|t| t.starts_with(IMAGE_REPO_PREFIX))
                    || img.labels.contains_key(LABEL_APP)
            })
            .filter(|img| !used.contains(&img.id))
            .collect();
        // Children (agent layers) before their bases so layers are actually freed.
        candidates.sort_by_key(|img| {
            !img.repo_tags
                .iter()
                .any(|t| t.starts_with(&format!("{IMAGE_REPO_PREFIX}agent:")))
        });
        let mut report = PruneReport {
            images_removed: 0,
            bytes_reclaimed: 0,
        };
        for img in candidates {
            let opts = RemoveImageOptionsBuilder::default().force(true).build();
            match self.docker.remove_image(&img.id, Some(opts), None).await {
                Ok(items) if items.iter().any(|i| i.deleted.is_some()) => {
                    report.images_removed += 1;
                    report.bytes_reclaimed += img.size.max(0) as u64;
                }
                Ok(_) => {}
                Err(e) if is_not_found(&e) => {}
                Err(e) => tracing::warn!("removing image {} ({:?}): {e}", img.id, img.repo_tags),
            }
        }
        Ok(report)
    }

    /// On startup: remove containers labeled `dev.jobless-developer` left from a previous app session.
    pub async fn cleanup_orphans(&self) -> Result<()> {
        let filters = HashMap::from([("label", vec![LABEL_APP])]);
        let containers = self
            .docker
            .list_containers(Some(
                ListContainersOptionsBuilder::default()
                    .all(true)
                    .filters(&filters)
                    .build(),
            ))
            .await
            .context("listing app containers")?;
        for c in containers {
            if let Some(id) = c.id {
                tracing::info!(
                    "removing orphaned container {:?}",
                    c.names.unwrap_or_default()
                );
                self.force_remove(&id).await?;
            }
        }
        let networks = self
            .docker
            .list_networks(Some(
                ListNetworksOptionsBuilder::default()
                    .filters(&filters)
                    .build(),
            ))
            .await
            .context("listing app networks")?;
        for n in networks {
            if let Some(name) = n.name {
                tracing::info!("removing orphaned network {name}");
                if let Err(e) = self.docker.remove_network(&name).await
                    && !is_not_found(&e)
                {
                    tracing::warn!("removing network {name}: {e}");
                }
            }
        }
        Ok(())
    }

    // ---- helpers -------------------------------------------------------------------------------

    async fn ensure_network(&self, name: &str, run_id: &str) -> Result<()> {
        match self.docker.inspect_network(name, None).await {
            Ok(_) => return Ok(()),
            Err(e) if is_not_found(&e) => {}
            Err(e) => return Err(e).with_context(|| format!("inspecting network {name}")),
        }
        let req = NetworkCreateRequest {
            name: name.to_owned(),
            driver: Some("bridge".into()),
            internal: Some(true),
            labels: Some(HashMap::from([
                (LABEL_APP.to_owned(), "1".to_owned()),
                (LABEL_RUN.to_owned(), run_id.to_owned()),
            ])),
            ..Default::default()
        };
        match self.docker.create_network(req).await {
            Ok(_) => Ok(()),
            Err(bollard::errors::Error::DockerResponseServerError {
                status_code: 409, ..
            }) => Ok(()),
            Err(e) => Err(e).with_context(|| format!("creating network {name}")),
        }
    }

    /// Create, attach, start; returns the container id and its pi session. Removes the container on failure.
    async fn start_pi_container(&self, c: PiContainer) -> Result<(String, PiSession)> {
        let mut host_config = c.host_config;
        host_config.mounts = Some(c.mounts);
        host_config.init = Some(true);
        host_config.security_opt = Some(vec!["no-new-privileges:true".into()]);
        let body = ContainerCreateBody {
            image: Some(c.image.clone()),
            labels: Some(c.labels),
            env: Some(c.env),
            entrypoint: Some(vec!["pi".into()]),
            cmd: Some(c.args),
            working_dir: Some(c.working_dir),
            tty: Some(false),
            open_stdin: Some(true),
            stdin_once: Some(false),
            attach_stdin: Some(true),
            attach_stdout: Some(true),
            attach_stderr: Some(true),
            host_config: Some(host_config),
            ..Default::default()
        };
        let id = self
            .docker
            .create_container(
                Some(
                    CreateContainerOptionsBuilder::default()
                        .name(&c.name)
                        .build(),
                ),
                body,
            )
            .await
            .with_context(|| format!("creating container {} from {}", c.name, c.image))?
            .id;
        let result: Result<PiSession> = async {
            // Attach before start so no output is lost.
            let attach = self
                .docker
                .attach_container(
                    &id,
                    Some(
                        AttachContainerOptionsBuilder::default()
                            .stream(true)
                            .stdin(true)
                            .stdout(true)
                            .stderr(true)
                            .logs(false)
                            .build(),
                    ),
                )
                .await
                .context("attaching to container")?;
            self.docker
                .start_container(&id, None)
                .await
                .context("starting container")?;
            let (exit_tx, exit_rx) = oneshot::channel();
            let docker = self.docker.clone();
            let wait_id = id.clone();
            tokio::spawn(async move {
                let opts = WaitContainerOptionsBuilder::default()
                    .condition("not-running")
                    .build();
                let code = match docker.wait_container(&wait_id, Some(opts)).next().await {
                    Some(Ok(r)) => r.status_code,
                    Some(Err(bollard::errors::Error::DockerContainerWaitError {
                        code, ..
                    })) => code,
                    _ => return,
                };
                let _ = exit_tx.send(code);
            });
            Ok(PiSession::new(attach.input, attach.output, Some(exit_rx)))
        }
        .await;
        match result {
            Ok(pi) => {
                tracing::info!("started {} ({})", c.name, &id[..12.min(id.len())]);
                Ok((id, pi))
            }
            Err(e) => {
                let _ = self.force_remove(&id).await;
                Err(e)
            }
        }
    }

    async fn force_remove(&self, container: &str) -> Result<()> {
        let opts = RemoveContainerOptionsBuilder::default()
            .force(true)
            .v(true)
            .build();
        match self.docker.remove_container(container, Some(opts)).await {
            Ok(()) => Ok(()),
            Err(e) if is_not_found(&e) => Ok(()),
            // 409: removal already in progress.
            Err(bollard::errors::Error::DockerResponseServerError {
                status_code: 409, ..
            }) => Ok(()),
            Err(e) => Err(e).with_context(|| format!("removing container {container}")),
        }
    }

    pub(crate) async fn container_logs(&self, id: &str, tail: usize) -> String {
        let opts = LogsOptionsBuilder::default()
            .stdout(true)
            .stderr(true)
            .tail(&tail.to_string())
            .build();
        let mut stream = self.docker.logs(id, Some(opts));
        let mut out = Vec::new();
        while let Some(Ok(chunk)) = stream.next().await {
            out.extend_from_slice(chunk.as_ref());
        }
        String::from_utf8_lossy(&out).into_owned()
    }

    /// Run a command in a container and wait for it, ignoring output.
    async fn quiet_exec(&self, container_id: &str, cmd: Vec<String>) -> Result<()> {
        let exec = self
            .docker
            .create_exec(
                container_id,
                CreateExecOptions::<String> {
                    attach_stdout: Some(true),
                    attach_stderr: Some(true),
                    cmd: Some(cmd),
                    ..Default::default()
                },
            )
            .await?
            .id;
        if let StartExecResults::Attached { mut output, .. } =
            self.docker.start_exec(&exec, None).await?
        {
            while output.next().await.is_some() {}
        }
        Ok(())
    }

    /// Kill a timed-out exec's process tree (pid recorded by the exec wrapper).
    async fn kill_exec_tree(&self, container_id: &str, pid_file: &str) {
        let script = format!(
            "kill_tree() {{ for c in $(cat /proc/$1/task/*/children 2>/dev/null); do kill_tree $c; done; kill -KILL $1 2>/dev/null; }}; \
             p=$(cat {pid_file} 2>/dev/null) && [ -n \"$p\" ] && kill_tree $p; rm -f {pid_file}"
        );
        let kill = self.quiet_exec(container_id, vec!["sh".into(), "-c".into(), script]);
        if let Err(e) = tokio::time::timeout(Duration::from_secs(10), kill)
            .await
            .unwrap_or_else(|_| Err(anyhow!("timed out")))
        {
            tracing::warn!("killing timed-out exec in {container_id}: {e:#}");
        }
    }
}

/// Environment every pi container gets.
fn pi_env() -> Vec<String> {
    vec![
        format!("PI_CODING_AGENT_DIR={CONTAINER_PI_DIR}"),
        // pi.dev is not allowlisted: skip catalog refreshes, version checks and tool downloads.
        // Provider requests and OAuth token refresh are unaffected.
        "PI_OFFLINE=1".into(),
        "PI_SKIP_VERSION_CHECK=1".into(),
        "PI_TELEMETRY=0".into(),
    ]
}

fn bind(host: &std::path::Path, container: &str, read_only: bool) -> DockerMount {
    DockerMount {
        source: Some(host.to_string_lossy().into_owned()),
        target: Some(container.to_owned()),
        typ: Some(MountType::BIND),
        read_only: Some(read_only),
        ..Default::default()
    }
}

fn short_id() -> String {
    const ALPHABET: [char; 36] = [
        'a', 'b', 'c', 'd', 'e', 'f', 'g', 'h', 'i', 'j', 'k', 'l', 'm', 'n', 'o', 'p', 'q', 'r',
        's', 't', 'u', 'v', 'w', 'x', 'y', 'z', '0', '1', '2', '3', '4', '5', '6', '7', '8', '9',
    ];
    nanoid::nanoid!(8, &ALPHABET)
}

fn is_not_found(e: &bollard::errors::Error) -> bool {
    matches!(
        e,
        bollard::errors::Error::DockerResponseServerError {
            status_code: 404,
            ..
        }
    )
}

fn model_info(m: &Value) -> Option<ModelInfo> {
    let s = |k: &str| m.get(k).and_then(Value::as_str).map(str::to_owned);
    let id = s("id")?;
    Some(ModelInfo {
        provider: s("provider")?,
        name: s("name").unwrap_or_else(|| id.clone()),
        id,
        reasoning: m.get("reasoning").and_then(Value::as_bool).unwrap_or(false),
        context_window: m.get("contextWindow").and_then(Value::as_u64),
        cost_input: m.pointer("/cost/input").and_then(Value::as_f64),
        cost_output: m.pointer("/cost/output").and_then(Value::as_f64),
    })
}
