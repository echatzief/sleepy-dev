<script lang="ts">
  import type { Snippet } from "svelte";

  // Linear-style settings row: label + hint on the left, control on the right.
  // `stacked` puts the control under the label, for wide editors (lists, tables).
  let {
    label,
    hint,
    stacked = false,
    children,
  }: { label: string; hint?: string | Snippet; stacked?: boolean; children: Snippet } = $props();
</script>

<div class="setting-row" class:stacked>
  <div class="text">
    <div class="label">{label}</div>
    {#if typeof hint === "string"}
      <div class="hint">{hint}</div>
    {:else if hint}
      <div class="hint">{@render hint()}</div>
    {/if}
  </div>
  <div class="control">{@render children()}</div>
</div>

<style>
  .setting-row {
    display: flex;
    align-items: center;
    gap: 24px;
    padding: 14px 18px;
    border-bottom: 1px solid var(--border);
  }
  .setting-row:last-child {
    border-bottom: none;
  }
  .setting-row.stacked {
    flex-direction: column;
    align-items: stretch;
    gap: 12px;
  }
  .text {
    flex: 1;
    min-width: 0;
  }
  .label {
    font-weight: 500;
  }
  .hint {
    margin-top: 2px;
    font-size: 12px;
    color: var(--text-faint);
  }
  .control {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .setting-row:not(.stacked) .control :global(input:not([type="checkbox"]):not([type="radio"])),
  .setting-row:not(.stacked) .control :global(select) {
    width: 240px;
  }
  .stacked .control {
    display: block;
  }
</style>
