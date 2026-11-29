<script lang="ts">
  import { tick } from "svelte";
  import { ArrowDown, CircleAlert, Info, LoaderCircle, TriangleAlert } from "@lucide/svelte";
  import { api } from "$lib/api";
  import { subscribeStageEvents } from "$lib/stores.svelte";
  import { groupTurns, type Block } from "$lib/stagelog";
  import type { Id, StageEvent } from "$lib/types";
  import TurnCard from "./TurnCard.svelte";

  let { stageId, live }: { stageId: Id; live: boolean } = $props();

  let blocks = $state<Block[]>([]);
  let loading = $state(true);
  let follow = $state(true);
  let showSystem = $state(false);
  let version = $state(0);
  let scroller = $state<HTMLDivElement>();
  let nextKey = 0;

  const items = $derived(groupTurns(blocks));
  const lastTurnKey = $derived.by(() => {
    for (let i = items.length - 1; i >= 0; i--) if (items[i].kind === "turn") return items[i].key;
    return null;
  });
  const infoLogs = $derived(blocks.filter((b) => b.t === "log" && b.level !== "warn" && b.level !== "error").length);
  const actionCount = $derived(blocks.filter((b) => b.t === "tool").length);
  const turnCount = $derived(items.filter((i) => i.kind === "turn").length);

  function last<T extends Block["t"]>(t: T): Extract<Block, { t: T }> | undefined {
    const b = blocks[blocks.length - 1];
    return b && b.t === t ? (b as Extract<Block, { t: T }>) : undefined;
  }

  function settleStreaming() {
    for (const b of blocks) {
      if (b.t === "thinking") b.streaming = false;
    }
  }

  function apply(ev: StageEvent) {
    switch (ev.kind) {
      case "text_delta": {
        const b = last("assistant");
        if (b && b.streaming) b.text += ev.delta;
        else {
          settleStreaming();
          blocks.push({ t: "assistant", key: nextKey++, text: ev.delta, streaming: true });
        }
        break;
      }
      case "thinking_delta": {
        const b = last("thinking");
        if (b && b.streaming) {
          b.text += ev.delta;
          b.endTs = ev.ts;
        } else blocks.push({ t: "thinking", key: nextKey++, text: ev.delta, streaming: true, startTs: ev.ts, endTs: ev.ts });
        break;
      }
      case "assistant_text": {
        settleStreaming();
        let target: Block | undefined;
        for (let i = blocks.length - 1; i >= 0; i--) {
          const b = blocks[i];
          if (b.t === "assistant" && b.streaming) {
            target = b;
            break;
          }
        }
        if (target && target.t === "assistant") {
          target.text = ev.text;
          target.streaming = false;
        } else if (ev.text.trim()) {
          blocks.push({ t: "assistant", key: nextKey++, text: ev.text, streaming: false });
        }
        break;
      }
      case "tool_start":
        settleStreaming();
        blocks.push({
          t: "tool",
          key: nextKey++,
          id: ev.toolCallId,
          name: ev.toolName,
          args: ev.args,
          output: null,
          isError: false,
          durationMs: null,
        });
        break;
      case "tool_end": {
        let tool: Block | undefined;
        for (let i = blocks.length - 1; i >= 0; i--) {
          const b = blocks[i];
          if (b.t === "tool" && b.id === ev.toolCallId) {
            tool = b;
            break;
          }
        }
        if (tool && tool.t === "tool") {
          tool.output = ev.output;
          tool.isError = ev.isError;
          tool.durationMs = ev.durationMs;
        } else {
          blocks.push({
            t: "tool",
            key: nextKey++,
            id: ev.toolCallId,
            name: ev.toolName,
            args: null,
            output: ev.output,
            isError: ev.isError,
            durationMs: ev.durationMs,
          });
        }
        break;
      }
      case "log":
        blocks.push({ t: "log", key: nextKey++, level: ev.level, message: ev.message, ts: ev.ts });
        break;
      case "usage":
        blocks.push({ t: "usage", key: nextKey++, usage: ev.usage });
        break;
    }
    version++;
  }

  function applyPartial(thinking: string, text: string) {
    if (thinking)
      blocks.push({ t: "thinking", key: nextKey++, text: thinking, streaming: !text, startTs: null, endTs: null });
    if (text) blocks.push({ t: "assistant", key: nextKey++, text, streaming: true });
    version++;
  }

  // Merge by `seq`: subscribe first, then read the partial and the persisted events. Persisted
  // events up to `partial.seq` plus the partial cover everything up to `partial.seq`; every later
  // event (persisted or delta) is delivered live, so live events at or below the last applied seq
  // are dropped.
  $effect(() => {
    const id = stageId;
    blocks = [];
    loading = true;
    follow = true;
    let lastSeq: number | null = null;
    let cancelled = false;
    const buffered: StageEvent[] = [];
    const applyLive = (ev: StageEvent) => {
      if (lastSeq === null || ev.seq <= lastSeq) return;
      lastSeq = ev.seq;
      apply(ev);
    };
    const unsubscribe = subscribeStageEvents((ev) => {
      if (ev.stageId !== id) return;
      if (lastSeq !== null) applyLive(ev);
      else buffered.push(ev);
    });
    (async () => {
      const partial = await api.getStagePartial(id);
      const events = await api.getStageEvents(id);
      if (cancelled) return;
      for (const ev of events) if (ev.seq <= partial.seq) apply(ev);
      applyPartial(partial.thinking, partial.text);
      lastSeq = partial.seq;
      for (const ev of buffered) applyLive(ev);
      buffered.length = 0;
    })()
      .catch(() => {})
      .finally(() => {
        loading = false;
        if (lastSeq === null && !cancelled) {
          lastSeq = 0;
          for (const ev of buffered) applyLive(ev);
          buffered.length = 0;
        }
      });
    return () => {
      cancelled = true;
      unsubscribe();
    };
  });

  $effect(() => {
    void version;
    if (!follow || !scroller) return;
    const el = scroller;
    void tick().then(() => (el.scrollTop = el.scrollHeight));
  });

  function onscroll() {
    if (!scroller) return;
    follow = scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight < 40;
  }

  function jumpToBottom() {
    follow = true;
    if (scroller) scroller.scrollTop = scroller.scrollHeight;
  }
</script>

<div class="log-wrap">
  <div class="log" bind:this={scroller} {onscroll}>
    {#if !loading && blocks.length > 0}
      <div class="log-toolbar">
        <span class="faint small">
          {turnCount} turn{turnCount === 1 ? "" : "s"} · {actionCount} action{actionCount === 1 ? "" : "s"}
        </span>
        <span class="spacer"></span>
        {#if infoLogs > 0}
          <label class="toggle small">
            <input type="checkbox" bind:checked={showSystem} />
            Show system logs <span class="faint">({infoLogs})</span>
          </label>
        {/if}
      </div>
    {/if}

    {#if loading}
      <div class="placeholder"><LoaderCircle size={15} class="spin" /> Loading activity…</div>
    {:else if blocks.length === 0}
      <div class="placeholder">
        {#if live}<LoaderCircle size={15} class="spin" /> <span class="shimmer">Waiting for the agent…</span>{:else}No activity recorded
          for this stage.{/if}
      </div>
    {/if}

    {#each items as item (item.key)}
      {#if item.kind === "turn"}
        <TurnCard turn={item.turn} live={live && item.key === lastTurnKey} />
      {:else if item.log.level === "error"}
        <div class="callout err small logline fade-in"><CircleAlert size={14} /><span>{item.log.message}</span></div>
      {:else if item.log.level === "warn"}
        <div class="callout warn small logline fade-in"><TriangleAlert size={14} /><span>{item.log.message}</span></div>
      {:else if showSystem}
        <div class="sysline fade-in"><Info size={12} /><span>{item.log.message}</span></div>
      {/if}
    {/each}

    {#if live && !loading && blocks.length > 0}
      <div class="working"><span class="dot working"></span><span class="shimmer">Agent is working…</span></div>
    {/if}
  </div>
  {#if !follow}
    <button class="jump small" onclick={jumpToBottom}><ArrowDown size={13} /> Follow</button>
  {/if}
</div>

<style>
  .log-wrap {
    position: relative;
    height: 100%;
    min-height: 0;
  }
  .log {
    height: 100%;
    overflow-y: auto;
    padding: 0 24px 32px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .log > :global(*) {
    width: 100%;
    max-width: 920px;
    margin-left: auto;
    margin-right: auto;
  }
  .log-toolbar {
    position: sticky;
    top: 0;
    z-index: 2;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 12px 0 8px;
    background: linear-gradient(var(--bg) 75%, transparent);
  }
  .toggle {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--text-dim);
    cursor: pointer;
  }
  .placeholder {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 24px 0;
    color: var(--text-faint);
  }
  .logline {
    white-space: pre-wrap;
    word-break: break-word;
  }
  .sysline {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    padding: 0 4px;
    font-family: var(--mono);
    font-size: 11.5px;
    color: var(--text-faint);
    white-space: pre-wrap;
    word-break: break-word;
  }
  .sysline :global(svg) {
    margin-top: 2px;
  }
  .working {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 2px;
    font-size: 12px;
  }
  .jump {
    position: absolute;
    right: 24px;
    bottom: 18px;
    border-radius: var(--radius-full);
    box-shadow: var(--shadow-md);
  }
</style>
