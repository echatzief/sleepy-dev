//! Tauri IPC commands. This module is the UI contract; `src/lib/api.ts` wraps every command.
//! Errors are returned as display strings. Each domain file holds its commands together with the
//! `impl AppState` logic behind them, so that logic can be driven without Tauri.

pub mod changes;
pub mod docker;
pub mod host_accounts;
pub mod models;
pub mod plan;
pub mod pr;
pub mod prompts;
pub mod repos;
pub mod runs;
pub mod settings;
pub mod stages;

pub use changes::*;
pub use docker::*;
pub use host_accounts::*;
pub use models::*;
pub use plan::*;
pub use pr::*;
pub use prompts::*;
pub use repos::*;
pub use runs::*;
pub use settings::*;
pub use stages::*;

type CmdResult<T> = Result<T, String>;

fn err(e: anyhow::Error) -> String {
    format!("{e:#}")
}
