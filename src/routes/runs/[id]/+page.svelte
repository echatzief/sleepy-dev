<script lang="ts">
  import { page } from "$app/state";
  import { api } from "$lib/api";
  import ChangeReview from "$lib/components/run/ChangeReview.svelte";
  import FeedbackHistory from "$lib/components/run/FeedbackHistory.svelte";
  import PlanReview from "$lib/components/run/PlanReview.svelte";
  import PrApproval from "$lib/components/run/PrApproval.svelte";
  import RunHeader from "$lib/components/run/RunHeader.svelte";
  import StageLog from "$lib/components/run/StageLog.svelte";
  import StageTimeline from "$lib/components/run/StageTimeline.svelte";
  import { STAGE_LABEL } from "$lib/format";
  import { runs, subscribeRun } from "$lib/stores.svelte";
  import type { Id, RunDetail, RunStatus } from "$lib/types";

  type Tab = "log" | "plan" | "changes" | "pr" | "history";

  const runId = $derived(page.params.id ?? "");
  let detail = $state<RunDetail | null>(null);
  let error = $state<string | null>(null);
  let tab = $state<Tab>("log");
  let pinnedStage = $state<Id | null>(null);
  let lastStatus: RunStatus | null = null;

  /** Live run from the global list (updated by `run-updated`), else the loaded detail. */
  const run = $derived(runs.list.find((r) => r.id === runId) ?? detail?.run ?? null);
  const stages = $derived(detail ? [...detail.stages].sort((a, b) => a.id - b.id) : []);
  const stage = $derived(stages.find((s) => s.id === pinnedStage) ?? stages[stages.length - 1] ?? null);

  function defaultTab(status: RunStatus): Tab {
    switch (status) {
      case "awaiting_plan_review":
        return "plan";
      case "awaiting_change_review":
        return "changes";
      case "awaiting_pr_approval":
      case "completed":
        return "pr";
      default:
        return "log";
    }
  }

  async function load(id: string) {
    try {
      const d = await api.getRun(id);
      if (id !== runId) return;
      detail = d;
      error = null;
      if (d.run.status !== lastStatus) {
        lastStatus = d.run.status;
        tab = defaultTab(d.run.status);
        pinnedStage = null;
      }
    } catch (e) {
      if (id === runId) error = (e as Error).message;
    }
  }

  $effect(() => {
    const id = runId;
    detail = null;
    error = null;
    lastStatus = null;
    pinnedStage = null;
    void load(id);
    let timer: ReturnType<typeof setTimeout> | undefined;
    const unsubscribe = subscribeRun((r) => {
      if (r.id !== id) return;
      clearTimeout(timer);
      timer = setTimeout(() => load(id), 150);
    });
    return () => {
      clearTimeout(timer);
      unsubscribe();
    };
  });

  const tabs = $derived.by(() => {
    if (!detail || !run) return [] as { id: Tab; label: string; attention?: boolean }[];
    const s = run.status;
    const hasImpl = stages.some((x) => x.kind === "implementer");
    const hasPr = !!run.prTitle || ["writing_pr", "awaiting_pr_approval", "pushing", "completed"].includes(s);
    const historyCount = detail.feedback.length + detail.planVersions.filter((p) => p.feedback).length;
    const list: { id: Tab; label: string; attention?: boolean }[] = [
      { id: "log", label: stage ? `Log · ${stageName(stage.id)}` : "Log" },
      { id: "plan", label: `Plan${detail.planVersions.length ? ` (v${Math.max(...detail.planVersions.map((p) => p.version))})` : ""}`, attention: s === "awaiting_plan_review" },
    ];
    if (hasImpl) list.push({ id: "changes", label: "Changes", attention: s === "awaiting_change_review" });
    if (hasPr) list.push({ id: "pr", label: "Pull request", attention: s === "awaiting_pr_approval" });
    if (historyCount) list.push({ id: "history", label: `History (${historyCount})` });
    return list;
  });

  function stageName(id: Id): string {
    const s = stages.find((x) => x.id === id);
    if (!s) return "";
    return s.kind === "reviewer" ? `Reviewer ${s.iteration}` : s.iteration > 1 ? `${STAGE_LABEL[s.kind]} #${s.iteration}` : STAGE_LABEL[s.kind];
  }

  function selectStage(id: Id) {
    pinnedStage = id === stages[stages.length - 1]?.id ? null : id;
    tab = "log";
  }
</script>

{#if error}
  <div class="page"><div class="empty err-text">{error}</div></div>
{:else if !detail || !run}
  <div class="page"><div class="empty">Loading…</div></div>
{:else}
  <div class="run">
    <RunHeader {run} />
    <div class="body">
      <aside class="timeline">
        <div class="aside-head faint small">
          Stages
          {#if pinnedStage !== null}
            <button class="link small" onclick={() => (pinnedStage = null)}>follow latest</button>
          {/if}
        </div>
        <StageTimeline {stages} selected={tab === "log" ? (stage?.id ?? null) : null} onselect={selectStage} />
      </aside>
      <section class="content">
        <div class="tabs">
          {#each tabs as t (t.id)}
            <button class:active={tab === t.id} onclick={() => (tab = t.id)}>
              {t.label}
              {#if t.attention}<span class="attention-dot"></span>{/if}
            </button>
          {/each}
        </div>
        <div class="pane" class:fill={tab === "log"}>
          {#if tab === "log"}
            {#if stage}
              {#key stage.id}
                <StageLog stageId={stage.id} live={stage.status === "running" || stage.status === "queued"} />
              {/key}
            {:else}
              <div class="empty">No stages yet.</div>
            {/if}
          {:else if tab === "plan"}
            <PlanReview {run} versions={detail.planVersions} />
          {:else if tab === "changes"}
            <ChangeReview detail={{ ...detail, run }} />
          {:else if tab === "pr"}
            <PrApproval {run} />
          {:else if tab === "history"}
            <div class="history"><FeedbackHistory feedback={detail.feedback} planVersions={detail.planVersions} /></div>
          {/if}
        </div>
      </section>
    </div>
  </div>
{/if}

<style>
  .run {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }
  .body {
    flex: 1;
    min-height: 0;
    display: flex;
  }
  .timeline {
    width: 250px;
    flex-shrink: 0;
    border-right: 1px solid var(--border);
    overflow-y: auto;
    background: var(--bg-elev);
  }
  .aside-head {
    display: flex;
    justify-content: space-between;
    padding: 10px 14px 0;
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }
  .aside-head .link {
    text-transform: none;
    letter-spacing: 0;
  }
  .content {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .tabs {
    flex-shrink: 0;
  }
  .attention-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--warn);
  }
  .pane {
    flex: 1;
    min-height: 0;
    overflow: auto;
  }
  .pane.fill {
    overflow: hidden;
  }
  .history {
    padding: 14px 16px 30px;
    max-width: 1000px;
  }
</style>
