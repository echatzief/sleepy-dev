use serde::{Deserialize, Serialize};

use super::{Id, RunId, Usage};

/// Deltas are streamed but never persisted. `seq` is unique and increasing across all events;
/// within a stage, events are emitted in `seq` order.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StageEvent {
    pub seq: i64,
    pub run_id: RunId,
    pub stage_id: Id,
    pub ts: String,
    #[serde(flatten)]
    pub body: StageEventBody,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum StageEventBody {
    TextDelta {
        delta: String,
    },
    ThinkingDelta {
        delta: String,
    },
    AssistantText {
        text: String,
    },
    ToolStart {
        tool_call_id: String,
        tool_name: String,
        args: serde_json::Value,
    },
    ToolEnd {
        tool_call_id: String,
        tool_name: String,
        is_error: bool,
        duration_ms: Option<u64>,
        output: String,
    },
    Log {
        level: String,
        message: String,
    },
    Usage {
        usage: Usage,
    },
}

impl StageEventBody {
    pub fn is_live_only(&self) -> bool {
        matches!(
            self,
            StageEventBody::TextDelta { .. } | StageEventBody::ThinkingDelta { .. }
        )
    }
}

/// Streamed text/thinking of the assistant message in progress (not yet an `assistant_text`),
/// as of event `seq`: it reflects every event of the stage with `seq <= self.seq` and none after.
/// Empty when the stage is not running.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StagePartial {
    pub seq: i64,
    pub text: String,
    pub thinking: String,
}

pub mod events {
    pub const RUN_UPDATED: &str = "run-updated";
    pub const STAGE_EVENT: &str = "stage-event";
}
