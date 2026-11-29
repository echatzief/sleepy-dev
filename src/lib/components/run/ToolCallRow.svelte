<script lang="ts">
  import {
    ChevronRight,
    FileCode,
    FilePen,
    FilePlus,
    FolderSearch,
    FolderTree,
    LoaderCircle,
    Search,
    SquareTerminal,
    Wrench,
  } from "@lucide/svelte";
  import { duration } from "$lib/format";
  import type { ToolBlock } from "$lib/stagelog";
  import {
    clip,
    displayPath,
    editPairs,
    editStats,
    prettyJson,
    replacementDiff,
    toolKind,
    toolPath,
    toolSummary,
    type ToolKind,
  } from "$lib/toolview";

  let { tool }: { tool: ToolBlock } = $props();

  const MAX_LINES = 20;
  const ICON: Record<ToolKind, typeof Wrench> = {
    read: FileCode,
    edit: FilePen,
    write: FilePlus,
    bash: SquareTerminal,
    grep: Search,
    find: FolderSearch,
    ls: FolderTree,
    other: Wrench,
  };

  const kind = $derived(toolKind(tool.name));
  const summary = $derived(toolSummary(tool));
  const stats = $derived(kind === "edit" ? editStats(tool.args) : null);
  const running = $derived(tool.output === null);
  const Icon = $derived(ICON[kind]);

  let showAll = $state(false);

  function args(): Record<string, unknown> {
    return tool.args && typeof tool.args === "object" ? (tool.args as Record<string, unknown>) : {};
  }
</script>

{#snippet clipped(text: string, from: "head" | "tail", cls: string)}
  {@const c = showAll ? { text, hidden: 0 } : clip(text, MAX_LINES, from)}
  {#if from === "tail" && c.hidden > 0}
    <button class="more" onclick={() => (showAll = true)}>Show {c.hidden} earlier line{c.hidden === 1 ? "" : "s"}</button>
  {/if}
  <pre class={cls}>{c.text}</pre>
  {#if from === "head" && c.hidden > 0}
    <button class="more" onclick={() => (showAll = true)}>Show {c.hidden} more line{c.hidden === 1 ? "" : "s"}</button>
  {/if}
{/snippet}

<details class="tool {kind}" class:error={tool.isError} open={tool.isError}>
  <summary>
    <ChevronRight size={13} class="chev" />
    <span class="icon"><Icon size={14} /></span>
    <span class="verb">{summary.verb}</span>
    <span class="subject truncate" class:mono={kind !== "other"} title={summary.subject}>{summary.subject}</span>
    {#if summary.detail}<span class="detail">{summary.detail}</span>{/if}
    {#if stats}
      <span class="stats"><span class="ok-text">+{stats.add}</span> <span class="err-text">−{stats.del}</span></span>
    {/if}
    <span class="spacer"></span>
    {#if running}
      <LoaderCircle size={13} class="spin running" />
    {:else if tool.isError}
      <span class="pill err">failed</span>
    {/if}
    {#if tool.durationMs !== null}<span class="dur">{duration(tool.durationMs)}</span>{/if}
  </summary>

  <div class="body">
    {#if kind === "edit"}
      {#each editPairs(tool.args) as e, i (i)}
        {@const d = replacementDiff(e.oldText, e.newText)}
        <div class="diff">
          {#each d.rows as r, j (j)}
            <div class="dl {r.kind}"><span class="sign">{r.kind === "add" ? "+" : r.kind === "del" ? "−" : ""}</span>{r.text}</div>
          {/each}
        </div>
      {/each}
      {#if tool.isError && tool.output}<pre class="box err-out">{tool.output}</pre>{/if}
    {:else if kind === "write"}
      <div class="file-head mono">{displayPath(toolPath(tool))}</div>
      {@render clipped(String(args().content ?? ""), "head", "box file")}
      {#if tool.isError && tool.output}<pre class="box err-out">{tool.output}</pre>{/if}
    {:else if kind === "bash"}
      <div class="terminal">
        <pre class="cmd"><span class="prompt">$</span> {String(args().command ?? "")}</pre>
        {#if tool.output !== null}
          {@render clipped(tool.output || "(no output)", "tail", tool.isError ? "out err-out" : "out")}
          <div class="exit" class:bad={tool.isError}>{tool.isError ? "✕ failed" : "✓ exit 0"}</div>
        {/if}
      </div>
    {:else if kind === "other"}
      {#if tool.args != null}
        <div class="label">Arguments</div>
        <pre class="box">{prettyJson(tool.args)}</pre>
      {/if}
      {#if tool.output !== null}
        <div class="label">Output</div>
        {@render clipped(tool.output || "(empty)", "head", tool.isError ? "box err-out" : "box")}
      {/if}
    {:else if tool.output !== null}
      {@render clipped(tool.output || "(empty)", "head", tool.isError ? "box err-out" : "box")}
    {/if}
  </div>
</details>

<style>
  .tool > summary {
    display: flex;
    align-items: center;
    gap: 7px;
    height: 30px;
    padding: 0 8px;
    border-radius: var(--radius-sm);
    min-width: 0;
    list-style: none;
    transition: background-color var(--dur-fast) var(--ease);
  }
  .tool > summary::-webkit-details-marker {
    display: none;
  }
  .tool > summary:hover {
    background: var(--bg-hover);
  }
  .tool :global(.chev) {
    color: var(--text-faint);
    transition: transform var(--dur-fast) var(--ease);
    flex-shrink: 0;
  }
  .tool[open] > summary :global(.chev) {
    transform: rotate(90deg);
  }
  .icon {
    display: inline-flex;
    color: var(--text-faint);
  }
  .edit .icon,
  .write .icon {
    color: var(--accent);
  }
  .bash .icon {
    color: var(--purple);
  }
  .error .icon {
    color: var(--err);
  }
  .verb {
    color: var(--text-dim);
    flex-shrink: 0;
  }
  .subject {
    min-width: 0;
    color: var(--text);
    font-size: 12px;
  }
  .detail,
  .dur {
    font-size: 11.5px;
    color: var(--text-faint);
    flex-shrink: 0;
  }
  .stats {
    font-family: var(--mono);
    font-size: 11px;
    flex-shrink: 0;
  }
  .tool :global(.running) {
    color: var(--info);
  }
  .body {
    margin: 4px 0 8px 28px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }
  .label {
    font-size: 11px;
    color: var(--text-faint);
    font-weight: 500;
  }
  .box {
    background: var(--bg-sunken);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    padding: 8px 10px;
    max-height: 480px;
    overflow: auto;
    font-size: 11.5px;
    line-height: 1.5;
  }
  .err-out {
    color: var(--err);
    border-color: var(--err-border);
  }
  .more {
    align-self: flex-start;
    height: 22px;
    padding: 0 8px;
    font-size: 11.5px;
    font-weight: 400;
    color: var(--accent);
    background: transparent;
    border-color: transparent;
    box-shadow: none;
  }
  .more:hover:not(:disabled) {
    background: var(--accent-bg);
  }
  .file-head {
    font-size: 11.5px;
    color: var(--text-dim);
  }
  .diff {
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    overflow: auto;
    max-height: 480px;
    font-family: var(--mono);
    font-size: 11.5px;
    line-height: 1.55;
    background: var(--bg-sunken);
  }
  .dl {
    white-space: pre-wrap;
    word-break: break-all;
    padding: 0 10px 0 0;
  }
  .sign {
    display: inline-block;
    width: 22px;
    text-align: center;
    color: var(--text-faint);
    user-select: none;
  }
  .dl.add {
    background: var(--add-bg);
  }
  .dl.add .sign {
    color: var(--ok);
  }
  .dl.del {
    background: var(--del-bg);
  }
  .dl.del .sign {
    color: var(--err);
  }
  .dl.gap {
    color: var(--text-faint);
    font-family: var(--font);
    font-size: 11px;
    padding: 2px 10px 2px 22px;
    background: var(--bg-elev-2);
  }
  .terminal {
    border-radius: var(--radius-sm);
    background: #14151a;
    color: #d6d7de;
    border: 1px solid #23242c;
    overflow: hidden;
    display: flex;
    flex-direction: column;
  }
  .terminal pre {
    font-size: 11.5px;
    line-height: 1.5;
    padding: 8px 12px;
  }
  .terminal .cmd {
    color: #f0f0f5;
    border-bottom: 1px solid #23242c;
  }
  .terminal .prompt {
    color: #8b93f5;
    user-select: none;
  }
  .terminal :global(.out) {
    max-height: 420px;
    overflow: auto;
    color: #b9bac4;
  }
  .terminal :global(.err-out) {
    color: #f59aa0;
  }
  .terminal .more {
    color: #8b93f5;
    margin: 4px 8px 0;
  }
  .terminal .exit {
    align-self: flex-end;
    font-size: 11px;
    padding: 2px 12px 6px;
    color: #4cc38a;
    font-family: var(--mono);
  }
  .terminal .exit.bad {
    color: #f07178;
  }
</style>
