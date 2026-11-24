<script lang="ts">
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { api } from "$lib/api";
  import { toast } from "$lib/toast.svelte";
  import type { Run } from "$lib/types";
  import Markdown from "../Markdown.svelte";

  let { run }: { run: Run } = $props();

  const editable = $derived(run.status === "awaiting_pr_approval");

  // Local edits over the stored PR text; cleared on save.
  let edits = $state<{ title?: string; body?: string; draft?: boolean }>({});
  const title = $derived(edits.title ?? run.prTitle ?? "");
  const body = $derived(edits.body ?? run.prBody ?? "");
  const draft = $derived(edits.draft ?? run.prDraft);
  const dirty = $derived(
    (edits.title !== undefined && edits.title !== (run.prTitle ?? "")) ||
      (edits.body !== undefined && edits.body !== (run.prBody ?? "")) ||
      (edits.draft !== undefined && edits.draft !== run.prDraft),
  );

  let view = $state<"write" | "preview" | "split">("split");
  let busy = $state(false);

  async function save() {
    busy = true;
    try {
      await api.updatePr(run.id, title.trim(), body, draft);
      edits = {};
      toast("Pull request text saved", "success");
    } finally {
      busy = false;
    }
  }

  async function approve() {
    busy = true;
    try {
      if (dirty) {
        await api.updatePr(run.id, title.trim(), body, draft);
        edits = {};
      }
      await api.approvePr(run.id);
      toast("Pushing and opening the pull request…", "success");
    } finally {
      busy = false;
    }
  }
</script>

<div class="pr">
  {#if run.prUrl}
    <div class="row opened">
      <span class="pill done">opened</span>
      <button class="link" onclick={() => run.prUrl && openUrl(run.prUrl)}>{run.prUrl}</button>
    </div>
  {/if}

  {#if !run.prTitle && !run.prBody && !editable}
    <div class="empty">
      {run.status === "writing_pr" ? "The PR writer is drafting the pull request…" : "No pull request text yet."}
    </div>
  {:else if editable}
    <label class="field">
      <span class="label">Title</span>
      <input type="text" value={title} oninput={(e) => (edits.title = e.currentTarget.value)} />
    </label>
    <div class="field grow">
      <div class="row">
        <span class="label">Body</span>
        <span class="spacer"></span>
        <div class="seg">
          <button class:active={view === "write"} onclick={() => (view = "write")}>Write</button>
          <button class:active={view === "split"} onclick={() => (view = "split")}>Split</button>
          <button class:active={view === "preview"} onclick={() => (view = "preview")}>Preview</button>
        </div>
      </div>
      <div class="editor {view}">
        {#if view !== "preview"}
          <textarea class="code" value={body} oninput={(e) => (edits.body = e.currentTarget.value)} spellcheck="false"
          ></textarea>
        {/if}
        {#if view !== "write"}
          <div class="preview card"><Markdown source={body} /></div>
        {/if}
      </div>
    </div>
    <div class="row">
      <label class="row">
        <input type="checkbox" checked={draft} onchange={(e) => (edits.draft = e.currentTarget.checked)} />
        Open as draft
      </label>
      <span class="spacer"></span>
      <button onclick={save} disabled={!dirty || busy}>Save</button>
      <button class="primary" onclick={approve} disabled={busy || !title.trim()}>Approve & open PR</button>
    </div>
  {:else}
    <h2>{run.prTitle}</h2>
    {#if run.prDraft}<span class="pill">draft</span>{/if}
    <div class="preview card"><Markdown source={run.prBody ?? ""} /></div>
  {/if}
</div>

<style>
  .pr {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 14px 16px 30px;
    max-width: 1200px;
  }
  .opened {
    padding: 8px 12px;
    background: var(--ok-bg);
    border-radius: var(--radius-sm);
  }
  .editor {
    display: grid;
    gap: 10px;
    min-height: 420px;
  }
  .editor.split {
    grid-template-columns: 1fr 1fr;
  }
  .editor textarea {
    min-height: 420px;
    height: 100%;
    resize: vertical;
  }
  .preview {
    padding: 14px 18px;
    overflow: auto;
    max-height: 640px;
  }
  .seg {
    display: inline-flex;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-sm);
    overflow: hidden;
  }
  .seg button {
    border: none;
    border-radius: 0;
    padding: 2px 9px;
    font-size: 12px;
    background: var(--bg-elev);
  }
  .seg button.active {
    background: var(--bg-active);
  }
</style>
