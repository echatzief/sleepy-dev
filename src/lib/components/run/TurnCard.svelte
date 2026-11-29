<script lang="ts">
  import { Brain, ChevronRight, LoaderCircle } from "@lucide/svelte";
  import { cost, duration, tokens, usageTitle } from "$lib/format";
  import { thinkingMs, type ThinkingBlock, type Turn } from "$lib/stagelog";
  import { editStats, groupSummary, toolKind } from "$lib/toolview";
  import Markdown from "../Markdown.svelte";
  import ToolCallRow from "./ToolCallRow.svelte";

  // One agent turn: what it thought, what it said, and a collapsible summary of what it did.
  // The actions group stays open while the turn is live and collapses once it's done, unless
  // the user toggled it.
  let { turn, live }: { turn: Turn; live: boolean } = $props();

  let userOpen = $state<boolean | null>(null);
  const actionsOpen = $derived(userOpen ?? live);

  const running = $derived(turn.tools.filter((t) => t.output === null).length);
  const failed = $derived(turn.tools.filter((t) => t.isError).length);
  const totalMs = $derived(turn.tools.reduce((n, t) => n + (t.durationMs ?? 0), 0));
  const changes = $derived.by(() => {
    let add = 0;
    let del = 0;
    for (const t of turn.tools) {
      if (toolKind(t.name) !== "edit") continue;
      const s = editStats(t.args);
      add += s.add;
      del += s.del;
    }
    return { add, del };
  });

  // Only record user toggles; programmatic open/close (live → done) also fires `toggle`.
  function onToggle(e: Event) {
    const open = (e.currentTarget as HTMLDetailsElement).open;
    if (open !== actionsOpen) userOpen = open;
  }
</script>

{#snippet thinking(b: ThinkingBlock)}
  {@const ms = thinkingMs(b)}
  <details class="thinking">
    <summary>
      <Brain size={13} />
      {#if b.streaming}
        <span class="shimmer">Thinking…</span>
      {:else}
        <span>Thought{ms !== null ? ` for ${duration(ms)}` : ""}</span>
      {/if}
      <ChevronRight size={12} class="chev" />
    </summary>
    <div class="thinking-body">{b.text}</div>
  </details>
{/snippet}

<article class="turn fade-in" class:live>
  {#each turn.intro as b (b.key)}
    {#if b.t === "thinking"}
      {@render thinking(b)}
    {:else if b.streaming}
      <div class="text streaming">{b.text}<span class="caret"></span></div>
    {:else}
      <div class="text"><Markdown source={b.text} /></div>
    {/if}
  {/each}

  {#if turn.actions.length > 0}
    <details class="actions" open={actionsOpen} ontoggle={onToggle}>
      <summary>
        <ChevronRight size={13} class="chev" />
        {#if running > 0}
          <LoaderCircle size={13} class="spin working" />
        {/if}
        <span class="what">{groupSummary(turn.tools)}</span>
        {#if changes.add || changes.del}
          <span class="mono changes"><span class="ok-text">+{changes.add}</span> <span class="err-text">−{changes.del}</span></span>
        {/if}
        {#if failed}<span class="pill err">{failed} failed</span>{/if}
        <span class="spacer"></span>
        <span class="faint small">
          {turn.tools.length} action{turn.tools.length === 1 ? "" : "s"}{totalMs ? ` · ${duration(totalMs)}` : ""}
        </span>
      </summary>
      <div class="action-list">
        {#each turn.actions as a (a.key)}
          {#if a.t === "tool"}
            <ToolCallRow tool={a} />
          {:else}
            <div class="inline-thinking">{@render thinking(a)}</div>
          {/if}
        {/each}
      </div>
    </details>
  {/if}

  {#if turn.usage}
    <footer class="usage" title={usageTitle(turn.usage)}>
      {tokens(turn.usage.input + turn.usage.output)} tok · {cost(turn.usage.cost)}
    </footer>
  {/if}
</article>

<style>
  .turn {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 14px 16px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg-elev);
  }
  .turn.live {
    border-color: var(--border-strong);
  }
  .text {
    font-size: 13.5px;
    line-height: 1.65;
  }
  .streaming {
    white-space: pre-wrap;
    word-break: break-word;
  }
  .caret {
    display: inline-block;
    width: 7px;
    height: 14px;
    margin-left: 2px;
    vertical-align: text-bottom;
    border-radius: 1px;
    background: var(--accent);
    animation: pulse 1s steps(2) infinite;
  }

  /* thinking: a quiet, collapsed line */
  .thinking > summary {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--text-faint);
    list-style: none;
  }
  .thinking > summary::-webkit-details-marker {
    display: none;
  }
  .thinking > summary:hover {
    color: var(--text-dim);
  }
  .turn :global(.chev) {
    transition: transform var(--dur-fast) var(--ease);
    flex-shrink: 0;
  }
  .thinking[open] > summary :global(.chev),
  .actions[open] > summary :global(.chev) {
    transform: rotate(90deg);
  }
  .thinking-body {
    margin: 6px 0 2px 6px;
    padding: 2px 0 2px 12px;
    border-left: 2px solid var(--border-strong);
    color: var(--text-dim);
    font-size: 12.5px;
    white-space: pre-wrap;
    word-break: break-word;
    max-height: 320px;
    overflow-y: auto;
  }
  .inline-thinking {
    padding: 4px 8px;
  }

  /* actions: summary box like "Changed 2 files +22 −10" */
  .actions {
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--bg-elev-2);
  }
  .actions > summary {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 36px;
    padding: 0 12px;
    list-style: none;
    min-width: 0;
  }
  .actions > summary::-webkit-details-marker {
    display: none;
  }
  .actions > summary :global(.chev) {
    color: var(--text-faint);
  }
  .actions :global(.working) {
    color: var(--info);
  }
  .what {
    font-weight: 500;
    min-width: 0;
  }
  .changes {
    font-size: 11.5px;
  }
  .action-list {
    display: flex;
    flex-direction: column;
    padding: 2px 4px 6px;
    border-top: 1px solid var(--border);
  }
  .usage {
    font-size: 11px;
    color: var(--text-faint);
    align-self: flex-end;
  }
</style>
