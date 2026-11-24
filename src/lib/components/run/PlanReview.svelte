<script lang="ts">
  import { api } from "$lib/api";
  import { absTime, ago } from "$lib/format";
  import { toast } from "$lib/toast.svelte";
  import type { Id, PlanVersion, Run } from "$lib/types";
  import Markdown from "../Markdown.svelte";

  let { run, versions }: { run: Run; versions: PlanVersion[] } = $props();

  const sorted = $derived([...versions].sort((a, b) => b.version - a.version));
  let pickedId = $state<Id | null>(null);
  const selected = $derived(sorted.find((v) => v.id === pickedId) ?? sorted[0] ?? null);
  const isLatest = $derived(!!selected && selected.id === sorted[0]?.id);
  const reviewable = $derived(run.status === "awaiting_plan_review");

  let mode = $state<"view" | "edit" | "feedback">("view");
  let editText = $state("");
  let feedbackText = $state("");
  let busy = $state(false);

  // A new version arrived: show it.
  let lastCount = $state(0);
  $effect(() => {
    if (versions.length !== lastCount) {
      lastCount = versions.length;
      pickedId = null;
    }
  });

  function startEdit() {
    editText = selected?.content ?? "";
    mode = "edit";
  }

  async function saveEdit() {
    busy = true;
    try {
      await api.editPlan(run.id, editText);
      toast("Plan saved as a new version", "success");
      mode = "view";
    } finally {
      busy = false;
    }
  }

  async function sendFeedback() {
    busy = true;
    try {
      await api.planFeedback(run.id, feedbackText.trim());
      feedbackText = "";
      mode = "view";
      toast("Planner restarted with your feedback");
    } finally {
      busy = false;
    }
  }

  async function approve() {
    busy = true;
    try {
      await api.approvePlan(run.id);
      toast("Plan approved — implementing", "success");
    } finally {
      busy = false;
    }
  }
</script>

<div class="plan">
  <div class="toolbar">
    {#if sorted.length > 0}
      <select value={selected?.id} onchange={(e) => (pickedId = Number(e.currentTarget.value))} disabled={mode === "edit"}>
        {#each sorted as v, i (v.id)}
          <option value={v.id}>v{v.version} · {v.author}{i === 0 ? " · latest" : ""} · {ago(v.createdAt)}</option>
        {/each}
      </select>
      {#if selected}
        <span class="pill {selected.author === 'user' ? 'purple' : ''}">{selected.author === "user" ? "edited by you" : "planner"}</span>
        <span class="faint small" title={absTime(selected.createdAt)}>{absTime(selected.createdAt)}</span>
      {/if}
    {/if}
    <span class="spacer"></span>
    {#if reviewable && mode === "view"}
      <button onclick={startEdit} disabled={!selected}>Edit</button>
      <button onclick={() => (mode = "feedback")}>Feedback</button>
      <button class="primary" onclick={approve} disabled={busy || !sorted.length}>Approve plan</button>
    {/if}
  </div>

  {#if reviewable && !isLatest && mode === "view"}
    <div class="note small">You are viewing an older version. Approving uses the latest; edit this one to make it the latest.</div>
  {/if}

  {#if selected?.feedback}
    <div class="feedback">
      <div class="faint small">Feedback that produced v{selected.version}</div>
      <div class="pre">{selected.feedback}</div>
    </div>
  {/if}

  {#if mode === "edit"}
    <div class="col">
      <textarea class="code" rows="28" bind:value={editText} spellcheck="false"></textarea>
      <div class="row">
        <button class="primary" onclick={saveEdit} disabled={busy || !editText.trim()}>Save as new version</button>
        <button onclick={() => (mode = "view")}>Cancel</button>
      </div>
    </div>
  {:else}
    {#if mode === "feedback"}
      <div class="col feedback-form">
        <textarea rows="5" bind:value={feedbackText} placeholder="What should the planner change?"></textarea>
        <div class="row">
          <button class="primary" onclick={sendFeedback} disabled={busy || !feedbackText.trim()}>Send to planner</button>
          <button onclick={() => (mode = "view")}>Cancel</button>
        </div>
      </div>
    {/if}
    <div class="doc card">
      {#if selected}
        <Markdown source={selected.content} />
      {:else}
        <div class="faint">{run.status === "planning" ? "The planner is working on the plan…" : "No plan yet."}</div>
      {/if}
    </div>
  {/if}
</div>

<style>
  .plan {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 14px 16px 30px;
    max-width: 1000px;
  }
  .toolbar {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .note {
    padding: 6px 10px;
    border-radius: var(--radius-sm);
    background: var(--warn-bg);
    color: var(--warn);
  }
  .feedback {
    padding: 8px 12px;
    border-left: 2px solid var(--purple);
    background: var(--bg-elev);
  }
  .pre {
    white-space: pre-wrap;
  }
  .feedback-form {
    padding: 10px;
    border: 1px solid var(--accent);
    border-radius: var(--radius);
  }
  .doc {
    padding: 16px 20px;
  }
</style>
