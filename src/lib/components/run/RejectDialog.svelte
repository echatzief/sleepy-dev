<script lang="ts">
  import { api } from "$lib/api";
  import { toast } from "$lib/toast.svelte";
  import type { FeedbackTarget, LineComment, RunId } from "$lib/types";
  import Modal from "../Modal.svelte";

  let {
    runId,
    comments = $bindable(),
    onclose,
  }: { runId: RunId; comments: LineComment[]; onclose: () => void } = $props();

  let summary = $state("");
  let target = $state<FeedbackTarget>("implementer");
  let busy = $state(false);

  const canSend = $derived(!busy && (summary.trim().length > 0 || comments.length > 0));

  async function send() {
    busy = true;
    try {
      await api.rejectChanges(runId, { target, summary: summary.trim(), comments: $state.snapshot(comments) });
      comments = [];
      toast(`Sent back to the ${target}`, "success");
      onclose();
    } finally {
      busy = false;
    }
  }
</script>

<Modal title="Request changes" {onclose} width="640px">
  <label class="field">
    <span class="label">Summary</span>
    <textarea rows="6" bind:value={summary} placeholder="What needs to change overall?"></textarea>
  </label>
  <div class="field">
    <span class="label">Send to</span>
    <label class="row"><input type="radio" bind:group={target} value="implementer" /> Implementer <span class="faint small">— fix the code on top of the current changes, then review again</span></label>
    <label class="row"><input type="radio" bind:group={target} value="planner" /> Planner <span class="faint small">— revise the plan first (you review it again)</span></label>
  </div>
  <div class="field">
    <span class="label">Line comments ({comments.length})</span>
    {#if comments.length === 0}
      <span class="hint">Click a diff line to add a comment.</span>
    {:else}
      <div class="comments">
        {#each comments as c, i (i)}
          <div class="comment">
            <div class="row">
              <span class="mono faint small">{c.file}:{c.line} ({c.side})</span>
              <span class="spacer"></span>
              <button class="link small err-text" onclick={() => (comments = comments.filter((_, j) => j !== i))}>Remove</button>
            </div>
            <div class="pre">{c.body}</div>
          </div>
        {/each}
      </div>
    {/if}
  </div>
  {#snippet footer()}
    <button onclick={onclose}>Cancel</button>
    <button class="primary" onclick={send} disabled={!canSend}>{busy ? "Sending…" : `Send to ${target}`}</button>
  {/snippet}
</Modal>

<style>
  .comments {
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-height: 260px;
    overflow-y: auto;
  }
  .comment {
    border-left: 2px solid var(--warn);
    padding: 2px 10px;
  }
  .pre {
    white-space: pre-wrap;
  }
</style>
