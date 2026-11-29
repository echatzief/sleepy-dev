<script lang="ts">
  import {
    Check,
    CircleCheck,
    ExternalLink,
    FileText,
    GitPullRequest,
    MessageSquare,
    Pencil,
    RotateCcw,
    ScanEye,
    TriangleAlert,
  } from "@lucide/svelte";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { api } from "$lib/api";
  import { draftComments } from "$lib/stores.svelte";
  import { toast } from "$lib/toast.svelte";
  import type { Run } from "$lib/types";
  import RejectDialog from "./RejectDialog.svelte";

  // The single place where the user acts on a run that is waiting for them. Panes hold the
  // forms (plan edit/feedback, PR edit, diff comments); this banner holds the decisions.
  let {
    run,
    prEditing,
    onplan,
    onpredit,
    onshow,
  }: {
    run: Run;
    prEditing: boolean;
    onplan: (mode: "edit" | "feedback") => void;
    onpredit: () => void;
    onshow: (tab: "plan" | "changes" | "pr") => void;
  } = $props();

  let busy = $state(false);
  let rejecting = $state(false);

  const comments = $derived(draftComments[run.id] ?? []);
  function setComments(v: typeof comments) {
    draftComments[run.id] = v;
  }

  async function act(fn: () => Promise<unknown>, done: string) {
    busy = true;
    try {
      await fn();
      toast(done, "success");
    } catch {
      // toasted by the api wrapper
    } finally {
      busy = false;
    }
  }
</script>

{#if run.status === "awaiting_plan_review"}
  <div class="banner attention fade-in">
    <span class="icon"><FileText size={18} /></span>
    <div class="text">
      <strong>The plan is ready for your review</strong>
      <span class="dim">Approve it to start implementing, edit it yourself, or send feedback to the planner.</span>
    </div>
    <div class="actions">
      <button class="ghost" onclick={() => onshow("plan")}><ScanEye size={14} /> View</button>
      <button onclick={() => onplan("edit")}><Pencil size={14} /> Edit</button>
      <button onclick={() => onplan("feedback")}><MessageSquare size={14} /> Send feedback</button>
      <button class="primary" disabled={busy} onclick={() => act(() => api.approvePlan(run.id), "Plan approved — implementing")}>
        <Check size={14} strokeWidth={2.5} /> Approve plan
      </button>
    </div>
  </div>
{:else if run.status === "awaiting_change_review"}
  <div class="banner attention fade-in">
    <span class="icon"><ScanEye size={18} /></span>
    <div class="text">
      <strong>Changes are ready for your review</strong>
      <span class="dim">Check the diff, findings and validations. Click any diff line to leave a comment for the agent.</span>
    </div>
    <div class="actions">
      <button class="ghost" onclick={() => onshow("changes")}><ScanEye size={14} /> View</button>
      <button class="danger" onclick={() => (rejecting = true)}>
        <MessageSquare size={14} /> Request changes{comments.length ? ` (${comments.length})` : ""}
      </button>
      <button
        class="primary"
        disabled={busy}
        onclick={() => act(() => api.approveChanges(run.id), run.overrides.stages.pullRequest ? "Changes approved — writing the PR" : "Changes approved — pushing the branch")}
      >
        <Check size={14} strokeWidth={2.5} /> {run.overrides.stages.pullRequest ? "Approve changes" : "Approve & push branch"}
      </button>
    </div>
  </div>
{:else if run.status === "awaiting_pr_approval"}
  <div class="banner attention fade-in">
    <span class="icon"><GitPullRequest size={18} /></span>
    <div class="text">
      <strong>The pull request is ready to open</strong>
      <span class="dim">Review the title and description, then push the branch and open it.</span>
    </div>
    <div class="actions">
      <button class="ghost" onclick={() => onshow("pr")}><ScanEye size={14} /> View</button>
      <button onclick={onpredit} disabled={prEditing}><Pencil size={14} /> Edit</button>
      <button
        class="primary"
        disabled={busy || prEditing || !run.prTitle?.trim()}
        title={prEditing ? "Save or discard your edits first" : undefined}
        onclick={() => act(() => api.approvePr(run.id), "Pushing and opening the pull request…")}
      >
        <Check size={14} strokeWidth={2.5} /> Approve &amp; open PR
      </button>
    </div>
  </div>
{:else if run.status === "failed"}
  <div class="banner failed fade-in">
    <span class="icon"><TriangleAlert size={18} /></span>
    <div class="text">
      <strong>The run failed</strong>
      <pre class="error">{run.error ?? "Unknown error"}</pre>
    </div>
    <div class="actions">
      <button class="primary" disabled={busy} onclick={() => act(() => api.retryStage(run.id), "Retrying the stage")}>
        <RotateCcw size={14} /> Retry stage
      </button>
    </div>
  </div>
{:else if run.status === "completed" && run.prUrl}
  <div class="banner done fade-in">
    <span class="icon"><CircleCheck size={18} /></span>
    <div class="text">
      <strong>Pull request opened</strong>
      <span class="dim truncate">{run.prUrl}</span>
    </div>
    <div class="actions">
      <button class="primary" onclick={() => run.prUrl && openUrl(run.prUrl)}><ExternalLink size={14} /> Open PR</button>
    </div>
  </div>
{:else if run.status === "completed" && !run.overrides.stages.pullRequest}
  <div class="banner done fade-in">
    <span class="icon"><CircleCheck size={18} /></span>
    <div class="text">
      <strong>Branch pushed</strong>
      <span class="dim truncate">{run.branch}</span>
    </div>
  </div>
{/if}

{#if rejecting}
  <RejectDialog runId={run.id} bind:comments={() => comments, setComments} onclose={() => (rejecting = false)} />
{/if}

<style>
  .banner {
    display: flex;
    align-items: center;
    gap: 14px;
    margin: 14px 20px 0;
    padding: 12px 14px 12px 16px;
    border-radius: var(--radius);
    border: 1px solid var(--border);
    background: var(--bg-elev);
    box-shadow: var(--shadow-sm);
    position: relative;
    overflow: hidden;
  }
  .banner::before {
    content: "";
    position: absolute;
    inset: 0 auto 0 0;
    width: 3px;
  }
  .attention::before {
    background: var(--warn);
  }
  .failed::before {
    background: var(--err);
  }
  .done::before {
    background: var(--ok);
  }
  .icon {
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    border-radius: 10px;
    flex-shrink: 0;
  }
  .attention .icon {
    background: var(--warn-bg);
    color: var(--warn);
  }
  .failed .icon {
    background: var(--err-bg);
    color: var(--err);
  }
  .done .icon {
    background: var(--ok-bg);
    color: var(--ok);
  }
  .text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .text strong {
    font-weight: 600;
    font-size: 13.5px;
  }
  .actions {
    display: flex;
    gap: 8px;
    flex-shrink: 0;
  }
  .error {
    font-family: var(--mono);
    font-size: 12px;
    color: var(--text-dim);
    max-height: 120px;
    overflow-y: auto;
  }
  .failed {
    align-items: flex-start;
  }
</style>
