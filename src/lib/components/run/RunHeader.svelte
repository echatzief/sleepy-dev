<script lang="ts">
  import { openPath, openUrl } from "@tauri-apps/plugin-opener";
  import { goto } from "$app/navigation";
  import { api } from "$lib/api";
  import { confirmAction } from "$lib/confirm";
  import { absTime, ago, cost, isTerminal, isWorking, tokens, usageTitle } from "$lib/format";
  import { deleteRun as deleteRunFromStore } from "$lib/stores.svelte";
  import { toast } from "$lib/toast.svelte";
  import type { Run } from "$lib/types";
  import StatusBadge from "../StatusBadge.svelte";

  let { run }: { run: Run } = $props();

  let busy = $state(false);
  let showPrompt = $state(false);

  async function act(fn: () => Promise<unknown>, done?: string): Promise<boolean> {
    busy = true;
    try {
      await fn();
      if (done) toast(done, "success");
      return true;
    } catch {
      // toasted by the api wrapper
      return false;
    } finally {
      busy = false;
    }
  }

  async function abandon() {
    const ok = await confirmAction(
      `Abandon "${run.title}"? Anything running is cancelled. The workspace is kept until you delete it.`,
      "Abandon run",
      true,
    );
    if (ok) await act(() => api.abandonRun(run.id), "Run abandoned");
  }

  async function deleteWorkspace() {
    const ok = await confirmAction("Delete this run's workspace? History, logs and artifacts are kept.", "Delete workspace", true);
    if (ok) await act(() => api.deleteRunWorkspace(run.id), "Workspace deleted");
  }

  async function deleteRun() {
    const ok = await confirmAction(
      `Delete "${run.title}"? Its workspace, logs, plan history, findings and artifacts are permanently removed. Branches and pull requests are not touched.`,
      "Delete run",
      true,
    );
    if (ok && (await act(() => deleteRunFromStore(run.id), "Run deleted"))) await goto("/");
  }

  async function openWorkspace() {
    if (!run.workspacePath) return;
    try {
      await openPath(run.workspacePath);
    } catch (e) {
      toast(`Opening the workspace failed: ${e}`, "error");
    }
  }

  const canDeleteWorkspace = $derived(
    !!run.workspacePath && (run.status === "completed" || run.status === "failed" || run.status === "abandoned"),
  );
</script>

<header class="header">
  <div class="row top">
    <h1 class="truncate" title={run.title}>{run.title}</h1>
    <StatusBadge status={run.status} />
    <span class="spacer"></span>
    {#if run.prUrl}
      <button class="primary small" onclick={() => run.prUrl && openUrl(run.prUrl)}>Open PR ↗</button>
    {/if}
    {#if run.workspacePath}
      <button class="small" onclick={openWorkspace}>Open workspace</button>
    {/if}
    {#if isWorking(run.status)}
      <button class="small" onclick={() => act(() => api.cancelStage(run.id), "Stage cancelled")} disabled={busy}>
        Cancel stage
      </button>
    {/if}
    {#if canDeleteWorkspace}
      <button class="small danger" onclick={deleteWorkspace} disabled={busy}>Delete workspace</button>
    {/if}
    {#if isTerminal(run.status)}
      <button class="small danger" onclick={deleteRun} disabled={busy}>Delete run</button>
    {/if}
    {#if !isTerminal(run.status)}
      <button class="small danger" onclick={abandon} disabled={busy}>Abandon</button>
    {/if}
  </div>
  <div class="meta row wrap">
    <a href="/repos/{run.repoId}">{run.repoName}</a>
    <span class="sep">·</span>
    <span class="mono">{run.baseBranch}</span>
    <span class="faint">→</span>
    <span class="mono">{run.branch}</span>
    {#if run.baseSha}<span class="mono faint" title="base commit">@{run.baseSha.slice(0, 8)}</span>{/if}
    <span class="sep">·</span>
    <span title={usageTitle(run.usage)}>
      {tokens(run.usage.input + run.usage.output)} tokens
      <span class="faint">(+{tokens(run.usage.cacheRead + run.usage.cacheWrite)} cache)</span>
    </span>
    <span class="sep">·</span>
    <span>{cost(run.usage.cost)}</span>
    {#if run.reviewPass > 0}
      <span class="sep">·</span>
      <span>review pass {run.reviewPass}</span>
    {/if}
    <span class="sep">·</span>
    <span title={absTime(run.createdAt)}>created {ago(run.createdAt)}</span>
    <span class="sep">·</span>
    <button class="link small" onclick={() => (showPrompt = !showPrompt)}>{showPrompt ? "Hide prompt" : "Show prompt"}</button>
  </div>
  {#if showPrompt}
    <div class="prompt">{run.prompt}</div>
  {/if}
  {#if run.status === "failed"}
    <div class="failed">
      <div class="col grow">
        <strong>Run failed</strong>
        <div class="pre">{run.error ?? "Unknown error"}</div>
      </div>
      <button class="primary" onclick={() => act(() => api.retryStage(run.id), "Retrying the stage")} disabled={busy}>
        Retry stage
      </button>
    </div>
  {/if}
</header>

<style>
  .header {
    padding: 14px 16px 10px;
    border-bottom: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    gap: 6px;
    background: var(--bg);
  }
  .top {
    min-width: 0;
  }
  h1 {
    min-width: 0;
  }
  .meta {
    gap: 6px;
    font-size: 12px;
    color: var(--text-dim);
  }
  .sep {
    color: var(--text-faint);
  }
  .prompt {
    white-space: pre-wrap;
    padding: 8px 12px;
    background: var(--bg-elev);
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    max-height: 200px;
    overflow-y: auto;
  }
  .failed {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    padding: 10px 12px;
    background: var(--err-bg);
    border: 1px solid rgba(239, 107, 107, 0.35);
    border-radius: var(--radius-sm);
    color: var(--err);
  }
  .failed .pre {
    white-space: pre-wrap;
    word-break: break-word;
    font-family: var(--mono);
    font-size: 12px;
    color: var(--text);
    max-height: 160px;
    overflow-y: auto;
  }
  .grow {
    flex: 1;
    min-width: 0;
    gap: 4px;
  }
</style>
