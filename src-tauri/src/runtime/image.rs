//! Agent image = repo base image + pi layer.
//!
//! Base resolution order (in the workspace):
//! 1. `.devcontainer/devcontainer.json` (or `.devcontainer.json`): `image`, or `build.dockerfile`
//!    + `build.context` + `build.args`. Devcontainer features are ignored (logged).
//! 2. `Dockerfile` at the repo root.
//! 3. Fallback `jobless-developer/base:<hash>` (Debian slim + git, build-essential, Python, rustup).
//!
//! The pi layer installs its own Node runtime under `/opt/jd-node` and
//! `@earendil-works/pi-coding-agent@<pi_version>` under `/opt/jd-pi`, so it never conflicts with the
//! repo's toolchain. Tag: `jobless-developer/agent:<sha256(base config files + pi version + layer)[..16]>`.

use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct ImageSpec {
    pub workspace: PathBuf,
    pub pi_version: String,
}
