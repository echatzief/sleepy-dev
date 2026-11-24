<script lang="ts">
  import { api } from "$lib/api";
  import { ago, absTime, ROLE_LABEL } from "$lib/format";
  import { confirmAction } from "$lib/confirm";
  import { toast } from "$lib/toast.svelte";
  import { ROLES, type Id, type PromptScope, type PromptVersion, type Role } from "$lib/types";

  let { scope, repoId = null }: { scope: PromptScope; repoId?: Id | null } = $props();

  let role = $state<Role>("planner");
  let versions = $state<PromptVersion[]>([]);
  let draft = $state("");
  let baseline = $state("");
  let viewing = $state<PromptVersion | null>(null);
  let loading = $state(false);
  let saving = $state(false);

  const active = $derived(versions[0] ?? null);
  const dirty = $derived(draft !== baseline);

  async function load(r: Role) {
    loading = true;
    viewing = null;
    try {
      versions = await api.listPromptVersions(r, scope, repoId);
      const content = versions[0]?.content ?? (scope === "global" ? await api.defaultPrompt(r) : "");
      draft = content;
      baseline = content;
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    void load(role);
  });

  async function pickRole(r: Role) {
    if (r === role) return;
    if (dirty && !(await confirmAction("Discard unsaved prompt changes?"))) return;
    role = r;
  }

  async function save(content: string) {
    saving = true;
    try {
      await api.savePrompt(role, scope, repoId, content);
      toast(`${ROLE_LABEL[role]} prompt saved`, "success");
      await load(role);
    } finally {
      saving = false;
    }
  }

  async function loadBuiltIn() {
    draft = await api.defaultPrompt(role);
    viewing = null;
    toast("Built-in prompt loaded into the editor; save to apply it.");
  }

  async function copyGlobal() {
    const global = await api.listPromptVersions(role, "global", null);
    draft = global[0]?.content ?? (await api.defaultPrompt(role));
    viewing = null;
  }

  async function inheritGlobal() {
    if (repoId === null) return;
    const n = versions.length;
    const msg = `Delete all ${n} repo version${n === 1 ? "" : "s"} of the ${ROLE_LABEL[role].toLowerCase()} prompt? This repo will use the global prompt again.`;
    if (!(await confirmAction(msg, "Inherit global prompt", true))) return;
    saving = true;
    try {
      await api.deleteRepoPrompts(role, repoId);
      toast(`${ROLE_LABEL[role]} prompt now inherits the global prompt`, "success");
      await load(role);
    } finally {
      saving = false;
    }
  }
</script>

<div class="prompt-editor">
  <div class="tabs">
    {#each ROLES as r (r)}
      <button class:active={role === r} onclick={() => pickRole(r)}>{ROLE_LABEL[r]}</button>
    {/each}
  </div>

  <div class="body">
    <div class="editor col">
      {#if scope === "repo"}
        <div class="note small">
          {#if active}
            Repo prompt <strong>v{active.version}</strong> replaces the global prompt for this repo.
          {:else}
            No repo prompt: runs use the global {ROLE_LABEL[role].toLowerCase()} prompt.
          {/if}
          A committed <code>.jobless-developer/prompts/{role}.md</code> in the repo overrides this.
        </div>
      {:else if !active}
        <div class="note small">No saved versions: the built-in prompt is in use.</div>
      {/if}

      {#if viewing}
        <div class="row small">
          <span>Viewing <strong>v{viewing.version}</strong> from {absTime(viewing.createdAt)}</span>
          <span class="spacer"></span>
          <button class="small" onclick={() => (viewing = null)}>Back to editor</button>
          <button class="small primary" disabled={saving} onclick={() => viewing && save(viewing.content)}>
            Restore as new version
          </button>
        </div>
        <textarea class="code" rows="24" readonly value={viewing.content}></textarea>
      {:else}
        <textarea class="code" rows="24" bind:value={draft} disabled={loading} spellcheck="false"></textarea>
        <div class="row">
          <button class="primary" disabled={!dirty || saving || !draft.trim()} onclick={() => save(draft)}>
            {saving ? "Saving…" : "Save new version"}
          </button>
          <button disabled={!dirty} onclick={() => (draft = baseline)}>Revert</button>
          <span class="spacer"></span>
          {#if scope === "repo"}
            {#if versions.length > 0}
              <button class="danger" disabled={saving} onclick={inheritGlobal}>
                Inherit global (delete repo versions)
              </button>
            {/if}
            <button onclick={copyGlobal}>Copy global prompt</button>
          {/if}
          <button onclick={loadBuiltIn}>Reset to built-in</button>
        </div>
      {/if}
    </div>

    <div class="history">
      <div class="head faint small">Versions</div>
      {#each versions as v, i (v.id)}
        <button class="version" class:selected={viewing?.id === v.id} onclick={() => (viewing = i === 0 ? null : v)}>
          <span class="mono">v{v.version}</span>
          {#if i === 0}<span class="pill ok">active</span>{/if}
          <span class="spacer"></span>
          <span class="faint small" title={absTime(v.createdAt)}>{ago(v.createdAt)}</span>
        </button>
      {:else}
        <div class="faint small none">None saved</div>
      {/each}
    </div>
  </div>
</div>

<style>
  .prompt-editor {
    display: flex;
    flex-direction: column;
  }
  .tabs {
    padding: 0;
  }
  .body {
    display: flex;
    gap: 12px;
    padding-top: 12px;
  }
  .editor {
    flex: 1;
    min-width: 0;
  }
  .note {
    padding: 6px 10px;
    border-radius: var(--radius-sm);
    background: var(--bg-elev-2);
    color: var(--text-dim);
  }
  .history {
    width: 180px;
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
    max-height: 480px;
    overflow-y: auto;
  }
  .head {
    padding: 0 6px 4px;
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }
  .version {
    width: 100%;
    background: none;
    border-color: transparent;
  }
  .version.selected {
    background: var(--bg-active);
  }
  .none {
    padding: 4px 6px;
  }
</style>
