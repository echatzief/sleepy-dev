//! Hooks are disabled for commit/push: worktree contents are agent-written and must not execute
//! on the host. Tokens are passed via `GIT_CONFIG_*` env, never in URLs, argv or `.git/config`.

pub mod actions;
pub mod connection;
pub mod host;

pub use actions::*;
pub use connection::*;
pub use host::*;
