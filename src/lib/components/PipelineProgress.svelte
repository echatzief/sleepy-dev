<script lang="ts">
  import { PIPELINE_PHASES, pipelinePhase, STATUS_LABEL } from "$lib/format";
  import type { RunStatus } from "$lib/types";

  let { status }: { status: RunStatus } = $props();
  const phase = $derived(pipelinePhase(status));

  function state(i: number): "done" | "current" | "waiting" | "todo" | "muted" {
    if (!phase) return "muted";
    if (i < phase.index) return "done";
    if (i === phase.index) return phase.waiting ? "waiting" : "current";
    return "todo";
  }
</script>

<span class="progress" title={STATUS_LABEL[status]} aria-label="Pipeline progress">
  {#each PIPELINE_PHASES as name, i (name)}
    <span class="seg {state(i)}" title={name}></span>
  {/each}
</span>

<style>
  .progress {
    display: inline-flex;
    gap: 3px;
    align-items: center;
  }
  .seg {
    width: 14px;
    height: 4px;
    border-radius: 2px;
    background: var(--bg-active);
  }
  .seg.done {
    background: var(--ok);
  }
  .seg.current {
    background: var(--info);
    animation: pulse 1.6s var(--ease) infinite;
  }
  .seg.waiting {
    background: var(--warn);
  }
  .seg.muted {
    background: var(--border);
  }
</style>
