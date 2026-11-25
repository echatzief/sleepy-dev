//! Domain and IPC types shared by the backend modules and the Svelte UI.
//! Every type here crosses the Tauri boundary; `src/lib/types.ts` mirrors it.

pub mod diff;
pub mod event;
pub mod feedback;
pub mod host;
pub mod misc;
pub mod plan;
pub mod prompt;
pub mod repo;
pub mod review;
pub mod run;
pub mod settings;
pub mod stage;

pub use diff::*;
pub use event::*;
pub use feedback::*;
pub use host::*;
pub use misc::*;
pub use plan::*;
pub use prompt::*;
pub use repo::*;
pub use review::*;
pub use run::*;
pub use settings::*;
pub use stage::*;
