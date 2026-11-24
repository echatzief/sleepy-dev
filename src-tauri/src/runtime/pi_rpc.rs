//! pi RPC client over an attached container's stdio (JSONL, LF framing; see pi docs `rpc.md`).

use anyhow::Result;
use tokio_util::sync::CancellationToken;

use crate::types::{StageEventBody, Usage};

pub struct PiSession {
    // Implementation-defined: stdin writer, stdout record reader, id counter, pending responses.
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Settled {
    Completed,
    /// pi reported `agent_settled { aborted: true }`.
    Aborted,
    /// `cancel` fired; `abort` was sent and pi settled.
    Cancelled,
}

impl PiSession {
    /// Send `prompt` and consume events until `agent_settled`.
    /// `on_event` receives condensed events (`StageEventBody`), including live-only deltas and
    /// pi stderr lines as `Log`. On `cancel`, sends `abort` and returns `Settled::Cancelled`.
    /// Errors if the container exits or stdout closes before settling.
    pub async fn prompt_and_wait(
        &mut self,
        message: &str,
        cancel: &CancellationToken,
        on_event: &mut (dyn FnMut(StageEventBody) + Send),
    ) -> Result<Settled> {
        todo!()
    }

    /// `get_session_stats` → tokens and cost.
    pub async fn session_stats(&mut self) -> Result<Usage> {
        todo!()
    }

    /// `get_last_assistant_text`.
    pub async fn last_assistant_text(&mut self) -> Result<Option<String>> {
        todo!()
    }

    /// Close stdin and wait up to 10s for pi to exit.
    pub async fn shutdown(self) -> Result<()> {
        todo!()
    }
}
