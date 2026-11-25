pub mod commands;
pub mod config;
pub mod db;
pub mod git;
pub mod pi;
pub mod pipeline;
pub mod prompts;
pub mod runtime;
pub mod state;
pub mod types;

use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::pipeline::EventSink;
use crate::types::{Run, StageEvent, events};

/// Forwards pipeline events to the webview and macOS notifications.
struct TauriSink(AppHandle);

impl EventSink for TauriSink {
    fn run_updated(&self, run: &Run) {
        if let Err(e) = self.0.emit(events::RUN_UPDATED, run) {
            tracing::warn!("emitting {}: {e}", events::RUN_UPDATED);
        }
    }

    fn stage_event(&self, event: &StageEvent) {
        if let Err(e) = self.0.emit(events::STAGE_EVENT, event) {
            tracing::warn!("emitting {}: {e}", events::STAGE_EVENT);
        }
    }

    fn notify(&self, title: &str, body: &str) {
        if let Err(e) = self
            .0
            .notification()
            .builder()
            .title(title)
            .body(body)
            .show()
        {
            tracing::warn!("showing notification: {e}");
        }
    }
}

fn init_tracing() {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| {
        tracing_subscriber::EnvFilter::new("info,bollard=warn,hyper=warn,reqwest=warn")
    });
    let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    init_tracing();
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            let sink: Arc<dyn EventSink> = Arc::new(TauriSink(app.handle().clone()));
            let state =
                tauri::async_runtime::block_on(state::AppState::init(state::data_dir(), sink))?;
            app.manage(state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::docker_status,
            commands::prune_images,
            commands::get_settings,
            commands::save_settings,
            commands::default_prompt,
            commands::list_prompt_versions,
            commands::save_prompt,
            commands::delete_repo_prompts,
            commands::list_models,
            commands::list_host_accounts,
            commands::save_host_account,
            commands::delete_host_account,
            commands::list_repos,
            commands::add_repo,
            commands::update_repo_settings,
            commands::update_repo_host_account,
            commands::delete_repo,
            commands::list_branches,
            commands::create_run,
            commands::list_runs,
            commands::get_run,
            commands::get_stage_events,
            commands::get_stage_partial,
            commands::approve_plan,
            commands::edit_plan,
            commands::plan_feedback,
            commands::get_diff,
            commands::approve_changes,
            commands::reject_changes,
            commands::update_pr,
            commands::approve_pr,
            commands::cancel_stage,
            commands::retry_stage,
            commands::abandon_run,
            commands::delete_run_workspace,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
