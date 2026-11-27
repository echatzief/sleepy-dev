//! The artifacts dir is mounted from outside the repo so it can never be committed. Agent
//! containers are on an `internal` network and reach the outside only via the allowlist proxy.

pub mod docker;
pub mod image;
pub mod proxy;

pub use docker::{AgentContainer, AgentContainerSpec, ExecResult, Mount, Runtime};
pub use image::ImageSpec;
pub use proxy::RunNetwork;

pub const CONTAINER_WORKSPACE: &str = "/workspace";
pub const CONTAINER_ARTIFACTS: &str = "/jobless-developer/run";
pub const CONTAINER_PI_DIR: &str = "/jobless-developer/pi";
pub const LABEL_RUN: &str = "dev.jobless-developer.run";
pub const LABEL_APP: &str = "dev.jobless-developer";
