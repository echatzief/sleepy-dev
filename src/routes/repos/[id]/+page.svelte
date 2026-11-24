<script lang="ts">
  import { goto } from "$app/navigation";
  import { page } from "$app/state";
  import { api } from "$lib/api";
  import { confirmAction } from "$lib/confirm";
  import ListEditor from "$lib/components/ListEditor.svelte";
  import PromptEditor from "$lib/components/PromptEditor.svelte";
  import RoleModelsEditor from "$lib/components/RoleModelsEditor.svelte";
  import { absTime } from "$lib/format";
  import { hosts, loadModels, loadRepos, loadRuns, repos, settings } from "$lib/stores.svelte";
  import { toast } from "$lib/toast.svelte";
  import type { RepoSettings } from "$lib/types";

  const id = $derived(Number(page.params.id));
  const repo = $derived(repos.list.find((r) => r.id === id) ?? null);
  const hostMissing = $derived(repo?.hostAccountId != null && !hosts.list.some((h) => h.id === repo.hostAccountId));

  let draft = $state<RepoSettings | null>(null);
  let draftFor = $state<number | null>(null);
  let saving = $state(false);
  let tab = $state<"settings" | "prompts">("settings");
  let savingHost = $state(false);

  $effect(() => {
    void loadModels();
  });

  // Reset the draft when the repo changes (navigation or first load).
  $effect(() => {
    if (repo && draftFor !== repo.id) {
      draft = structuredClone($state.snapshot(repo.settings));
      draftFor = repo.id;
    }
  });

  const dirty = $derived(!!draft && !!repo && JSON.stringify(draft) !== JSON.stringify(repo.settings));

  async function save() {
    if (!draft || !repo) return;
    saving = true;
    try {
      const updated = await api.updateRepoSettings(repo.id, $state.snapshot(draft));
      await loadRepos();
      draft = structuredClone(updated.settings);
      toast("Repo settings saved", "success");
    } finally {
      saving = false;
    }
  }

  async function remove() {
    if (!repo) return;
    const ok = await confirmAction(
      `Delete "${repo.name}"? Its runs, workspaces and repo prompts are removed too. The repository itself is not touched.`,
      "Delete repo",
      true,
    );
    if (!ok) return;
    await api.deleteRepo(repo.id);
    toast(`Deleted ${repo.name}`, "success");
    await Promise.all([loadRepos(), loadRuns()]);
    void goto("/repos");
  }

  async function changeHost(select: HTMLSelectElement) {
    if (!repo) return;
    const hostAccountId = select.value === "" ? null : Number(select.value);
    savingHost = true;
    try {
      await api.updateRepoHostAccount(repo.id, hostAccountId);
      await loadRepos();
      toast("Host account updated", "success");
    } catch {
      select.value = repo.hostAccountId == null ? "" : String(repo.hostAccountId);
    } finally {
      savingHost = false;
    }
  }

  function toggleResources(on: boolean) {
    if (!draft) return;
    draft.resources = on ? structuredClone($state.snapshot(settings.value?.resources ?? { cpus: 2, memoryMb: 4096 })) : null;
  }

  function numOrNull(v: string): number | null {
    const n = parseInt(v, 10);
    return Number.isFinite(n) ? n : null;
  }
</script>

<div class="page">
  {#if !repo}
    <div class="empty">{repos.loaded ? "Repo not found." : "Loading…"}</div>
  {:else}
    <div class="page-header">
      <a href="/repos" class="dim">Repos</a>
      <span class="faint">/</span>
      <h1>{repo.name}</h1>
      <span class="pill">{repo.kind}</span>
      <span class="spacer"></span>
      <a href="/new?repo={repo.id}"><button class="primary">New run</button></a>
    </div>

    <div class="info card">
      <div><span class="k">Location</span><span class="mono">{repo.localPath ?? repo.remoteUrl}</span></div>
      {#if repo.kind === "local" && repo.remoteUrl}
        <div><span class="k">Remote</span><span class="mono">{repo.remoteUrl}</span></div>
      {/if}
      <div><span class="k">Default branch</span><span class="mono">{repo.defaultBranch}</span></div>
      <div>
        <span class="k">Host account</span>
        <select
          value={repo.hostAccountId == null ? "" : String(repo.hostAccountId)}
          disabled={savingHost}
          onchange={(e) => changeHost(e.currentTarget)}
        >
          {#if repo.kind === "local" || repo.hostAccountId == null}
            <option value="">{repo.kind === "local" ? "none — PRs cannot be opened" : "choose an account"}</option>
          {/if}
          {#if hostMissing}
            <option value={String(repo.hostAccountId)}>account {repo.hostAccountId} (missing)</option>
          {/if}
          {#each hosts.list as h (h.id)}
            <option value={String(h.id)}>{h.label} ({h.username})</option>
          {/each}
        </select>
      </div>
      <div><span class="k">Added</span><span>{absTime(repo.createdAt)}</span></div>
    </div>

    <div class="tabs bar">
      <button class:active={tab === "settings"} onclick={() => (tab = "settings")}>Settings</button>
      <button class:active={tab === "prompts"} onclick={() => (tab = "prompts")}>Prompts</button>
    </div>

    {#if tab === "settings" && draft}
      <div class="sections">
        <section class="card">
          <div class="card-head"><h3>Role models</h3><span class="faint small">override the global defaults</span></div>
          <div class="card-body">
            <RoleModelsEditor bind:roles={draft.roles} nullable inherited={settings.value?.roles} />
          </div>
        </section>

        <section class="card">
          <div class="card-head"><h3>Pipeline</h3></div>
          <div class="card-body grid-3">
            <label class="field">
              <span class="label">Branch pattern</span>
              <input
                type="text"
                class="mono"
                value={draft.branchPattern ?? ""}
                oninput={(e) => draft && (draft.branchPattern = e.currentTarget.value || null)}
                placeholder={settings.value?.branchPattern ?? "inherit"}
              />
              <span class="hint">Empty = global. Placeholders <code>{"{id}"}</code>, <code>{"{slug}"}</code></span>
            </label>
            <label class="field">
              <span class="label">Review max passes</span>
              <input
                type="number"
                min="1"
                value={draft.reviewMaxPasses ?? ""}
                oninput={(e) => draft && (draft.reviewMaxPasses = numOrNull(e.currentTarget.value))}
                placeholder={`inherit (${settings.value?.reviewMaxPasses ?? "?"})`}
              />
            </label>
            <div class="field">
              <label class="row label">
                <input type="checkbox" checked={!!draft.resources} onchange={(e) => toggleResources(e.currentTarget.checked)} />
                Override resources
              </label>
              {#if draft.resources}
                <div class="row">
                  <input type="number" min="0.5" step="0.5" bind:value={draft.resources.cpus} title="CPUs" class="w" />
                  <span class="faint small">CPUs</span>
                  <input type="number" min="512" step="256" bind:value={draft.resources.memoryMb} title="Memory (MB)" class="w" />
                  <span class="faint small">MB</span>
                </div>
              {:else}
                <span class="hint">
                  Global: {settings.value?.resources.cpus ?? "?"} CPUs, {settings.value?.resources.memoryMb ?? "?"} MB
                </span>
              {/if}
            </div>
          </div>
        </section>

        <section class="card">
          <div class="card-head">
            <h3>Validation commands</h3>
            <span class="faint small">run in the agent container after the implementer and each reviewer pass</span>
          </div>
          <div class="card-body">
            <ListEditor bind:items={draft.validationCommands} placeholder="pnpm test" />
            <p class="hint">
              Merged with <code>[validation] commands</code> from <code>.jobless-developer/config.toml</code>. If none are
              configured, agents report the commands they ran.
            </p>
          </div>
        </section>

        <section class="card">
          <div class="card-head">
            <h3>Extra network allowlist</h3>
            <span class="faint small">added to the global allowlist</span>
          </div>
          <div class="card-body">
            <ListEditor bind:items={draft.allowlist} placeholder="pypi.org" />
          </div>
        </section>

        <div class="row savebar">
          <button class="primary" onclick={save} disabled={!dirty || saving}>{saving ? "Saving…" : "Save settings"}</button>
          <button disabled={!dirty} onclick={() => (draft = structuredClone($state.snapshot(repo.settings)))}>Discard</button>
          <span class="spacer"></span>
          <button class="danger" onclick={remove}>Delete repo</button>
        </div>
      </div>
    {:else if tab === "prompts"}
      <section class="card">
        <div class="card-body">
          {#key repo.id}
            <PromptEditor scope="repo" repoId={repo.id} />
          {/key}
        </div>
      </section>
    {/if}
  {/if}
</div>

<style>
  .info {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 6px 20px;
    padding: 10px 14px;
    margin-bottom: 14px;
  }
  .info > div {
    display: flex;
    gap: 10px;
    min-width: 0;
  }
  .info .mono {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .k {
    color: var(--text-faint);
    width: 100px;
    flex-shrink: 0;
  }
  .bar {
    padding: 0;
    margin-bottom: 14px;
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
  .hint {
    font-size: 11px;
    color: var(--text-faint);
    margin: 8px 0 0;
  }
  .w {
    width: 80px;
  }
  label.row.label {
    font-size: 12px;
    color: var(--text-dim);
    font-weight: 500;
  }
</style>
