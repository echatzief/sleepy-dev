<script lang="ts">
  import { ago, STAGE_LABEL } from "$lib/format";
  import type { Stage, ValidationResult } from "$lib/types";

  let { validations, stages }: { validations: ValidationResult[]; stages: Stage[] } = $props();

  const groups = $derived.by(() => {
    const m = new Map<number, ValidationResult[]>();
    for (const v of validations) m.set(v.stageId, [...(m.get(v.stageId) ?? []), v]);
    return [...m.entries()]
      .sort((a, b) => b[0] - a[0])
      .map(([stageId, list]) => {
        const s = stages.find((x) => x.id === stageId);
        const label = !s ? `Stage ${stageId}` : s.kind === "reviewer" ? `Reviewer pass ${s.iteration}` : `${STAGE_LABEL[s.kind]} #${s.iteration}`;
        return { stageId, label, list, ok: list.every((v) => v.ok) };
      });
  });
</script>

{#if validations.length === 0}
  <div class="empty">No validation results yet.</div>
{:else}
  <div class="col">
    {#each groups as g (g.stageId)}
      <section class="card">
        <div class="card-head">
          <h3>{g.label}</h3>
          <span class="pill {g.ok ? 'ok' : 'err'}">{g.ok ? "passed" : "failed"}</span>
        </div>
        {#each g.list as v (v.id)}
          <details class="validation" open={!v.ok}>
            <summary>
              <span class="pill {v.ok ? 'ok' : 'err'}">{v.ok ? "ok" : `exit ${v.exitCode}`}</span>
              <span class="mono cmd truncate">{v.command}</span>
              <span class="spacer"></span>
              <span class="pill">{v.source}</span>
              <span class="faint small">{ago(v.createdAt)}</span>
            </summary>
            <pre class="output">{v.output || "(no output)"}</pre>
          </details>
        {/each}
      </section>
    {/each}
  </div>
{/if}

<style>
  .validation {
    border-top: 1px solid var(--border);
  }
  .card-head + .validation {
    border-top: none;
  }
  summary {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 12px;
    min-width: 0;
  }
  .cmd {
    min-width: 0;
  }
  .output {
    margin: 0 12px 10px;
    padding: 8px 10px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    max-height: 400px;
    overflow: auto;
  }
</style>
