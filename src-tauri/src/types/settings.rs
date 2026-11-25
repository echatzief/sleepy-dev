use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Planner,
    Implementer,
    Reviewer,
    PrWriter,
}

impl Role {
    pub const ALL: [Role; 4] = [
        Role::Planner,
        Role::Implementer,
        Role::Reviewer,
        Role::PrWriter,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Role::Planner => "planner",
            Role::Implementer => "implementer",
            Role::Reviewer => "reviewer",
            Role::PrWriter => "pr_writer",
        }
    }
}

/// Model choice for one role. `model` is a pi model reference `provider/id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoleModel {
    pub model: String,
    /// off | minimal | low | medium | high | xhigh | max
    pub thinking: String,
}

/// Partial per-role overrides (repo or run level). Missing roles inherit.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoleModelOverrides {
    pub planner: Option<RoleModel>,
    pub implementer: Option<RoleModel>,
    pub reviewer: Option<RoleModel>,
    pub pr_writer: Option<RoleModel>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoleModels {
    pub planner: RoleModel,
    pub implementer: RoleModel,
    pub reviewer: RoleModel,
    pub pr_writer: RoleModel,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Resources {
    pub cpus: f64,
    pub memory_mb: u64,
}

/// Global settings (singleton row).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlobalSettings {
    pub roles: RoleModels,
    /// Max agent/validation containers running at once across all runs.
    pub max_concurrent_containers: u32,
    pub review_max_passes: u32,
    pub resources: Resources,
    /// Pinned `@earendil-works/pi-coding-agent` version baked into agent images.
    pub pi_version: String,
    /// Hosts every run's proxy allows (LLM providers, package registries).
    pub default_allowlist: Vec<String>,
    /// Branch name pattern; placeholders `{id}` and `{slug}`.
    pub branch_pattern: String,
}

/// Model entry as reported by pi `get_available_models` (subset).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    pub provider: String,
    pub id: String,
    pub name: String,
    pub reasoning: bool,
    pub context_window: Option<u64>,
    /// USD per million tokens.
    pub cost_input: Option<f64>,
    pub cost_output: Option<f64>,
}
