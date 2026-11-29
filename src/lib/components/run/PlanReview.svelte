<script lang="ts">
  import { untrack } from "svelte";
  import { FileText, LoaderCircle, MessageSquare, User } from "@lucide/svelte";
  import { api } from "$lib/api";
  import { absTime, ago } from "$lib/format";
  import { toast } from "$lib/toast.svelte";
  import type { Id, PlanVersion, Run } from "$lib/types";
  import Markdown from "../Markdown.svelte";

  // Decisions (approve) live in the run's ActionBanner; this pane shows the plan and hosts the
  // edit / feedback forms, which the banner opens through the bindable `mode`.
  let {
    run,
    versions,
    mode = $bindable("view"),
  }: { run: Run; versions: PlanVersion[]; mode?: "view" | "edit" | "feedback" } = $props();

  const sorted = $derived([...versions].sort((a, b) => b.version - a.version));
  let pickedId = $state<Id | null>(null);
  const selected = $derived(sorted.find((v) => v.id === pickedId) ?? sorted[0] ?? null);
  const isLatest = $derived(!!selected && selected.id === sorted[0]?.id);
  const reviewable = $derived(run.status === "awaiting_plan_review");

  let editText = $state("");
  let feedbackText = $state("");
  let busy = $state(false);

  let lastCount = $state(0);
  $effect(() => {
    if (versions.length !== lastCount) {
      lastCount = versions.length;
      pickedId = null;
    }
  });

  // Entering edit mode (from here or the banner) starts from the version on screen.
  $effect(() => {
    if (mode === "edit") untrack(() => (editText = selected?.content ?? ""));
  });

  // Forms only make sense while the plan is reviewable.
  $effect(() => {
    if (!reviewable && mode !== "view") mode = "view";
  });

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
</script>

<div class="plan">
  {#if sorted.length > 0}
    <div class="toolbar">
      {#if sorted.length <= 6}
        <div class="segmented">
          {#each [...sorted].reverse() as v (v.id)}
            <button
              class:active={selected?.id === v.id}
              disabled={mode === "edit"}
              onclick={() => (pickedId = v.id)}
              title="{v.author} · {absTime(v.createdAt)}">v{v.version}</button
            >
          {/each}
        </div>
      {:else}
        <select value={selected?.id} onchange={(e) => (pickedId = Number(e.currentTarget.value))} disabled={mode === "edit"}>
          {#each sorted as v, i (v.id)}
            <option value={v.id}>v{v.version} · {v.author}{i === 0 ? " · latest" : ""} · {ago(v.createdAt)}</option>
          {/each}
        </select>
      {/if}
      {#if selected}
        <span class="pill {selected.author === 'user' ? 'purple' : ''}">
          {#if selected.author === "user"}<User size={11} /> Edited by you{:else}<FileText size={11} /> Planner{/if}
        </span>
        <span class="faint small" title={absTime(selected.createdAt)}>{ago(selected.createdAt)}</span>
        {#if isLatest && sorted.length > 1}<span class="pill accent">Latest</span>{/if}
      {/if}
    </div>
  {/if}

  {#if reviewable && !isLatest && mode === "view"}
    <div class="callout warn small">
      You're viewing an older version. Approving uses the latest — edit this one to make it the latest.
    </div>
  {/if}

  {#if selected?.feedback}
    <div class="callout small">
      <MessageSquare size={14} />
      <div>
        <div class="faint">Your feedback that produced v{selected.version}</div>
        <div class="pre">{selected.feedback}</div>
      </div>
    </div>
  {/if}

  {#if mode === "edit"}
    <div class="form card fade-in">
      <div class="form-head">Edit plan <span class="faint">— saved as a new version</span></div>
      <textarea class="code" rows="28" bind:value={editText} spellcheck="false"></textarea>
      <div class="row">
        <span class="spacer"></span>
        <button onclick={() => (mode = "view")}>Cancel</button>
        <button class="primary" onclick={saveEdit} disabled={busy || !editText.trim()}>Save as new version</button>
      </div>
    </div>
  {:else}
    {#if mode === "feedback"}
      <div class="form card fade-in">
        <div class="form-head">Feedback for the planner</div>
        <!-- svelte-ignore a11y_autofocus -->
        <textarea rows="5" bind:value={feedbackText} autofocus placeholder="What should the planner change?"></textarea>
        <div class="row">
          <span class="spacer"></span>
          <button onclick={() => (mode = "view")}>Cancel</button>
          <button class="primary" onclick={sendFeedback} disabled={busy || !feedbackText.trim()}>Send to planner</button>
        </div>
      </div>
    {/if}
    <article class="doc">
      {#if selected}
        <Markdown source={selected.content} />
      {:else if run.status === "planning"}
        <div class="waiting"><LoaderCircle size={16} class="spin" /> <span class="shimmer">The planner is drafting the plan…</span></div>
      {:else}
        <div class="faint">No plan yet.</div>
      {/if}
    </article>
  {/if}
</div>

<style>
  .plan {
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 20px 24px 48px;
    max-width: 808px;
    margin: 0 auto;
  }
  .toolbar {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }
  .pre {
    white-space: pre-wrap;
  }
  .form {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 14px;
    border-color: var(--accent);
    box-shadow: var(--ring);
  }
  .form-head {
    font-weight: 600;
  }
  .doc {
    font-size: 14px;
    padding: 8px 0;
  }
  .waiting {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--info);
    padding: 24px 0;
  }
</style>
