<script lang="ts">
  import { untrack } from "svelte";
  import { api } from "$lib/api";
  import { draftComments } from "$lib/stores.svelte";
  import { toast } from "$lib/toast.svelte";
  import type { FileDiff, RunDetail } from "$lib/types";
  import DiffViewer from "./DiffViewer.svelte";
  import FindingsPanel from "./FindingsPanel.svelte";
  import RejectDialog from "./RejectDialog.svelte";
  import ValidationsPanel from "./ValidationsPanel.svelte";

  let { detail }: { detail: RunDetail } = $props();

  const run = $derived(detail.run);
  const reviewable = $derived(run.status === "awaiting_change_review");

  let sub = $state<"diff" | "findings" | "validations">("diff");
  let files = $state<FileDiff[] | null>(null);
  let diffError = $state<string | null>(null);
  let loadingDiff = $state(false);
  let rejecting = $state(false);
  let approving = $state(false);

  const comments = $derived(draftComments[run.id] ?? []);
  function setComments(v: typeof comments) {
    draftComments[run.id] = v;
  }

  async function loadDiff() {
    loadingDiff = true;
    try {
      files = await api.getDiff(run.id, { quiet: true });
      diffError = null;
    } catch (e) {
      diffError = (e as Error).message;
    } finally {
      loadingDiff = false;
    }
  }

  // Reload the diff when the run's code may have changed (primitive key: refetched details
  // with the same status/stages don't reload).
  const diffKey = $derived(`${run.id}|${run.status}|${detail.stages.length}|${run.workspacePath ?? ""}`);
  $effect(() => {
    const hasWorkspace = !diffKey.endsWith("|");
    untrack(() => {
      if (hasWorkspace) void loadDiff();
      else {
        files = null;
        diffError = "The run has no workspace (deleted or not created yet).";
      }
    });
  });

  async function approve() {
    approving = true;
    try {
      await api.approveChanges(run.id);
      toast("Changes approved — writing the PR", "success");
    } finally {
      approving = false;
    }
  }
</script>

<div class="change-review">
  <div class="toolbar">
    <div class="seg">
      <button class:active={sub === "diff"} onclick={() => (sub = "diff")}>Diff{files ? ` (${files.length})` : ""}</button>
      <button class:active={sub === "findings"} onclick={() => (sub = "findings")}>Findings ({detail.findings.length})</button>
      <button class:active={sub === "validations"} onclick={() => (sub = "validations")}>
        Validations ({detail.validations.length})
        {#if detail.validations.some((v) => !v.ok)}<span class="pill err">!</span>{/if}
      </button>
    </div>
    <span class="spacer"></span>
    <button onclick={loadDiff} disabled={loadingDiff || !run.workspacePath}>{loadingDiff ? "Loading…" : "Reload diff"}</button>
    {#if reviewable}
      <button class="danger" onclick={() => (rejecting = true)}>
        Request changes{comments.length ? ` (${comments.length})` : ""}
      </button>
      <button class="primary" onclick={approve} disabled={approving}>Approve changes</button>
    {/if}
  </div>

  {#if sub === "diff"}
    {#if reviewable}
      <div class="hint small faint">Click a line to comment. Comments are sent with “Request changes”.</div>
    {/if}
    {#if diffError}
      <div class="empty">{diffError}</div>
    {:else if !files}
      <div class="empty">Loading diff…</div>
    {:else}
      <DiffViewer {files} bind:comments={() => comments, setComments} editable={reviewable} />
    {/if}
  {:else if sub === "findings"}
    <FindingsPanel findings={detail.findings} />
  {:else}
    <ValidationsPanel validations={detail.validations} stages={detail.stages} />
  {/if}
</div>

{#if rejecting}
  <RejectDialog runId={run.id} bind:comments={() => comments, setComments} onclose={() => (rejecting = false)} />
{/if}

<style>
  .change-review {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 12px 16px 30px;
  }
  .toolbar {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .seg {
    display: inline-flex;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-sm);
    overflow: hidden;
  }
  .seg button {
    border: none;
    border-radius: 0;
    background: var(--bg-elev);
  }
  .seg button + button {
    border-left: 1px solid var(--border-strong);
  }
  .seg button.active {
    background: var(--bg-active);
    color: var(--text);
  }
  .hint {
    margin-top: -4px;
  }
</style>
