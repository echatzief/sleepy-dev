<script lang="ts">
  import { onMount } from "svelte";
  import { Bot, Container, KeyRound, Monitor, Moon, Palette, RefreshCw, ScrollText, Sun, Workflow } from "@lucide/svelte";
  import { api } from "$lib/api";
  import DockerPanel from "$lib/components/DockerPanel.svelte";
  import HostAccounts from "$lib/components/HostAccounts.svelte";
  import ListEditor from "$lib/components/ListEditor.svelte";
  import PromptEditor from "$lib/components/PromptEditor.svelte";
  import RoleModelsEditor from "$lib/components/RoleModelsEditor.svelte";
  import SaveBar from "$lib/components/SaveBar.svelte";
  import SettingRow from "$lib/components/SettingRow.svelte";
  import { loadModels, models, settings } from "$lib/stores.svelte";
  import { setTheme, theme, type ThemePref } from "$lib/theme.svelte";
  import { toast } from "$lib/toast.svelte";
  import type { GlobalSettings } from "$lib/types";

  type Section = "appearance" | "models" | "pipeline" | "prompts" | "accounts" | "docker";
  const SECTIONS: { id: Section; label: string; icon: typeof Bot; title: string; subtitle: string }[] = [
    { id: "appearance", label: "Appearance", icon: Palette, title: "Appearance", subtitle: "How SleepyDev looks on this computer." },
    { id: "models", label: "Models", icon: Bot, title: "Role models", subtitle: "Default model and thinking level for every run." },
    { id: "pipeline", label: "Pipeline", icon: Workflow, title: "Pipeline", subtitle: "Containers, review loop, branches and network." },
    { id: "prompts", label: "Prompts", icon: ScrollText, title: "Prompts", subtitle: "Global system prompts per role." },
    { id: "accounts", label: "Accounts", icon: KeyRound, title: "Host accounts", subtitle: "Tokens for GitHub, GitLab and self-hosted instances." },
    { id: "docker", label: "Docker", icon: Container, title: "Docker & models", subtitle: "Runtime status and pi's model registry." },
  ];

  const THEMES: { id: ThemePref; label: string; icon: typeof Sun }[] = [
    { id: "system", label: "System", icon: Monitor },
    { id: "light", label: "Light", icon: Sun },
    { id: "dark", label: "Dark", icon: Moon },
  ];

  let section = $state<Section>("appearance");
  let draft = $state<GlobalSettings | null>(null);
  let saving = $state(false);

  const current = $derived(SECTIONS.find((s) => s.id === section)!);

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

  function discard() {
    if (settings.value) draft = structuredClone($state.snapshot(settings.value));
  }
</script>

<div class="settings">
  <nav class="subnav">
    <div class="subnav-title">Settings</div>
    {#each SECTIONS as s (s.id)}
      <button class:active={section === s.id} onclick={() => (section = s.id)}>
        <s.icon size={15} />
        {s.label}
      </button>
    {/each}
  </nav>

  <div class="content">
    <header>
      <h1>{current.title}</h1>
      <p class="dim">{current.subtitle}</p>
    </header>

    {#if section === "appearance"}
      <section class="card">
        <SettingRow label="Theme" hint="System follows your OS appearance.">
          <div class="themes">
            {#each THEMES as t (t.id)}
              <button class="theme-opt" class:active={theme.pref === t.id} onclick={() => setTheme(t.id)}>
                <span class="swatch {t.id}"><t.icon size={15} /></span>
                {t.label}
              </button>
            {/each}
          </div>
        </SettingRow>
      </section>
    {:else if section === "prompts"}
      <section class="card pad">
        <p class="dim small top">
          Repos can override these (repo settings or a committed <code>.sleepy-dev/prompts/&lt;role&gt;.md</code>), and runs
          can override them at creation.
        </p>
        <PromptEditor scope="global" />
      </section>
    {:else if section === "accounts"}
      <HostAccounts />
    {:else if section === "docker"}
      <section class="card pad"><DockerPanel /></section>
      <section class="card">
        <div class="card-head">
          <h3>Models</h3>
          <span class="faint small">from pi's registry</span>
          <span class="spacer"></span>
          <button class="small" onclick={() => loadModels(true)} disabled={models.loading}>
            <RefreshCw size={12} class={models.loading ? "spin" : ""} />
            {models.loading ? "Refreshing…" : "Refresh"}
          </button>
        </div>
        {#if models.error}
          <div class="err-text small pad">{models.error}</div>
        {/if}
        {#if models.list.length === 0}
          <div class="faint small pad">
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
      </section>
    {:else if !draft}
      <div class="empty">Loading…</div>
    {:else if section === "models"}
      <section class="card pad"><RoleModelsEditor bind:roles={draft.roles} /></section>
    {:else if section === "pipeline"}
      <section class="card">
        <SettingRow label="Max concurrent containers" hint="Stages beyond this wait for a free slot.">
          <input type="number" min="1" max="64" bind:value={draft.maxConcurrentContainers} />
        </SettingRow>
        <SettingRow label="Review max passes" hint="Reviewer → fix iterations before asking you.">
          <input type="number" min="1" bind:value={draft.reviewMaxPasses} />
        </SettingRow>
        <SettingRow label="CPUs per container">
          <input type="number" min="0.5" step="0.5" bind:value={draft.resources.cpus} />
        </SettingRow>
        <SettingRow label="Memory per container" hint="In megabytes.">
          <input type="number" min="512" step="256" bind:value={draft.resources.memoryMb} />
        </SettingRow>
        <SettingRow label="pi version" hint="Installed in agent images.">
          <input type="text" class="mono" bind:value={draft.piVersion} />
        </SettingRow>
        <SettingRow label="Branch pattern">
          {#snippet hint()}Placeholders <code>{"{type}"}</code>, <code>{"{slug}"}</code>, <code>{"{id}"}</code>{/snippet}
          <input type="text" class="mono" bind:value={draft.branchPattern} />
        </SettingRow>
      </section>
      <section class="card">
        <SettingRow
          label="Default network allowlist"
          hint="Hosts agent containers may reach, in addition to the model provider."
          stacked
        >
          <ListEditor bind:items={draft.defaultAllowlist} placeholder="registry.npmjs.org" />
        </SettingRow>
      </section>
    {/if}

    {#if dirty && (section === "models" || section === "pipeline")}
      <SaveBar {saving} onsave={save} ondiscard={discard} />
    {/if}
  </div>
</div>

<style>
  .settings {
    display: flex;
    min-height: 100%;
  }
  .subnav {
    width: 210px;
    flex-shrink: 0;
    padding: 28px 12px;
    display: flex;
    flex-direction: column;
    gap: 1px;
    border-right: 1px solid var(--border);
  }
  .subnav-title {
    padding: 0 10px 10px;
    font-size: 12px;
    font-weight: 600;
    color: var(--text-faint);
  }
  .subnav button {
    justify-content: flex-start;
    gap: 10px;
    height: 30px;
    padding: 0 10px;
    border: none;
    background: transparent;
    box-shadow: none;
    color: var(--text-dim);
  }
  .subnav button :global(svg) {
    color: var(--text-faint);
  }
  .subnav button:hover:not(:disabled) {
    background: var(--bg-hover);
    color: var(--text);
  }
  .subnav button.active {
    background: var(--bg-active);
    color: var(--text);
  }
  .subnav button.active :global(svg) {
    color: var(--text);
  }
  .content {
    flex: 1;
    min-width: 0;
    max-width: 820px;
    padding: 28px 40px 80px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  header {
    margin-bottom: 8px;
  }
  header p {
    margin: 4px 0 0;
  }
  .pad {
    padding: 16px 18px;
  }
  .top {
    margin: 0 0 12px;
  }
  .num {
    text-align: right;
  }
  .themes {
    display: flex;
    gap: 8px;
  }
  .theme-opt {
    flex-direction: column;
    height: auto;
    gap: 8px;
    padding: 10px 14px 8px;
    min-width: 84px;
    font-size: 12px;
    background: transparent;
    color: var(--text-dim);
  }
  .theme-opt.active {
    border-color: var(--accent);
    color: var(--text);
    box-shadow: var(--ring);
  }
  .swatch {
    display: grid;
    place-items: center;
    width: 56px;
    height: 36px;
    border-radius: 6px;
    border: 1px solid var(--border-strong);
  }
  .swatch.light {
    background: #fbfbfc;
    color: #1c1c24;
  }
  .swatch.dark {
    background: #0e0f10;
    color: #f7f8f8;
  }
  .swatch.system {
    background: linear-gradient(135deg, #fbfbfc 50%, #0e0f10 50%);
    color: #8a8f98;
  }
</style>
