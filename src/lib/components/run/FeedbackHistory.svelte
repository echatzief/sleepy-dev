<script lang="ts">
  import { absTime, ago } from "$lib/format";
  import type { ChangeFeedback, PlanVersion } from "$lib/types";

  let { feedback, planVersions }: { feedback: ChangeFeedback[]; planVersions: PlanVersion[] } = $props();

  type Item =
    | { kind: "change"; at: string; fb: ChangeFeedback }
    | { kind: "plan"; at: string; plan: PlanVersion };

  const items = $derived.by(() => {
    const list: Item[] = [
      ...feedback.map((fb) => ({ kind: "change" as const, at: fb.createdAt, fb })),
      ...planVersions.filter((p) => p.feedback).map((plan) => ({ kind: "plan" as const, at: plan.createdAt, plan })),
    ];
    return list.sort((a, b) => b.at.localeCompare(a.at));
  });
</script>

{#if items.length === 0}
  <div class="empty">No feedback rounds yet.</div>
{:else}
  <div class="col">
    {#each items as item (item.kind === "change" ? `c${item.fb.id}` : `p${item.plan.id}`)}
      <section class="card">
        <div class="card-head">
          {#if item.kind === "change"}
            <h3>Change review · round {item.fb.round}</h3>
            <span class="pill attention">rejected → {item.fb.target}</span>
          {:else}
            <h3>Plan feedback → v{item.plan.version}</h3>
            <span class="pill purple">planner</span>
          {/if}
          <span class="spacer"></span>
          <span class="faint small" title={absTime(item.at)}>{ago(item.at)}</span>
        </div>
        <div class="card-body col">
          {#if item.kind === "change"}
            {#if item.fb.summary}<div class="pre">{item.fb.summary}</div>{/if}
            {#if item.fb.comments.length}
              <div class="comments">
                {#each item.fb.comments as c, i (i)}
                  <div class="comment">
                    <div class="mono faint small">{c.file}:{c.line} ({c.side})</div>
                    <div class="pre">{c.body}</div>
                  </div>
                {/each}
              </div>
            {/if}
          {:else}
            <div class="pre">{item.plan.feedback}</div>
          {/if}
        </div>
      </section>
    {/each}
  </div>
{/if}

<style>
  .pre {
    white-space: pre-wrap;
    word-break: break-word;
  }
  .comments {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .comment {
    border-left: 2px solid var(--warn);
    padding: 2px 10px;
  }
</style>
