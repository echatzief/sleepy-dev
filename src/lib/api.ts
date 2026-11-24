// Typed wrappers for every Tauri command in src-tauri/src/commands.rs, plus event listeners.
// Rejected commands show an error toast and rethrow so callers can stop their flow.

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { toast } from "./toast.svelte";
import {
  EVENTS,
  type AddRepoInput,
  type BranchList,
  type ChangeFeedbackInput,
  type CreateRunInput,
  type DockerStatus,
  type FileDiff,
  type GlobalSettings,
  type HostAccount,
  type HostAccountInput,
  type Id,
  type ModelInfo,
  type PlanVersion,
  type PromptScope,
  type PromptVersion,
  type PruneReport,
  type Repo,
  type RepoSettings,
  type Role,
  type Run,
  type RunDetail,
  type RunId,
  type StageEvent,
  type StagePartial,
} from "./types";

interface CallOptions {
  /** Don't toast on failure (caller shows the error itself). */
  quiet?: boolean;
}

async function call<T>(cmd: string, args?: Record<string, unknown>, opts: CallOptions = {}): Promise<T> {
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    const message = typeof e === "string" ? e : e instanceof Error ? e.message : String(e);
    if (!opts.quiet) toast(message, "error");
    throw new Error(message);
  }
}

export const api = {
  // environment
  dockerStatus: (opts?: CallOptions) => call<DockerStatus>("docker_status", undefined, opts),
  pruneImages: () => call<PruneReport>("prune_images"),

  // settings, prompts, models
  getSettings: () => call<GlobalSettings>("get_settings"),
  saveSettings: (settings: GlobalSettings) => call<GlobalSettings>("save_settings", { settings }),
  defaultPrompt: (role: Role) => call<string>("default_prompt", { role }),
  listPromptVersions: (role: Role, scope: PromptScope, repoId: Id | null) =>
    call<PromptVersion[]>("list_prompt_versions", { role, scope, repoId }),
  savePrompt: (role: Role, scope: PromptScope, repoId: Id | null, content: string) =>
    call<PromptVersion>("save_prompt", { role, scope, repoId, content }),
  deleteRepoPrompts: (role: Role, repoId: Id) => call<void>("delete_repo_prompts", { role, repoId }),
  listModels: (refresh: boolean, opts?: CallOptions) => call<ModelInfo[]>("list_models", { refresh }, opts),

  // host accounts
  listHostAccounts: () => call<HostAccount[]>("list_host_accounts"),
  saveHostAccount: (input: HostAccountInput) => call<HostAccount>("save_host_account", { input }),
  deleteHostAccount: (id: Id) => call<void>("delete_host_account", { id }),

  // repos
  listRepos: () => call<Repo[]>("list_repos"),
  addRepo: (input: AddRepoInput) => call<Repo>("add_repo", { input }),
  updateRepoSettings: (id: Id, settings: RepoSettings) => call<Repo>("update_repo_settings", { id, settings }),
  updateRepoHostAccount: (id: Id, hostAccountId: Id | null) =>
    call<Repo>("update_repo_host_account", { id, hostAccountId }),
  deleteRepo: (id: Id) => call<void>("delete_repo", { id }),
  listBranches: (repoId: Id) => call<BranchList>("list_branches", { repoId }),

  // runs
  createRun: (input: CreateRunInput) => call<Run>("create_run", { input }),
  listRuns: () => call<Run[]>("list_runs"),
  getRun: (runId: RunId) => call<RunDetail>("get_run", { runId }),
  getStageEvents: (stageId: Id) => call<StageEvent[]>("get_stage_events", { stageId }),
  getStagePartial: (stageId: Id) => call<StagePartial>("get_stage_partial", { stageId }),
  approvePlan: (runId: RunId) => call<void>("approve_plan", { runId }),
  editPlan: (runId: RunId, content: string) => call<PlanVersion>("edit_plan", { runId, content }),
  planFeedback: (runId: RunId, feedback: string) => call<void>("plan_feedback", { runId, feedback }),
  getDiff: (runId: RunId, opts?: CallOptions) => call<FileDiff[]>("get_diff", { runId }, opts),
  approveChanges: (runId: RunId) => call<void>("approve_changes", { runId }),
  rejectChanges: (runId: RunId, input: ChangeFeedbackInput) => call<void>("reject_changes", { runId, input }),
  updatePr: (runId: RunId, title: string, body: string, draft: boolean) =>
    call<Run>("update_pr", { runId, title, body, draft }),
  approvePr: (runId: RunId) => call<void>("approve_pr", { runId }),
  cancelStage: (runId: RunId) => call<void>("cancel_stage", { runId }),
  retryStage: (runId: RunId) => call<void>("retry_stage", { runId }),
  abandonRun: (runId: RunId) => call<void>("abandon_run", { runId }),
  deleteRunWorkspace: (runId: RunId) => call<void>("delete_run_workspace", { runId }),
};

export function onRunUpdated(handler: (run: Run) => void): Promise<UnlistenFn> {
  return listen<Run>(EVENTS.runUpdated, (e) => handler(e.payload));
}

export function onStageEvent(handler: (event: StageEvent) => void): Promise<UnlistenFn> {
  return listen<StageEvent>(EVENTS.stageEvent, (e) => handler(e.payload));
}
