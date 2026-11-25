//! Agent image = repo base image + pi layer.
//!
//! Base resolution order (in the workspace):
//! 1. `.devcontainer/devcontainer.json` (or `.devcontainer.json`): `image`, or `build.dockerfile`
//!    + `build.context` + `build.args` (+ `build.target`; legacy top-level `dockerFile`/`context`).
//!      Paths are relative to the devcontainer.json's folder and must stay inside the workspace.
//!      Devcontainer features and compose setups are ignored (logged).
//! 2. `Dockerfile` at the repo root.
//! 3. Fallback `jobless-developer/base:<hash>`: a full build image (Debian trixie; Rust with clippy and
//!    rustfmt, Node with pnpm/yarn, Python with uv, Go, Java with Maven, and common native -dev
//!    libraries including GTK/WebKit for Tauri). See `assets/base.Dockerfile`.
//!
//! Repo Dockerfiles are built (classic builder) from an in-memory tar of the context directory,
//! excluding `.git` and paths matched by a minimal `.dockerignore` reading; the result is tagged
//! `jobless-developer/base:<sha256(config files)[..16]>`. A devcontainer `image` is pulled if absent.
//!
//! The pi layer installs its own Node runtime under `/opt/jd-node` and
//! `@earendil-works/pi-coding-agent@<pi_version>` under `/opt/jd-pi`, so it never conflicts with the
//! repo's toolchain. Tag: `jobless-developer/agent:<sha256(base config files + pi version + layer)[..16]>`
//! (the base image id stands in for its config files). Existing tags are reused, never rebuilt.
//! All built images carry the label `dev.jobless-developer=1`.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, bail};
use bollard::Docker;
use bollard::query_parameters::{BuildImageOptionsBuilder, CreateImageOptionsBuilder};
use futures_util::StreamExt;
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::LABEL_APP;

pub const IMAGE_REPO_PREFIX: &str = "jobless-developer/";

const BASE_DOCKERFILE: &str = include_str!("../../assets/base.Dockerfile");
const PI_LAYER_DOCKERFILE: &str = include_str!("../../assets/pi-layer.Dockerfile");
const INSTALL_PI_SH: &str = include_str!("../../assets/install-pi.sh");
const PROXY_DOCKERFILE: &str = include_str!("../../assets/proxy.Dockerfile");
const TINYPROXY_CONF: &str = include_str!("../../assets/tinyproxy.conf");

/// Name the repo Dockerfile is injected under in the build context.
const INJECTED_DOCKERFILE: &str = ".jobless-developer.Dockerfile";

pub type Log<'a> = &'a (dyn Fn(String) + Send + Sync);

#[derive(Debug, Clone)]
pub struct ImageSpec {
    pub workspace: PathBuf,
    pub pi_version: String,
}

/// Where the base image comes from.
#[derive(Debug, Clone, PartialEq)]
pub enum BaseSource {
    /// Prebuilt image reference (devcontainer `image`).
    Image(String),
    /// Repo Dockerfile build.
    Dockerfile {
        context_dir: PathBuf,
        dockerfile: PathBuf,
        args: HashMap<String, String>,
        target: Option<String>,
        /// Config file contents feeding the content hash (devcontainer.json, Dockerfile).
        config: Vec<u8>,
    },
    /// App fallback base image.
    Fallback,
}

/// Resolve the base image source for a workspace (see module docs).
pub fn resolve_base(workspace: &Path, log: Log<'_>) -> Result<BaseSource> {
    let root = workspace
        .canonicalize()
        .with_context(|| format!("workspace {}", workspace.display()))?;
    for candidate in [".devcontainer/devcontainer.json", ".devcontainer.json"] {
        let path = root.join(candidate);
        if !path.is_file() {
            continue;
        }
        let text =
            std::fs::read_to_string(&path).with_context(|| format!("reading {candidate}"))?;
        let json: Value = json5::from_str(&text).with_context(|| format!("parsing {candidate}"))?;
        if let Some(source) = devcontainer_source(&root, &path, &text, &json, log)? {
            return Ok(source);
        }
        log(format!(
            "{candidate} has no usable image/build; falling back"
        ));
        break;
    }
    let dockerfile = root.join("Dockerfile");
    if dockerfile.is_file() {
        log("using repo Dockerfile".into());
        let config = std::fs::read(&dockerfile).context("reading Dockerfile")?;
        return Ok(BaseSource::Dockerfile {
            context_dir: root,
            dockerfile,
            args: HashMap::new(),
            target: None,
            config,
        });
    }
    log("no devcontainer or Dockerfile; using the default base image".into());
    Ok(BaseSource::Fallback)
}

fn devcontainer_source(
    root: &Path,
    path: &Path,
    text: &str,
    json: &Value,
    log: Log<'_>,
) -> Result<Option<BaseSource>> {
    if json
        .get("features")
        .and_then(Value::as_object)
        .is_some_and(|f| !f.is_empty())
    {
        log("devcontainer features are not supported and will be ignored".into());
    }
    if json.get("dockerComposeFile").is_some() {
        log("devcontainer docker compose setups are not supported".into());
    }
    if let Some(image) = json.get("image").and_then(Value::as_str) {
        log(format!("using devcontainer image {image}"));
        return Ok(Some(BaseSource::Image(image.to_owned())));
    }
    let build = json.get("build");
    let str_at = |key: &str, legacy: &str| {
        build
            .and_then(|b| b.get(key))
            .or_else(|| json.get(legacy))
            .and_then(Value::as_str)
            .map(str::to_owned)
    };
    let Some(dockerfile_rel) = str_at("dockerfile", "dockerFile") else {
        return Ok(None);
    };
    let base_dir = path.parent().context("devcontainer.json has no parent")?;
    let context_rel = str_at("context", "context").unwrap_or_else(|| ".".into());
    let dockerfile = contained(root, &base_dir.join(&dockerfile_rel))
        .context("devcontainer build.dockerfile")?;
    let context_dir =
        contained(root, &base_dir.join(&context_rel)).context("devcontainer build.context")?;
    if !dockerfile.is_file() {
        bail!("devcontainer dockerfile {} not found", dockerfile.display());
    }
    if !context_dir.is_dir() {
        bail!(
            "devcontainer build context {} not found",
            context_dir.display()
        );
    }
    let args: HashMap<String, String> = build
        .and_then(|b| b.get("args"))
        .and_then(Value::as_object)
        .map(|m| {
            m.iter()
                .map(|(k, v)| {
                    (
                        k.clone(),
                        v.as_str()
                            .map(str::to_owned)
                            .unwrap_or_else(|| v.to_string()),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let target = build
        .and_then(|b| b.get("target"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    let mut config = text.as_bytes().to_vec();
    config.extend(std::fs::read(&dockerfile).context("reading devcontainer Dockerfile")?);
    log(format!(
        "using devcontainer Dockerfile {dockerfile_rel} (context {context_rel})"
    ));
    Ok(Some(BaseSource::Dockerfile {
        context_dir,
        dockerfile,
        args,
        target,
        config,
    }))
}

/// Canonicalize `path` and require it to be inside `root`.
fn contained(root: &Path, path: &Path) -> Result<PathBuf> {
    let canon = path
        .canonicalize()
        .with_context(|| format!("{} does not exist", path.display()))?;
    if !canon.starts_with(root) {
        bail!("{} is outside the workspace", path.display());
    }
    Ok(canon)
}

pub fn short_hash(parts: &[&[u8]]) -> String {
    let mut h = Sha256::new();
    for p in parts {
        h.update((p.len() as u64).to_le_bytes());
        h.update(p);
    }
    hex::encode(h.finalize())[..16].to_owned()
}

/// Image id if `reference` exists locally.
pub async fn image_id(docker: &Docker, reference: &str) -> Result<Option<String>> {
    match docker.inspect_image(reference).await {
        Ok(info) => Ok(Some(info.id.unwrap_or_default())),
        Err(bollard::errors::Error::DockerResponseServerError {
            status_code: 404, ..
        }) => Ok(None),
        Err(e) => Err(e).with_context(|| format!("inspecting image {reference}")),
    }
}

/// Build (if missing) and return the agent image for `spec`.
pub async fn ensure_agent_image(docker: &Docker, spec: &ImageSpec, log: Log<'_>) -> Result<String> {
    let source = {
        let workspace = spec.workspace.clone();
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        let source = tokio::task::spawn_blocking(move || {
            resolve_base(&workspace, &move |m| drop(tx.send(m)))
        })
        .await??;
        rx.try_iter().for_each(log);
        source
    };
    let base = ensure_base_image(docker, &source, log).await?;
    ensure_pi_layer(docker, &base, &spec.pi_version, log).await
}

/// Fallback base + pi layer: a pi-capable image independent of any repo.
pub async fn ensure_tool_image(docker: &Docker, pi_version: &str, log: Log<'_>) -> Result<String> {
    let base = ensure_base_image(docker, &BaseSource::Fallback, log).await?;
    ensure_pi_layer(docker, &base, pi_version, log).await
}

/// Proxy image (tinyproxy on alpine) from assets.
pub async fn ensure_proxy_image(docker: &Docker, log: Log<'_>) -> Result<String> {
    let tag = format!(
        "{IMAGE_REPO_PREFIX}proxy:{}",
        short_hash(&[PROXY_DOCKERFILE.as_bytes(), TINYPROXY_CONF.as_bytes()])
    );
    if image_id(docker, &tag).await?.is_some() {
        return Ok(tag);
    }
    let tar = assets_tar(&[
        ("Dockerfile", PROXY_DOCKERFILE.as_bytes()),
        ("tinyproxy.conf", TINYPROXY_CONF.as_bytes()),
    ])?;
    build(docker, tar, "Dockerfile", &tag, &HashMap::new(), None, log).await?;
    Ok(tag)
}

/// Returns a local reference to the base image (built or pulled if needed).
async fn ensure_base_image(docker: &Docker, source: &BaseSource, log: Log<'_>) -> Result<String> {
    match source {
        BaseSource::Image(reference) => {
            if image_id(docker, reference).await?.is_none() {
                pull(docker, reference, log).await?;
            }
            Ok(reference.clone())
        }
        BaseSource::Fallback => {
            let tag = format!(
                "{IMAGE_REPO_PREFIX}base:{}",
                short_hash(&[BASE_DOCKERFILE.as_bytes()])
            );
            if image_id(docker, &tag).await?.is_none() {
                log(format!("building default base image {tag}"));
                let tar = assets_tar(&[("Dockerfile", BASE_DOCKERFILE.as_bytes())])?;
                build(docker, tar, "Dockerfile", &tag, &HashMap::new(), None, log).await?;
            }
            Ok(tag)
        }
        BaseSource::Dockerfile {
            context_dir,
            dockerfile,
            args,
            target,
            config,
        } => {
            let mut sorted_args: Vec<_> = args.iter().map(|(k, v)| format!("{k}={v}")).collect();
            sorted_args.sort();
            let args_blob = sorted_args.join("\n");
            let target_blob = target.clone().unwrap_or_default();
            let tag = format!(
                "{IMAGE_REPO_PREFIX}base:{}",
                short_hash(&[config, args_blob.as_bytes(), target_blob.as_bytes()])
            );
            if image_id(docker, &tag).await?.is_some() {
                return Ok(tag);
            }
            log(format!("building repo base image {tag}"));
            let (dir, df) = (context_dir.clone(), dockerfile.clone());
            let tar = tokio::task::spawn_blocking(move || context_tar(&dir, &df)).await??;
            log(format!(
                "build context: {:.1} MiB",
                tar.len() as f64 / 1048576.0
            ));
            build(
                docker,
                tar,
                INJECTED_DOCKERFILE,
                &tag,
                args,
                target.as_deref(),
                log,
            )
            .await?;
            Ok(tag)
        }
    }
}

async fn ensure_pi_layer(
    docker: &Docker,
    base: &str,
    pi_version: &str,
    log: Log<'_>,
) -> Result<String> {
    let base_id = image_id(docker, base)
        .await?
        .with_context(|| format!("base image {base} missing"))?;
    let tag = format!(
        "{IMAGE_REPO_PREFIX}agent:{}",
        short_hash(&[
            base_id.as_bytes(),
            pi_version.as_bytes(),
            PI_LAYER_DOCKERFILE.as_bytes(),
            INSTALL_PI_SH.as_bytes()
        ])
    );
    if image_id(docker, &tag).await?.is_some() {
        return Ok(tag);
    }
    log(format!(
        "building pi layer {tag} (pi {pi_version}) on {base}"
    ));
    let tar = assets_tar(&[
        ("Dockerfile", PI_LAYER_DOCKERFILE.as_bytes()),
        ("install-pi.sh", INSTALL_PI_SH.as_bytes()),
    ])?;
    let args = HashMap::from([
        ("BASE_IMAGE".to_owned(), base.to_owned()),
        ("PI_VERSION".to_owned(), pi_version.to_owned()),
    ]);
    build(docker, tar, "Dockerfile", &tag, &args, None, log).await?;
    Ok(tag)
}

async fn build(
    docker: &Docker,
    tar: Vec<u8>,
    dockerfile: &str,
    tag: &str,
    args: &HashMap<String, String>,
    target: Option<&str>,
    log: Log<'_>,
) -> Result<()> {
    let labels = HashMap::from([(LABEL_APP, "1")]);
    let mut opts = BuildImageOptionsBuilder::default()
        .dockerfile(dockerfile)
        .t(tag)
        .rm(true)
        .forcerm(true)
        .buildargs(args)
        .labels(&labels);
    if let Some(target) = target {
        opts = opts.target(target);
    }
    let mut stream = docker.build_image(opts.build(), None, Some(bollard::body_full(tar.into())));
    while let Some(item) = stream.next().await {
        let info = item.with_context(|| format!("building {tag}"))?;
        if let Some(err) = info.error_detail {
            bail!("building {tag} failed: {}", err.message.unwrap_or_default());
        }
        if let Some(text) = info.stream {
            for line in text.lines().map(str::trim_end).filter(|l| !l.is_empty()) {
                log(line.to_owned());
            }
        }
        if let Some(status) = info.status {
            log(status);
        }
    }
    if image_id(docker, tag).await?.is_none() {
        bail!("build of {tag} finished without producing the image");
    }
    log(format!("built {tag}"));
    Ok(())
}

async fn pull(docker: &Docker, reference: &str, log: Log<'_>) -> Result<()> {
    let reference = with_default_tag(reference);
    log(format!("pulling {reference}"));
    let opts = CreateImageOptionsBuilder::default()
        .from_image(&reference)
        .build();
    let mut stream = docker.create_image(Some(opts), None, None);
    while let Some(item) = stream.next().await {
        let info = item.with_context(|| format!("pulling {reference}"))?;
        if let Some(err) = info.error_detail {
            bail!(
                "pulling {reference} failed: {}",
                err.message.unwrap_or_default()
            );
        }
        match info.status.as_deref() {
            None | Some("Downloading" | "Extracting" | "Waiting" | "Verifying Checksum") => {}
            Some(status) => log(match info.id {
                Some(id) => format!("{id}: {status}"),
                None => status.to_owned(),
            }),
        }
    }
    Ok(())
}

/// `name` → `name:latest` unless it has a tag or digest (avoids pulling every tag).
fn with_default_tag(reference: &str) -> String {
    let last = reference.rsplit('/').next().unwrap_or(reference);
    if reference.contains('@') || last.contains(':') {
        reference.to_owned()
    } else {
        format!("{reference}:latest")
    }
}

/// Tar of in-memory files (asset build contexts).
pub fn assets_tar(files: &[(&str, &[u8])]) -> Result<Vec<u8>> {
    let mut builder = tar::Builder::new(Vec::new());
    for (name, data) in files {
        let mut header = tar::Header::new_gnu();
        header.set_size(data.len() as u64);
        header.set_mode(if name.ends_with(".sh") { 0o755 } else { 0o644 });
        header.set_mtime(0);
        header.set_cksum();
        builder.append_data(&mut header, name, *data)?;
    }
    Ok(builder.into_inner()?)
}

/// Tar the build context `dir` (minus `.git` and `.dockerignore` matches) plus `dockerfile`
/// injected as `INJECTED_DOCKERFILE`.
fn context_tar(dir: &Path, dockerfile: &Path) -> Result<Vec<u8>> {
    let ignore = DockerIgnore::load(dir);
    let mut builder = tar::Builder::new(Vec::new());
    builder.mode(tar::HeaderMode::Deterministic);
    builder.follow_symlinks(false);
    add_dir(&mut builder, dir, Path::new(""), &ignore)?;
    let df =
        std::fs::read(dockerfile).with_context(|| format!("reading {}", dockerfile.display()))?;
    let mut header = tar::Header::new_gnu();
    header.set_size(df.len() as u64);
    header.set_mode(0o644);
    header.set_cksum();
    builder.append_data(&mut header, INJECTED_DOCKERFILE, df.as_slice())?;
    Ok(builder.into_inner()?)
}

fn add_dir(
    builder: &mut tar::Builder<Vec<u8>>,
    root: &Path,
    rel: &Path,
    ignore: &DockerIgnore,
) -> Result<()> {
    let dir = root.join(rel);
    let mut entries: Vec<_> = std::fs::read_dir(&dir)
        .with_context(|| format!("reading {}", dir.display()))?
        .collect::<std::io::Result<_>>()?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let name = entry.file_name();
        let rel_path = rel.join(&name);
        if rel.as_os_str().is_empty() && name == ".git" {
            continue;
        }
        let rel_str = unix_path(&rel_path);
        if ignore.is_ignored(&rel_str) {
            continue;
        }
        let ft = entry.file_type()?;
        if ft.is_dir() {
            builder.append_dir(&rel_path, entry.path())?;
            add_dir(builder, root, &rel_path, ignore)?;
        } else if ft.is_file() || ft.is_symlink() {
            builder.append_path_with_name(entry.path(), &rel_path)?;
        }
    }
    Ok(())
}

fn unix_path(p: &Path) -> String {
    p.components()
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// Minimal `.dockerignore`: exclusion patterns with `*`, `?` and `**`; a pattern also excludes
/// everything below a matched directory. `!` re-inclusions are not supported (skipped).
struct DockerIgnore {
    patterns: Vec<String>,
}

impl DockerIgnore {
    fn load(dir: &Path) -> Self {
        let patterns = std::fs::read_to_string(dir.join(".dockerignore"))
            .unwrap_or_default()
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .filter(|l| {
                if l.starts_with('!') {
                    tracing::debug!(".dockerignore re-inclusion `{l}` is not supported");
                }
                !l.starts_with('!')
            })
            .map(|l| l.trim_start_matches("./").trim_matches('/').to_owned())
            .filter(|l| !l.is_empty())
            .collect();
        Self { patterns }
    }

    fn is_ignored(&self, rel: &str) -> bool {
        self.patterns.iter().any(|p| {
            // Match the path itself or any ancestor directory of it.
            let mut prefix_end = rel.len();
            loop {
                if glob_match(p, &rel[..prefix_end]) {
                    return true;
                }
                match rel[..prefix_end].rfind('/') {
                    Some(i) => prefix_end = i,
                    None => return false,
                }
            }
        })
    }
}

/// Glob over `/`-separated paths: `*` and `?` stay within a segment, `**` spans segments.
fn glob_match(pattern: &str, path: &str) -> bool {
    fn rec(p: &[u8], s: &[u8]) -> bool {
        match p.first() {
            None => s.is_empty(),
            Some(b'*') if p.get(1) == Some(&b'*') => {
                let mut rest = &p[2..];
                if rest.first() == Some(&b'/') {
                    rest = &rest[1..];
                    // `**/` may match zero segments.
                    if rec(rest, s) {
                        return true;
                    }
                }
                (0..=s.len()).any(|i| rec(rest, &s[i..]))
            }
            Some(b'*') => (0..=s.len())
                .take_while(|&i| i == 0 || s[i - 1] != b'/')
                .any(|i| rec(&p[1..], &s[i..])),
            Some(b'?') => !s.is_empty() && s[0] != b'/' && rec(&p[1..], &s[1..]),
            Some(c) => s.first() == Some(c) && rec(&p[1..], &s[1..]),
        }
    }
    rec(pattern.as_bytes(), path.as_bytes())
}
