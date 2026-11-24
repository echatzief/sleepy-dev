pub mod commands;
pub mod db;
pub mod git;
pub mod githost;
pub mod pipeline;
pub mod prompts;
pub mod repo_config;
pub mod runtime;
pub mod secrets;
pub mod state;
pub mod types;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .invoke_handler(tauri::generate_handler![
            commands::docker_status,
            commands::prune_images,
            commands::get_settings,
            commands::save_settings,
            commands::default_prompt,
            commands::list_prompt_versions,
            commands::save_prompt,
            commands::list_models,
            commands::list_host_accounts,
            commands::save_host_account,
            commands::delete_host_account,
            commands::list_repos,
            commands::add_repo,
            commands::update_repo_settings,
            commands::delete_repo,
            commands::list_branches,
            commands::create_run,
            commands::list_runs,
            commands::get_run,
            commands::get_stage_events,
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
