<script lang="ts">
  import { untrack } from "svelte";
  import { ChevronRight, CircleCheck, CircleX, MessageSquareText, RefreshCw, ShieldCheck, ShieldAlert } from "@lucide/svelte";
  import { api } from "$lib/api";
  import { draftComments } from "$lib/stores.svelte";
  import type { FileDiff, RunDetail } from "$lib/types";
  import DiffViewer from "./DiffViewer.svelte";
  import FindingsPanel from "./FindingsPanel.svelte";
  import ValidationsPanel from "./ValidationsPanel.svelte";

  // Approve / request changes live in the run's ActionBanner; this pane is for reading the
  // diff, findings and validations and for drafting line comments.
  let { detail }: { detail: RunDetail } = $props();

  const run = $derived(detail.run);
  const reviewable = $derived(run.status === "awaiting_change_review");

  let files = $state<FileDiff[] | null>(null);
  let diffError = $state<string | null>(null);
  let loadingDiff = $state(false);

  const comments = $derived(draftComments[run.id] ?? []);
  function setComments(v: typeof comments) {
    draftComments[run.id] = v;
  }

  const openFindings = $derived(detail.findings.filter((f) => f.status === "open").length);
  const fixedFindings = $derived(detail.findings.filter((f) => f.status === "fixed").length);
  const failedValidations = $derived(detail.validations.filter((v) => !v.ok).length);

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
</script>

<div class="change-review">
  <div class="summaries">
    <details class="summary" class:warn={openFindings > 0}>
      <summary>
        <ChevronRight size={14} class="chev" />
        {#if openFindings > 0}<ShieldAlert size={16} class="tone" />{:else}<ShieldCheck size={16} class="tone" />{/if}
        <strong>Review findings</strong>
        <span class="dim">
          {#if detail.findings.length === 0}
            none
          {:else}
            {detail.findings.length} total{#if fixedFindings} · {fixedFindings} fixed{/if}{#if openFindings} · <span
                class="warn-text">{openFindings} open</span
              >{/if}
          {/if}
        </span>
      </summary>
      <div class="summary-body"><FindingsPanel findings={detail.findings} /></div>
    </details>

    <details class="summary" class:err={failedValidations > 0} open={failedValidations > 0}>
      <summary>
        <ChevronRight size={14} class="chev" />
        {#if failedValidations > 0}<CircleX size={16} class="tone" />{:else}<CircleCheck size={16} class="tone" />{/if}
        <strong>Validations</strong>
        <span class="dim">
          {#if detail.validations.length === 0}
            none yet
          {:else if failedValidations}
            <span class="err-text">{failedValidations} failed</span> of {detail.validations.length}
          {:else}
            all {detail.validations.length} passed
          {/if}
        </span>
      </summary>
      <div class="summary-body"><ValidationsPanel validations={detail.validations} stages={detail.stages} /></div>
    </details>
  </div>

  <div class="diff-head">
    <h3>Diff</h3>
    {#if reviewable}
      <span class="hint small"><MessageSquareText size={13} /> Click a line to comment for the agent</span>
    {/if}
    <span class="spacer"></span>
    <button class="ghost small" onclick={loadDiff} disabled={loadingDiff || !run.workspacePath}>
      <RefreshCw size={13} class={loadingDiff ? "spin" : ""} /> Reload
    </button>
  </div>

  {#if diffError}
    <div class="empty">{diffError}</div>
  {:else if !files}
    <div class="empty">Loading diff…</div>
  {:else}
    <DiffViewer {files} bind:comments={() => comments, setComments} editable={reviewable} />
  {/if}
</div>

<style>
  .change-review {
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 18px 20px 40px;
  }
  .summaries {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 12px;
    align-items: start;
  }
  .summary {
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg-elev);
    box-shadow: var(--shadow-sm);
  }
  .summary[open] {
    grid-column: 1 / -1;
  }
  .summary > summary {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 14px;
    list-style: none;
  }
  .summary > summary::-webkit-details-marker {
    display: none;
  }
  .summary :global(.chev) {
    color: var(--text-faint);
    transition: transform var(--dur-fast) var(--ease);
  }
  .summary[open] :global(.chev) {
    transform: rotate(90deg);
  }
  .summary :global(.tone) {
    color: var(--ok);
  }
  .summary.warn :global(.tone) {
    color: var(--warn);
  }
  .summary.err {
    border-color: var(--err-border);
  }
  .summary.err :global(.tone) {
    color: var(--err);
  }
  .warn-text {
    color: var(--warn);
  }
  .summary-body {
    padding: 0 14px 14px;
  }
  .diff-head {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-top: 4px;
  }
  .hint {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    color: var(--text-faint);
  }
</style>
