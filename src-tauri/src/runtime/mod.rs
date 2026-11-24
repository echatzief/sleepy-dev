//! Container runtime: Docker (bollard), agent images, per-run egress proxy, pi RPC and pi auth.
//!
//! Container layout for an agent stage:
//! - `/workspace`                  run workspace (rw); for worktrees the repo's git common dir is
//!                                 also mounted at its identical host path so `git` works inside.
//! - `/jobless-developer/run`      run artifacts dir (rw): plan.md, findings-pass-N.json, pr.json, ...
//!                                 Lives outside the repo so it can never be committed.
//! - `/jobless-developer/pi`       per-stage pi agent dir (`PI_CODING_AGENT_DIR`): auth.json copy,
//!                                 settings.json, `system.md` (passed via `--system-prompt`).
//!
//! Agent containers run `pi --mode rpc --no-session --model .. --thinking .. --system-prompt ..`
//! as their entrypoint with stdin kept open; the attached stdio is driven by `PiSession`. They get
//! `PI_OFFLINE=1` (pi.dev catalog refreshes/version checks/tool downloads are skipped; provider
//! calls and OAuth refresh are unaffected) and CPU/memory limits from the stage spec.
//!
//! Networking: each run gets an `internal` Docker network `jd-run-<id>` with no route out, plus a
//! proxy container `jd-proxy-<id>` attached to it and to the default bridge. The proxy only allows
//! CONNECT (port 443) / HTTP to allowlisted hosts and their subdomains. Agent containers get
//! HTTP(S)_PROXY (+ `NODE_USE_ENV_PROXY=1`) pointing at it.
//!
//! Images: `jobless-developer/{base,agent,proxy}:<content hash>`, built from `assets/` and the repo
//! (see `image`); `Runtime::ensure_tool_image` gives a repo-independent pi image.
//!
//! All app containers, networks and built images carry the label `dev.jobless-developer=1`;
//! run-scoped containers/networks also `dev.jobless-developer.run=<run id>`.

pub mod docker;
pub mod image;
pub mod pi_auth;
pub mod pi_rpc;
pub mod proxy;

pub use docker::{AgentContainer, AgentContainerSpec, ExecResult, Mount, Runtime};
pub use image::ImageSpec;
pub use pi_auth::PiAuth;
pub use pi_rpc::{PiSession, Settled};
pub use proxy::RunNetwork;

/// Container paths (see module docs).
pub const CONTAINER_WORKSPACE: &str = "/workspace";
pub const CONTAINER_ARTIFACTS: &str = "/jobless-developer/run";
pub const CONTAINER_PI_DIR: &str = "/jobless-developer/pi";
pub const LABEL_RUN: &str = "dev.jobless-developer.run";
pub const LABEL_APP: &str = "dev.jobless-developer";
