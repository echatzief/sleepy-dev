<script lang="ts">
  import { tick } from "svelte";
  import { api } from "$lib/api";
  import { cost, duration, tokens } from "$lib/format";
  import { subscribeStageEvents } from "$lib/stores.svelte";
  import type { Id, StageEvent, Usage } from "$lib/types";
  import Markdown from "../Markdown.svelte";

  type Block =
    | { t: "assistant"; key: number; text: string; streaming: boolean }
    | { t: "thinking"; key: number; text: string; streaming: boolean }
    | {
        t: "tool";
        key: number;
        id: string;
        name: string;
        args: unknown;
        output: string | null;
        isError: boolean;
        durationMs: number | null;
      }
    | { t: "log"; key: number; level: string; message: string; ts: string }
    | { t: "usage"; key: number; usage: Usage };

  let { stageId, live }: { stageId: Id; live: boolean } = $props();

  let blocks = $state<Block[]>([]);
  let loading = $state(true);
  let follow = $state(true);
  let version = $state(0);
  let scroller = $state<HTMLDivElement>();
  let nextKey = 0;

  function last<T extends Block["t"]>(t: T): Extract<Block, { t: T }> | undefined {
    const b = blocks[blocks.length - 1];
    return b && b.t === t ? (b as Extract<Block, { t: T }>) : undefined;
  }

  /** Thinking ends when anything else arrives. */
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
        if (b && b.streaming) b.text += ev.delta;
        else blocks.push({ t: "thinking", key: nextKey++, text: ev.delta, streaming: true });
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

  /** Seed the in-progress message (streamed before this log was opened). */
  function applyPartial(thinking: string, text: string) {
    if (thinking) blocks.push({ t: "thinking", key: nextKey++, text: thinking, streaming: !text });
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
          // Loading failed: show what streams from now on.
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

  function argPreview(args: unknown): string {
    if (args && typeof args === "object") {
      const a = args as Record<string, unknown>;
      const v = a.command ?? a.path ?? a.file_path ?? a.pattern ?? a.query ?? a.url;
      if (typeof v === "string") return v.split("\n")[0];
      const s = JSON.stringify(args);
      return s.length > 160 ? s.slice(0, 160) + "…" : s;
    }
    return args == null ? "" : String(args);
  }

  function pretty(v: unknown): string {
    if (typeof v === "string") return v;
    try {
      return JSON.stringify(v, null, 2);
    } catch {
      return String(v);
    }
  }
</script>

<div class="log-wrap">
  <div class="log" bind:this={scroller} {onscroll}>
    {#if loading}
      <div class="faint small pad">Loading log…</div>
    {:else if blocks.length === 0}
      <div class="faint small pad">{live ? "Waiting for the agent…" : "No events recorded for this stage."}</div>
    {/if}
    {#each blocks as b (b.key)}
      {#if b.t === "assistant"}
        <div class="assistant">
          {#if b.streaming}
            <div class="streaming">{b.text}<span class="caret"></span></div>
          {:else}
            <Markdown source={b.text} />
          {/if}
        </div>
      {:else if b.t === "thinking"}
        <details class="thinking">
          <summary>{b.streaming ? "Thinking…" : "Thinking"}</summary>
          <pre>{b.text}</pre>
        </details>
      {:else if b.t === "tool"}
        <details class="tool" class:error={b.isError}>
          <summary>
            <span class="tool-name">{b.name}</span>
            <span class="arg mono truncate">{argPreview(b.args)}</span>
            <span class="spacer"></span>
            {#if b.output === null}
              <span class="pill working">running</span>
            {:else if b.isError}
              <span class="pill err">error</span>
            {/if}
            {#if b.durationMs !== null}<span class="faint small">{duration(b.durationMs)}</span>{/if}
          </summary>
          <div class="tool-body">
            {#if b.args != null}
              <div class="section-label">args</div>
              <pre class="box">{pretty(b.args)}</pre>
            {/if}
            {#if b.output !== null}
              <div class="section-label">output</div>
              <pre class="box out">{b.output || "(empty)"}</pre>
            {/if}
          </div>
        </details>
      {:else if b.t === "log"}
        <div class="logline {b.level}">
          <span class="level">{b.level}</span>
          <span class="msg">{b.message}</span>
        </div>
      {:else if b.t === "usage"}
        <div class="logline usage">
          <span class="level">usage</span>
          <span class="msg">
            in {tokens(b.usage.input)} · out {tokens(b.usage.output)} · cache {tokens(b.usage.cacheRead)}/{tokens(
              b.usage.cacheWrite,
            )} · {cost(b.usage.cost)}
          </span>
        </div>
      {/if}
    {/each}
    {#if live && !loading}
      <div class="live faint small"><span class="pulse"></span> live</div>
    {/if}
  </div>
  {#if !follow}
    <button class="jump small" onclick={jumpToBottom}>↓ Follow</button>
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
    padding: 12px 16px 24px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .pad {
    padding: 8px 0;
  }
  .assistant {
    padding: 8px 12px;
    border-left: 2px solid var(--accent);
    background: var(--bg-elev);
    border-radius: 0 var(--radius-sm) var(--radius-sm) 0;
  }
  .streaming {
    white-space: pre-wrap;
    word-break: break-word;
  }
  .caret {
    display: inline-block;
    width: 7px;
    height: 13px;
    margin-left: 2px;
    vertical-align: text-bottom;
    background: var(--accent);
    animation: blink 1s steps(2) infinite;
  }
  @keyframes blink {
    50% {
      opacity: 0;
    }
  }
  .thinking {
    color: var(--text-faint);
    font-size: 12px;
    padding: 2px 4px;
  }
  .thinking pre {
    margin-top: 4px;
    padding: 8px 10px;
    border-left: 2px solid var(--border-strong);
    color: var(--text-dim);
    font-family: var(--font);
    font-size: 12px;
  }
  .tool {
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--bg-elev);
  }
  .tool.error {
    border-color: rgba(239, 107, 107, 0.4);
  }
  .tool summary {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 10px;
    min-width: 0;
    list-style: none;
  }
  .tool summary::-webkit-details-marker {
    display: none;
  }
  .tool summary::before {
    content: "▸";
    color: var(--text-faint);
    font-size: 10px;
  }
  .tool[open] summary::before {
    content: "▾";
  }
  .tool-name {
    font-family: var(--mono);
    font-size: 12px;
    color: var(--purple);
    flex-shrink: 0;
  }
  .arg {
    color: var(--text-dim);
    min-width: 0;
  }
  .tool-body {
    padding: 4px 10px 10px;
    border-top: 1px solid var(--border);
  }
  .section-label {
    font-size: 10px;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--text-faint);
    margin: 6px 0 3px;
  }
  .box {
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    padding: 6px 8px;
    max-height: 360px;
    overflow: auto;
  }
  .logline {
    display: flex;
    gap: 8px;
    font-family: var(--mono);
    font-size: 11.5px;
    color: var(--text-dim);
    padding: 0 4px;
  }
  .logline .level {
    width: 44px;
    flex-shrink: 0;
    color: var(--text-faint);
    text-transform: uppercase;
    font-size: 10px;
    padding-top: 1px;
  }
  .logline .msg {
    white-space: pre-wrap;
    word-break: break-word;
  }
  .logline.warn .level,
  .logline.warn .msg {
    color: var(--warn);
  }
  .logline.error .level,
  .logline.error .msg {
    color: var(--err);
  }
  .logline.usage .level {
    color: var(--ok);
  }
  .live {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 4px;
  }
  .pulse {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--accent);
    animation: blink 1.2s ease-in-out infinite;
  }
  .jump {
    position: absolute;
    right: 18px;
    bottom: 14px;
    box-shadow: 0 4px 14px rgba(0, 0, 0, 0.4);
  }
</style>
