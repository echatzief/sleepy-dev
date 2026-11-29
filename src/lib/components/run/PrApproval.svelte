<script lang="ts">
  import { ExternalLink, GitBranch, GitPullRequest, GitPullRequestDraft, LoaderCircle, MoveLeft, Pencil } from "@lucide/svelte";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { api } from "$lib/api";
  import { toast } from "$lib/toast.svelte";
  import type { Run } from "$lib/types";
  import Markdown from "../Markdown.svelte";

  // Shows the PR as it will appear on the host. Approval lives in the run's ActionBanner; the
  // banner opens `editing` here, and stays disabled until edits are saved or discarded.
  let { run, editing = $bindable(false) }: { run: Run; editing?: boolean } = $props();

  const editable = $derived(run.status === "awaiting_pr_approval");

  let title = $state("");
  let body = $state("");
  let draft = $state(false);
  let view = $state<"write" | "preview" | "split">("split");
  let busy = $state(false);

  // Seed the form whenever editing starts (from here or from the banner).
  let seeded = false;
  $effect(() => {
    if (editing && !seeded) {
      title = run.prTitle ?? "";
      body = run.prBody ?? "";
      draft = run.prDraft;
      seeded = true;
    } else if (!editing) seeded = false;
  });

  $effect(() => {
    if (!editable && editing) editing = false;
  });

  async function save() {
    busy = true;
    try {
      await api.updatePr(run.id, title.trim(), body, draft);
      toast("Pull request text saved", "success");
      editing = false;
    } finally {
      busy = false;
    }
  }
</script>

<div class="pr">
  {#if editing}
    <div class="form fade-in">
      <label class="field">
        <span class="label">Title</span>
        <input type="text" bind:value={title} />
      </label>
      <div class="field">
        <div class="row">
          <span class="label">Description</span>
          <span class="spacer"></span>
          <div class="segmented">
            <button class:active={view === "write"} onclick={() => (view = "write")}>Write</button>
            <button class:active={view === "split"} onclick={() => (view = "split")}>Split</button>
            <button class:active={view === "preview"} onclick={() => (view = "preview")}>Preview</button>
          </div>
        </div>
        <div class="editor {view}">
          {#if view !== "preview"}
            <textarea class="code" bind:value={body} spellcheck="false"></textarea>
          {/if}
          {#if view !== "write"}
            <div class="preview card"><Markdown source={body} /></div>
          {/if}
        </div>
      </div>
      <div class="row">
        <label class="row">
          <input type="checkbox" bind:checked={draft} />
          Open as draft
        </label>
        <span class="spacer"></span>
        <button onclick={() => (editing = false)}>Discard</button>
        <button class="primary" onclick={save} disabled={busy || !title.trim()}>Save</button>
      </div>
    </div>
  {:else if !run.prTitle && !run.prBody}
    <div class="empty">
      {#if run.status === "writing_pr"}
        <span class="waiting"><LoaderCircle size={16} class="spin" /> <span class="shimmer">The PR writer is drafting the pull request…</span></span>
      {:else}
        No pull request text yet.
      {/if}
    </div>
  {:else}
    <article class="pr-card card">
      <div class="pr-head">
        <h2>{run.prTitle}</h2>
        <div class="pr-meta">
          {#if run.prUrl}
            <span class="pill done"><GitPullRequest size={12} /> Open</span>
          {:else if run.prDraft}
            <span class="pill"><GitPullRequestDraft size={12} /> Draft</span>
          {:else}
            <span class="pill accent"><GitPullRequest size={12} /> Ready to open</span>
          {/if}
          <span class="dim branches">
            <GitBranch size={13} />
            <span class="mono">{run.baseBranch}</span>
            <MoveLeft size={12} />
            <span class="mono">{run.branch}</span>
          </span>
          <span class="spacer"></span>
          {#if run.prUrl}
            <button class="small" onclick={() => run.prUrl && openUrl(run.prUrl)}><ExternalLink size={13} /> View on host</button>
          {:else if editable}
            <button class="small" onclick={() => (editing = true)}><Pencil size={13} /> Edit</button>
          {/if}
        </div>
      </div>
      <div class="pr-body">
        {#if run.prBody?.trim()}
          <Markdown source={run.prBody} />
        {:else}
          <span class="faint">No description.</span>
        {/if}
      </div>
    </article>
  {/if}
</div>

<style>
  .pr {
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 20px 24px 48px;
    max-width: 960px;
    margin: 0 auto;
  }
  .form {
    display: flex;
    flex-direction: column;
    gap: 14px;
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
  .pr-card {
    overflow: hidden;
  }
  .pr-head {
    padding: 18px 22px 14px;
    border-bottom: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .pr-head h2 {
    font-size: 19px;
    letter-spacing: -0.015em;
  }
  .pr-meta {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }
  .branches {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
  }
  .branches .mono {
    font-size: 11.5px;
    padding: 1px 6px;
    border-radius: 4px;
    background: var(--accent-bg);
    color: var(--accent);
  }
  .pr-body {
    padding: 18px 22px 22px;
    font-size: 14px;
  }
  .waiting {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    color: var(--info);
  }
</style>
