<script lang="ts">
  import { Ban, Check, ChevronDown, Hand, LoaderCircle, X } from "@lucide/svelte";
  import { stageDuration, stageLabel } from "$lib/format";
  import type { Id, RunStages, RunStatus, Stage, StageKind } from "$lib/types";
  import Dropdown from "../Dropdown.svelte";

  let {
    stages,
    runStatus,
    runStages,
    selected,
    onselect,
  }: {
    stages: Stage[];
    runStatus: RunStatus;
    runStages: RunStages;
    selected: Id | null;
    onselect: (id: Id) => void;
  } = $props();

  const STEPS: { kind: StageKind; label: string }[] = [
    { kind: "prepare", label: "Prepare" },
    { kind: "planner", label: "Plan" },
    { kind: "implementer", label: "Implement" },
    { kind: "reviewer", label: "Review" },
    { kind: "pr_writer", label: "Pull request" },
    { kind: "push", label: "Push" },
  ];

  // The step that is blocked on the user, so it reads as "your turn" rather than finished.
  const waiting = $derived<Partial<Record<RunStatus, StageKind>>>({
    awaiting_plan_review: "planner",
    awaiting_change_review: runStages.reviewer ? "reviewer" : "implementer",
    awaiting_pr_approval: "pr_writer",
  });

  // Steps of a stage that the user turned off are hidden, unless they ran anyway.
  const ENABLED: Partial<Record<StageKind, keyof RunStages>> = {
    planner: "planner",
    reviewer: "reviewer",
    pr_writer: "pullRequest",
  };

  type NodeState = "todo" | "queued" | "running" | "succeeded" | "failed" | "cancelled" | "waiting";

  const nodes = $derived(
    STEPS.filter((step) => {
      const key = ENABLED[step.kind];
      return !key || runStages[key] || stages.some((s) => s.kind === step.kind);
    }).map((step) => {
      const list = stages.filter((s) => s.kind === step.kind).sort((a, b) => a.id - b.id);
      const latest = list[list.length - 1];
      let state: NodeState = latest?.status ?? "todo";
      if (list.some((s) => s.status === "running")) state = "running";
      else if (waiting[runStatus] === step.kind && state === "succeeded") state = "waiting";
      return { ...step, list, latest, state, isSelected: list.some((s) => s.id === selected) };
    }),
  );
</script>

{#snippet nodeIcon(state: NodeState)}
  <span class="node {state}">
    {#if state === "succeeded"}<Check size={12} strokeWidth={3} />
    {:else if state === "running"}<LoaderCircle size={13} strokeWidth={2.5} class="spin" />
    {:else if state === "failed"}<X size={12} strokeWidth={3} />
    {:else if state === "cancelled"}<Ban size={11} strokeWidth={2.5} />
    {:else if state === "waiting"}<Hand size={11} strokeWidth={2.5} />
    {/if}
  </span>
{/snippet}

<ol class="stepper">
  {#each nodes as n, i (n.kind)}
    {#if i > 0}
      <li class="line" class:done={n.list.length > 0} aria-hidden="true"></li>
    {/if}
    <li>
      {#if n.list.length > 1}
        <Dropdown>
          {#snippet trigger({ toggle })}
            <button class="step {n.state}" class:selected={n.isSelected} onclick={toggle}>
              {@render nodeIcon(n.state)}
              <span class="label">{n.label}</span>
              <span class="count">×{n.list.length}</span>
              <ChevronDown size={12} />
            </button>
          {/snippet}
          {#snippet children({ close })}
            {#each [...n.list].reverse() as s (s.id)}
              <button
                class="menu-item"
                class:current={s.id === selected}
                onclick={() => {
                  onselect(s.id);
                  close();
                }}
              >
                {@render nodeIcon(s.status)}
                <span>{stageLabel(s)}</span>
                <span class="spacer"></span>
                <span class="faint small">{stageDuration(s)}</span>
              </button>
            {/each}
          {/snippet}
        </Dropdown>
      {:else}
        <button
          class="step {n.state}"
          class:selected={n.isSelected}
          disabled={!n.latest}
          onclick={() => n.latest && onselect(n.latest.id)}
          title={n.latest ? `${stageLabel(n.latest)} · ${n.latest.status}` : "Not started"}
        >
          {@render nodeIcon(n.state)}
          <span class="label">{n.label}</span>
        </button>
      {/if}
    </li>
  {/each}
</ol>

<style>
  .stepper {
    list-style: none;
    margin: 0;
    padding: 10px 20px;
    display: flex;
    align-items: center;
    gap: 6px;
    border-bottom: 1px solid var(--border);
    /* No overflow clipping: iteration dropdowns render below the bar. The connecting lines
       shrink instead, so all steps fit at the app's minimum window width. */
    position: relative;
    z-index: 5;
  }
  .stepper > li:not(.line) {
    flex-shrink: 0;
  }
  .line {
    flex: 1 1 0;
    min-width: 10px;
    height: 2px;
    border-radius: 1px;
    background: var(--border);
  }
  .line.done {
    background: color-mix(in srgb, var(--ok) 45%, var(--border));
  }
  .step {
    height: 30px;
    padding: 0 10px 0 6px;
    gap: 8px;
    border-color: transparent;
    background: transparent;
    box-shadow: none;
    color: var(--text-dim);
    border-radius: var(--radius-full);
  }
  .step:disabled {
    opacity: 1;
    color: var(--text-faint);
  }
  .step:hover:not(:disabled) {
    background: var(--bg-hover);
    color: var(--text);
  }
  .step.selected {
    background: var(--bg-active);
    color: var(--text);
    border-color: var(--border-strong);
  }
  .step.running,
  .step.waiting {
    color: var(--text);
  }
  .label {
    font-weight: 500;
  }
  .count {
    font-size: 11px;
    color: var(--text-faint);
  }
  .node {
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    flex-shrink: 0;
    border: 1.5px dashed var(--border-strong);
    color: var(--text-faint);
  }
  .node.queued {
    border-style: dashed;
    border-color: var(--info);
  }
  .node.running {
    border: none;
    background: var(--info-bg);
    color: var(--info);
    box-shadow: 0 0 0 4px var(--info-bg);
    animation: pulse 1.8s var(--ease) infinite;
  }
  .node.succeeded {
    border: none;
    background: var(--ok);
    color: #fff;
  }
  .node.failed {
    border: none;
    background: var(--err);
    color: #fff;
  }
  .node.cancelled {
    border: none;
    background: var(--bg-active);
    color: var(--text-dim);
  }
  .node.waiting {
    border: none;
    background: var(--warn);
    color: #fff;
    box-shadow: 0 0 0 4px var(--warn-bg);
  }
  :global(.menu-item.current) {
    background: var(--bg-active) !important;
  }
</style>
