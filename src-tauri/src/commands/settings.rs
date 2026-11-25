use anyhow::{Result, bail};
use tauri::State;

use crate::pipeline::{self, rules};
use crate::state::AppState;
use crate::types::*;

use super::{CmdResult, err};

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> CmdResult<GlobalSettings> {
    state.db.get_settings().await.map_err(err)
}

#[tauri::command]
pub async fn save_settings(
    state: State<'_, AppState>,
    settings: GlobalSettings,
) -> CmdResult<GlobalSettings> {
    state.save_settings(settings).await.map_err(err)
}

impl AppState {
    pub async fn save_settings(&self, mut settings: GlobalSettings) -> Result<GlobalSettings> {
        if settings.max_concurrent_containers == 0 || settings.max_concurrent_containers > 64 {
            bail!("max concurrent containers must be between 1 and 64");
        }
        pipeline::validate_max_passes(settings.review_max_passes)?;
        validate_resources(&settings.resources)?;
        settings.pi_version = settings.pi_version.trim().to_owned();
        if settings.pi_version.is_empty()
            || !settings
                .pi_version
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || ".-+".contains(c))
        {
            bail!("pi version must be a plain version like 1.6.0");
        }
        settings.branch_pattern = settings.branch_pattern.trim().to_owned();
        rules::validate_branch_pattern(&settings.branch_pattern)?;
        for role in [
            &settings.roles.planner,
            &settings.roles.implementer,
            &settings.roles.reviewer,
            &settings.roles.pr_writer,
        ] {
            validate_role_model(role)?;
        }
        settings.default_allowlist = clean_list(settings.default_allowlist);
        self.db.save_settings(&settings).await?;
        self.orchestrator
            .set_container_capacity(settings.max_concurrent_containers);
        Ok(settings)
    }
}

pub(super) fn validate_resources(r: &Resources) -> Result<()> {
    if !(r.cpus > 0.0 && r.cpus <= 256.0) {
        bail!("CPUs must be between 0 and 256");
    }
    if r.memory_mb < 512 {
        bail!("memory must be at least 512 MB");
    }
    Ok(())
}

pub(super) fn validate_role_model(role: &RoleModel) -> Result<()> {
    let model = role.model.trim();
    if model
        .split_once('/')
        .is_none_or(|(p, m)| p.is_empty() || m.is_empty())
    {
        bail!("model `{model}` must be `provider/id`");
    }
    const LEVELS: [&str; 7] = ["off", "minimal", "low", "medium", "high", "xhigh", "max"];
    if !LEVELS.contains(&role.thinking.as_str()) {
        bail!(
            "thinking level `{}` must be one of {}",
            role.thinking,
            LEVELS.join(", ")
        );
    }
    Ok(())
}

pub(super) fn clean_list(items: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for item in items {
        let item = item.trim();
        if !item.is_empty() && !out.iter().any(|o| o == item) {
            out.push(item.to_owned());
        }
    }
    out
}
