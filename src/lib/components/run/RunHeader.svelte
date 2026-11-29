<script lang="ts">
  import {
    ChevronRight,
    Ellipsis,
    ExternalLink,
    FolderOpen,
    GitBranch,
    MoveRight,
    Square,
    Trash2,
    Archive,
    FolderX,
  } from "@lucide/svelte";
  import { openPath, openUrl } from "@tauri-apps/plugin-opener";
  import { goto } from "$app/navigation";
  import { api } from "$lib/api";
  import { confirmAction } from "$lib/confirm";
  import { absTime, ago, cost, isTerminal, isWorking, tokens, usageTitle } from "$lib/format";
  import { deleteRun as deleteRunFromStore } from "$lib/stores.svelte";
  import { toast } from "$lib/toast.svelte";
  import type { Run } from "$lib/types";
  import Dropdown from "../Dropdown.svelte";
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
  <div class="crumbs">
    <a href="/">Runs</a>
    <ChevronRight size={12} />
    <a href="/repos/{run.repoId}">{run.repoName}</a>
  </div>
  <div class="row top">
    <h1 class="truncate" title={run.title}>{run.title}</h1>
    <StatusBadge status={run.status} />
    <span class="spacer"></span>
    {#if run.prUrl}
      <button onclick={() => run.prUrl && openUrl(run.prUrl)}><ExternalLink size={14} /> Open PR</button>
    {/if}
    {#if isWorking(run.status)}
      <button onclick={() => act(() => api.cancelStage(run.id), "Stage cancelled")} disabled={busy}>
        <Square size={12} /> Cancel stage
      </button>
    {/if}
    {#if run.workspacePath}
      <button class="icon-btn" onclick={openWorkspace} title="Open workspace in Finder"><FolderOpen size={15} /></button>
    {/if}
    <Dropdown align="right">
      {#snippet trigger({ toggle })}
        <button class="icon-btn" onclick={toggle} title="More actions"><Ellipsis size={16} /></button>
      {/snippet}
      {#snippet children({ close })}
        <button class="menu-item" onclick={() => { showPrompt = !showPrompt; close(); }}>
          {showPrompt ? "Hide prompt" : "Show prompt"}
        </button>
        <div class="menu-sep"></div>
        {#if !isTerminal(run.status)}
          <button class="menu-item danger" disabled={busy} onclick={() => { close(); void abandon(); }}>
            <Archive size={14} /> Abandon run
          </button>
        {/if}
        {#if canDeleteWorkspace}
          <button class="menu-item danger" disabled={busy} onclick={() => { close(); void deleteWorkspace(); }}>
            <FolderX size={14} /> Delete workspace
          </button>
        {/if}
        {#if isTerminal(run.status)}
          <button class="menu-item danger" disabled={busy} onclick={() => { close(); void deleteRun(); }}>
            <Trash2 size={14} /> Delete run
          </button>
        {/if}
      {/snippet}
    </Dropdown>
  </div>
  <div class="meta">
    <span class="branch">
      <GitBranch size={13} />
      <span class="mono">{run.baseBranch}</span>
      <MoveRight size={12} class="faint" />
      <span class="mono">{run.branch}</span>
      {#if run.baseSha}<span class="mono faint" title="base commit">@{run.baseSha.slice(0, 8)}</span>{/if}
    </span>
    <span class="sep"></span>
    <span title={usageTitle(run.usage)}>
      {tokens(run.usage.input + run.usage.output)} tokens
      <span class="faint">+{tokens(run.usage.cacheRead + run.usage.cacheWrite)} cache</span>
    </span>
    <span class="sep"></span>
    <span>{cost(run.usage.cost)}</span>
    <span class="sep"></span>
    <span title={absTime(run.createdAt)}>Created {ago(run.createdAt)}</span>
    <span class="sep"></span>
    <button class="link small" onclick={() => (showPrompt = !showPrompt)}>{showPrompt ? "Hide prompt" : "Prompt"}</button>
  </div>
  {#if showPrompt}
    <div class="prompt fade-in">{run.prompt}</div>
  {/if}
</header>

<style>
  .header {
    padding: 16px 20px 14px;
    border-bottom: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    gap: 6px;
    background: var(--bg);
  }
  .crumbs {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: 12px;
    color: var(--text-faint);
  }
  .crumbs a {
    color: var(--text-faint);
  }
  .crumbs a:hover {
    color: var(--text);
    text-decoration: none;
  }
  .top {
    min-width: 0;
    gap: 10px;
  }
  h1 {
    min-width: 0;
    font-size: 20px;
  }
  .meta {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px;
    font-size: 12px;
    color: var(--text-dim);
  }
  .branch {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .branch .mono {
    font-size: 11.5px;
  }
  .sep {
    width: 3px;
    height: 3px;
    border-radius: 50%;
    background: var(--text-faint);
    opacity: 0.6;
  }
  .prompt {
    margin-top: 4px;
    white-space: pre-wrap;
    padding: 10px 14px;
    background: var(--bg-elev);
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    max-height: 200px;
    overflow-y: auto;
  }
</style>
