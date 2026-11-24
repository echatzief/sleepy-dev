<script lang="ts">
  import { cost, STAGE_LABEL, stageDuration, tokens, usageTitle } from "$lib/format";
  import type { Id, Stage } from "$lib/types";

  let {
    stages,
    selected,
    onselect,
  }: { stages: Stage[]; selected: Id | null; onselect: (id: Id) => void } = $props();

  function label(s: Stage): string {
    if (s.kind === "reviewer") return `Reviewer pass ${s.iteration}`;
    return s.iteration > 1 ? `${STAGE_LABEL[s.kind]} #${s.iteration}` : STAGE_LABEL[s.kind];
  }

  const ICON: Record<Stage["status"], string> = {
    queued: "○",
    running: "◐",
    succeeded: "✓",
    failed: "✕",
    cancelled: "⊘",
  };
</script>

<ol class="timeline">
  {#each stages as s (s.id)}
    <li>
      <button class="stage {s.status}" class:selected={selected === s.id} onclick={() => onselect(s.id)}>
        <span class="icon">{ICON[s.status]}</span>
        <span class="main">
          <span class="row top">
            <span class="name">{label(s)}</span>
            <span class="spacer"></span>
            <span class="faint small">{stageDuration(s)}</span>
          </span>
          {#if s.model}
            <span class="meta mono truncate" title={s.model}>{s.model}{s.thinking ? ` · ${s.thinking}` : ""}</span>
          {/if}
          {#if s.usage.input + s.usage.output > 0}
            <span class="meta" title={usageTitle(s.usage)}>
              {tokens(s.usage.input + s.usage.output)} tok · {cost(s.usage.cost)}
            </span>
          {/if}
          {#if s.status === "queued"}
            <span class="meta">waiting for a container slot…</span>
          {/if}
          {#if s.error}
            <span class="error" title={s.error}>{s.error}</span>
          {/if}
        </span>
      </button>
    </li>
  {:else}
    <li class="faint small none">No stages yet.</li>
  {/each}
</ol>

<style>
  .timeline {
    list-style: none;
    margin: 0;
    padding: 8px;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .stage {
    width: 100%;
    align-items: flex-start;
    text-align: left;
    background: none;
    border-color: transparent;
    padding: 6px 8px;
    white-space: normal;
  }
  .stage.selected {
    background: var(--bg-active);
    border-color: var(--border-strong);
  }
  .icon {
    width: 14px;
    flex-shrink: 0;
    text-align: center;
    color: var(--text-faint);
  }
  .running .icon {
    color: var(--accent);
    animation: spin 1.2s linear infinite;
  }
  .succeeded .icon {
    color: var(--ok);
  }
  .failed .icon {
    color: var(--err);
  }
  .cancelled .icon {
    color: var(--warn);
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  .main {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
    flex: 1;
  }
  .top {
    gap: 6px;
  }
  .name {
    font-weight: 500;
  }
  .meta {
    font-size: 11px;
    color: var(--text-faint);
  }
  .error {
    font-size: 11px;
    color: var(--err);
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
    word-break: break-word;
  }
  .none {
    padding: 8px;
  }
</style>
