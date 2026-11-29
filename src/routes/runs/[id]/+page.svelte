<script lang="ts">
  import { Activity, Cpu, FileText, GitPullRequest, History, ScanEye } from "@lucide/svelte";
  import { page } from "$app/state";
  import { api } from "$lib/api";
  import ActionBanner from "$lib/components/run/ActionBanner.svelte";
  import ChangeReview from "$lib/components/run/ChangeReview.svelte";
  import FeedbackHistory from "$lib/components/run/FeedbackHistory.svelte";
  import PipelineStepper from "$lib/components/run/PipelineStepper.svelte";
  import PlanReview from "$lib/components/run/PlanReview.svelte";
  import PrApproval from "$lib/components/run/PrApproval.svelte";
  import RunHeader from "$lib/components/run/RunHeader.svelte";
  import StageLog from "$lib/components/run/StageLog.svelte";
  import { cost, stageDuration, stageLabel, tokens, usageTitle } from "$lib/format";
  import { runs, subscribeRun } from "$lib/stores.svelte";
  import type { Id, Run, RunDetail, RunStatus } from "$lib/types";

  type Tab = "log" | "plan" | "changes" | "pr" | "history";

  const runId = $derived(page.params.id ?? "");
  let detail = $state<RunDetail | null>(null);
  let error = $state<string | null>(null);
  let tab = $state<Tab>("log");
  let pinnedStage = $state<Id | null>(null);
  let planMode = $state<"view" | "edit" | "feedback">("view");
  let prEditing = $state(false);
  let lastStatus: RunStatus | null = null;

  const run = $derived(runs.list.find((r) => r.id === runId) ?? detail?.run ?? null);
  const stages = $derived(detail ? [...detail.stages].sort((a, b) => a.id - b.id) : []);
  const stage = $derived(stages.find((s) => s.id === pinnedStage) ?? stages[stages.length - 1] ?? null);

  function defaultTab(r: Run): Tab {
    switch (r.status) {
      case "awaiting_plan_review":
        return "plan";
      case "awaiting_change_review":
        return "changes";
      case "awaiting_pr_approval":
        return "pr";
      case "completed":
        return r.overrides.stages.pullRequest ? "pr" : "log";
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
        tab = defaultTab(d.run);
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
    planMode = "view";
    prEditing = false;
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
    type T = { id: Tab; label: string; icon: typeof Activity; badge?: string; attention?: boolean };
    if (!detail || !run) return [] as T[];
    const s = run.status;
    const hasImpl = stages.some((x) => x.kind === "implementer");
    const hasPr =
      run.overrides.stages.pullRequest &&
      (!!run.prTitle || ["writing_pr", "awaiting_pr_approval", "pushing", "completed"].includes(s));
    const historyCount = detail.feedback.length + detail.planVersions.filter((p) => p.feedback).length;
    const latestPlan = detail.planVersions.length ? Math.max(...detail.planVersions.map((p) => p.version)) : 0;
    const list: T[] = [
      { id: "log", label: "Activity", icon: Activity },
      { id: "plan", label: "Plan", icon: FileText, badge: latestPlan ? `v${latestPlan}` : undefined, attention: s === "awaiting_plan_review" },
    ];
    if (hasImpl) list.push({ id: "changes", label: "Changes", icon: ScanEye, attention: s === "awaiting_change_review" });
    if (hasPr) list.push({ id: "pr", label: "Pull request", icon: GitPullRequest, attention: s === "awaiting_pr_approval" });
    if (historyCount) list.push({ id: "history", label: "History", icon: History, badge: String(historyCount) });
    return list;
  });

  function selectStage(id: Id) {
    pinnedStage = id === stages[stages.length - 1]?.id ? null : id;
    tab = "log";
  }

  function openPlan(mode: "edit" | "feedback") {
    planMode = mode;
    tab = "plan";
  }

  function editPr() {
    prEditing = true;
    tab = "pr";
  }
</script>

{#if error}
  <div class="page"><div class="empty err-text">{error}</div></div>
{:else if !detail || !run}
  <div class="page"><div class="empty">Loading…</div></div>
{:else}
  <div class="run">
    <RunHeader {run} />
    <PipelineStepper {stages} runStatus={run.status} runStages={run.overrides.stages} selected={tab === "log" ? (stage?.id ?? null) : null} onselect={selectStage} />
    <ActionBanner {run} {prEditing} onplan={openPlan} onpredit={editPr} onshow={(t) => (tab = t)} />
    <div class="tabs">
      {#each tabs as t (t.id)}
        <button class:active={tab === t.id} onclick={() => (tab = t.id)}>
          <t.icon size={14} />
          {t.label}
          {#if t.badge}<span class="tab-badge">{t.badge}</span>{/if}
          {#if t.attention}<span class="attention-dot"></span>{/if}
        </button>
      {/each}
    </div>
    <div class="pane" class:fill={tab === "log"}>
      {#if tab === "log"}
        {#if stage}
          <div class="stage-bar">
            <strong>{stageLabel(stage)}</strong>
            {#if pinnedStage !== null}
              <button class="link small" onclick={() => (pinnedStage = null)}>Follow latest</button>
            {/if}
            <span class="spacer"></span>
            {#if stage.model}
              <span class="meta mono truncate" title={stage.model}>
                <Cpu size={12} />
                {stage.model}{stage.thinking ? ` · ${stage.thinking}` : ""}
              </span>
            {/if}
            {#if stage.usage.input + stage.usage.output > 0}
              <span class="meta" title={usageTitle(stage.usage)}>
                {tokens(stage.usage.input + stage.usage.output)} tok · {cost(stage.usage.cost)}
              </span>
            {/if}
            {#if stage.startedAt}<span class="meta">{stageDuration(stage)}</span>{/if}
          </div>
          {#if stage.error}
            <div class="callout err small stage-error">{stage.error}</div>
          {/if}
          <div class="log-area">
            {#key stage.id}
              <StageLog stageId={stage.id} live={stage.status === "running" || stage.status === "queued"} />
            {/key}
          </div>
        {:else}
          <div class="empty">No stages yet.</div>
        {/if}
      {:else if tab === "plan"}
        <PlanReview {run} versions={detail.planVersions} bind:mode={planMode} />
      {:else if tab === "changes"}
        <ChangeReview detail={{ ...detail, run }} />
      {:else if tab === "pr"}
        <PrApproval {run} bind:editing={prEditing} />
      {:else if tab === "history"}
        <div class="history"><FeedbackHistory feedback={detail.feedback} planVersions={detail.planVersions} /></div>
      {/if}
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
  .tabs {
    flex-shrink: 0;
    margin-top: 10px;
    padding: 0 20px;
  }
  .tabs > button {
    gap: 6px;
  }
  .tab-badge {
    font-size: 11px;
    padding: 0 6px;
    line-height: 16px;
    border-radius: var(--radius-full);
    background: var(--bg-active);
    color: var(--text-dim);
  }
  .attention-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--warn);
    box-shadow: 0 0 0 3px var(--warn-bg);
  }
  .pane {
    flex: 1;
    min-height: 0;
    overflow: auto;
  }
  .pane.fill {
    overflow: hidden;
    display: flex;
    flex-direction: column;
  }
  .stage-bar {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 20px;
    border-bottom: 1px solid var(--border);
    min-width: 0;
  }
  .meta {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 12px;
    color: var(--text-faint);
    min-width: 0;
  }
  .stage-error {
    margin: 10px 20px 0;
    white-space: pre-wrap;
    word-break: break-word;
    max-height: 120px;
    overflow-y: auto;
  }
  .log-area {
    flex: 1;
    min-height: 0;
  }
  .history {
    padding: 20px 24px 40px;
    max-width: 1000px;
  }
</style>
