<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "$lib/api";
  import DockerPanel from "$lib/components/DockerPanel.svelte";
  import HostAccounts from "$lib/components/HostAccounts.svelte";
  import ListEditor from "$lib/components/ListEditor.svelte";
  import PromptEditor from "$lib/components/PromptEditor.svelte";
  import RoleModelsEditor from "$lib/components/RoleModelsEditor.svelte";
  import { loadModels, models, settings } from "$lib/stores.svelte";
  import { toast } from "$lib/toast.svelte";
  import type { GlobalSettings } from "$lib/types";

  type Tab = "general" | "prompts" | "hosts" | "environment";
  const TABS: { id: Tab; label: string }[] = [
    { id: "general", label: "General" },
    { id: "prompts", label: "Prompts" },
    { id: "hosts", label: "Host accounts" },
    { id: "environment", label: "Docker & models" },
  ];

  let tab = $state<Tab>("general");
  let draft = $state<GlobalSettings | null>(null);
  let saving = $state(false);

  onMount(async () => {
    void loadModels();
    const s = await api.getSettings();
    settings.value = s;
    draft = structuredClone(s);
  });

  const dirty = $derived(!!draft && !!settings.value && JSON.stringify(draft) !== JSON.stringify(settings.value));

  async function save() {
    if (!draft) return;
    saving = true;
    try {
      const saved = await api.saveSettings($state.snapshot(draft));
      settings.value = saved;
      draft = structuredClone(saved);
      toast("Settings saved", "success");
    } finally {
      saving = false;
    }
  }
</script>

<div class="page">
  <div class="page-header">
    <h1>Settings</h1>
  </div>
  <div class="tabs bar">
    {#each TABS as t (t.id)}
      <button class:active={tab === t.id} onclick={() => (tab = t.id)}>{t.label}</button>
    {/each}
  </div>

  {#if tab === "general"}
    {#if draft}
      <div class="sections">
        <section class="card">
          <div class="card-head"><h3>Role models</h3><span class="faint small">defaults for every run</span></div>
          <div class="card-body"><RoleModelsEditor bind:roles={draft.roles} /></div>
        </section>

        <section class="card">
          <div class="card-head"><h3>Pipeline</h3></div>
          <div class="card-body grid-3">
            <label class="field">
              <span class="label">Max concurrent containers</span>
              <input type="number" min="1" max="64" bind:value={draft.maxConcurrentContainers} />
            </label>
            <label class="field">
              <span class="label">Review max passes</span>
              <input type="number" min="1" bind:value={draft.reviewMaxPasses} />
            </label>
            <label class="field">
              <span class="label">pi version</span>
              <input type="text" class="mono" bind:value={draft.piVersion} />
            </label>
            <label class="field">
              <span class="label">CPUs per container</span>
              <input type="number" min="0.5" step="0.5" bind:value={draft.resources.cpus} />
            </label>
            <label class="field">
              <span class="label">Memory per container (MB)</span>
              <input type="number" min="512" step="256" bind:value={draft.resources.memoryMb} />
            </label>
            <label class="field">
              <span class="label">Branch pattern</span>
              <input type="text" class="mono" bind:value={draft.branchPattern} />
              <span class="hint">Placeholders <code>{"{type}"}</code>, <code>{"{slug}"}</code>, <code>{"{id}"}</code></span>
            </label>
          </div>
        </section>

        <section class="card">
          <div class="card-head">
            <h3>Default network allowlist</h3>
            <span class="faint small">hosts agent containers may reach (in addition to the model provider)</span>
          </div>
          <div class="card-body">
            <ListEditor bind:items={draft.defaultAllowlist} placeholder="registry.npmjs.org" />
          </div>
        </section>

        <div class="row savebar">
          <button class="primary" onclick={save} disabled={!dirty || saving}>{saving ? "Saving…" : "Save settings"}</button>
          <button disabled={!dirty} onclick={() => settings.value && (draft = structuredClone($state.snapshot(settings.value)))}>
            Discard
          </button>
        </div>
      </div>
    {:else}
      <div class="empty">Loading…</div>
    {/if}
  {:else if tab === "prompts"}
    <section class="card">
      <div class="card-body">
        <p class="dim small top">
          Global system prompts per role. Repos can override them (repo settings or a committed
          <code>.jobless-developer/prompts/&lt;role&gt;.md</code>), and runs can override them at creation.
        </p>
        <PromptEditor scope="global" />
      </div>
    </section>
  {:else if tab === "hosts"}
    <HostAccounts />
  {:else}
    <div class="sections">
      <section class="card">
        <div class="card-head"><h3>Docker</h3></div>
        <div class="card-body"><DockerPanel /></div>
      </section>
      <section class="card">
        <div class="card-head">
          <h3>Models</h3>
          <span class="faint small">from pi's registry</span>
          <span class="spacer"></span>
          <button class="small" onclick={() => loadModels(true)} disabled={models.loading}>
            {models.loading ? "Refreshing…" : "Refresh"}
          </button>
        </div>
        <div class="card-body">
          {#if models.error}
            <div class="err-text small">{models.error}</div>
          {/if}
          {#if models.list.length === 0}
            <div class="faint small">
              {models.loading ? "Loading models (builds the pi tool image on first use)…" : "No models loaded."}
            </div>
          {:else}
            <table class="table">
              <thead>
                <tr><th>Model</th><th>Name</th><th>Reasoning</th><th class="num">Context</th><th class="num">$ in / out per M</th></tr>
              </thead>
              <tbody>
                {#each models.list as m (`${m.provider}/${m.id}`)}
                  <tr>
                    <td class="mono">{m.provider}/{m.id}</td>
                    <td class="dim">{m.name}</td>
                    <td>{#if m.reasoning}<span class="pill ok">yes</span>{:else}<span class="faint">no</span>{/if}</td>
                    <td class="num dim">{m.contextWindow ? `${Math.round(m.contextWindow / 1000)}k` : ""}</td>
                    <td class="num dim">
                      {m.costInput != null ? `$${m.costInput}` : "–"} / {m.costOutput != null ? `$${m.costOutput}` : "–"}
                    </td>
                  </tr>
                {/each}
              </tbody>
            </table>
          {/if}
        </div>
      </section>
    </div>
  {/if}
</div>

<style>
  .bar {
    padding: 0;
    margin-bottom: 16px;
  }
  .sections {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .savebar {
    position: sticky;
    bottom: 0;
    padding: 10px 0;
    background: var(--bg);
  }
  .top {
    margin: 0 0 8px;
  }
  .num {
    text-align: right;
  }
</style>
