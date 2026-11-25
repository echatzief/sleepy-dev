//! Host-side git via the `git` CLI. The user's checkout is never modified except for adding/removing
//! the run's worktree entry.
//!
//! Every invocation runs with `GIT_TERMINAL_PROMPT=0` and `LC_ALL=C`. Hooks are disabled for the
//! commands that would run them (commit, push): worktree contents are agent-written and must not
//! execute on the host. Tokens are passed as an `http.<origin>.extraHeader` through git's
//! `GIT_CONFIG_COUNT`/`GIT_CONFIG_KEY_n`/`GIT_CONFIG_VALUE_n` environment (the env equivalent of
//! `-c`, which keeps the secret out of the process list and error messages); they never reach
//! URLs or `.git/config`.
//!
//! - `connection`: the `Git` command builder and `GitAuth`.
//! - `actions`: repository operations, remote URLs and diff parsing.
//! - `host`: the remote host (GitHub/GitLab) API.

pub mod actions;
pub mod connection;
pub mod host;

pub use actions::*;
pub use connection::*;
pub use host::*;
