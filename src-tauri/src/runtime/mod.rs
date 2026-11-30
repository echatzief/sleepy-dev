//! The artifacts dir is mounted from outside the repo so it can never be committed. Agent
//! containers are on an `internal` network and reach the outside only via the allowlist proxy.

pub mod docker;
pub mod image;
pub mod proxy;

pub use docker::{AgentContainer, AgentContainerSpec, ExecResult, Mount, Runtime};
pub use image::ImageSpec;
pub use proxy::RunNetwork;

pub const CONTAINER_WORKSPACE: &str = "/workspace";
pub const CONTAINER_ARTIFACTS: &str = "/sleepy-dev/run";
pub const CONTAINER_GIT_COMMON: &str = "/sleepy-dev/git";
pub const CONTAINER_PI_DIR: &str = "/sleepy-dev/pi";
pub const CONTAINER_GIT_CREDENTIALS: &str = "/sleepy-dev/git-credentials";
pub const LABEL_RUN: &str = "dev.sleepy-dev.run";
pub const LABEL_APP: &str = "dev.sleepy-dev";
