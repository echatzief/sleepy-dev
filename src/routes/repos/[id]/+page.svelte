<script lang="ts">
  import { goto } from "$app/navigation";
  import { page } from "$app/state";
  import { api } from "$lib/api";
  import { confirmAction } from "$lib/confirm";
  import ListEditor from "$lib/components/ListEditor.svelte";
  import PromptEditor from "$lib/components/PromptEditor.svelte";
  import RoleModelsEditor from "$lib/components/RoleModelsEditor.svelte";
  import SaveBar from "$lib/components/SaveBar.svelte";
  import SettingRow from "$lib/components/SettingRow.svelte";
  import { ChevronRight, Plus, ScrollText, Settings2, Trash2 } from "@lucide/svelte";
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
    <div class="crumbs"><a href="/repos">Repos</a><ChevronRight size={12} /><span>{repo.name}</span></div>
    <div class="page-header">
      <span class="avatar">{repo.name.slice(0, 1).toUpperCase()}</span>
      <div class="title">
        <h1>{repo.name}</h1>
        <div class="subtitle mono truncate">{repo.localPath ?? repo.remoteUrl}</div>
      </div>
      <span class="spacer"></span>
      <a href="/new?repo={repo.id}"><button class="primary"><Plus size={15} strokeWidth={2.4} /> New run</button></a>
    </div>

    <div class="tabs bar">
      <button class:active={tab === "settings"} onclick={() => (tab = "settings")}><Settings2 size={14} /> Settings</button>
      <button class:active={tab === "prompts"} onclick={() => (tab = "prompts")}><ScrollText size={14} /> Prompts</button>
    </div>

    {#if tab === "settings" && draft}
      <div class="sections">
        <div class="group-label">General</div>
        <section class="card">
          <SettingRow label="Kind" hint={repo.kind === "local" ? "A local git checkout." : "Cloned from a remote."}>
            <span class="pill">{repo.kind}</span>
          </SettingRow>
          {#if repo.kind === "local" && repo.remoteUrl}
            <SettingRow label="Remote"><span class="mono small dim value">{repo.remoteUrl}</span></SettingRow>
          {/if}
          <SettingRow label="Default branch"><span class="mono small dim">{repo.defaultBranch}</span></SettingRow>
          <SettingRow
            label="Host account"
            hint={repo.kind === "local" && repo.hostAccountId == null ? "Needed to open pull requests." : "Used to push and open pull requests."}
          >
            <select
              value={repo.hostAccountId == null ? "" : String(repo.hostAccountId)}
              disabled={savingHost}
              onchange={(e) => changeHost(e.currentTarget)}
            >
              {#if repo.kind === "local" || repo.hostAccountId == null}
                <option value="">{repo.kind === "local" ? "None — PRs cannot be opened" : "Choose an account"}</option>
              {/if}
              {#if hostMissing}
                <option value={String(repo.hostAccountId)}>account {repo.hostAccountId} (missing)</option>
              {/if}
              {#each hosts.list as h (h.id)}
                <option value={String(h.id)}>{h.label} ({h.username})</option>
              {/each}
            </select>
          </SettingRow>
          <SettingRow label="Added"><span class="small dim">{absTime(repo.createdAt)}</span></SettingRow>
        </section>

        <div class="group-label">Role models <span class="faint">— override the global defaults</span></div>
        <section class="card pad">
          <RoleModelsEditor bind:roles={draft.roles} nullable inherited={settings.value?.roles} />
        </section>

        <div class="group-label">Pipeline</div>
        <section class="card">
          <SettingRow label="Branch pattern">
            {#snippet hint()}Empty = global. Placeholders <code>{"{type}"}</code>, <code>{"{slug}"}</code>, <code>{"{id}"}</code>{/snippet}
            <input
              type="text"
              class="mono"
              value={draft.branchPattern ?? ""}
              oninput={(e) => draft && (draft.branchPattern = e.currentTarget.value || null)}
              placeholder={settings.value?.branchPattern ?? "inherit"}
            />
          </SettingRow>
          <SettingRow label="Review max passes" hint="Empty = global.">
            <input
              type="number"
              min="1"
              value={draft.reviewMaxPasses ?? ""}
              oninput={(e) => draft && (draft.reviewMaxPasses = numOrNull(e.currentTarget.value))}
              placeholder={`inherit (${settings.value?.reviewMaxPasses ?? "?"})`}
            />
          </SettingRow>
          <SettingRow
            label="Override resources"
            hint={draft.resources
              ? "CPUs and memory (MB) per container."
              : `Global: ${settings.value?.resources.cpus ?? "?"} CPUs, ${settings.value?.resources.memoryMb ?? "?"} MB`}
          >
            {#if draft.resources}
              <input type="number" min="0.5" step="0.5" bind:value={draft.resources.cpus} title="CPUs" class="w" />
              <input type="number" min="512" step="256" bind:value={draft.resources.memoryMb} title="Memory (MB)" class="w" />
            {/if}
            <input type="checkbox" checked={!!draft.resources} onchange={(e) => toggleResources(e.currentTarget.checked)} />
          </SettingRow>
        </section>

        <section class="card">
          <SettingRow label="Validation commands" stacked>
            {#snippet hint()}
              Run in the agent container after the implementer and each reviewer pass. Merged with
              <code>[validation] commands</code> from <code>.sleepy-dev/config.toml</code>; if none are configured, agents report
              the commands they ran.
            {/snippet}
            <ListEditor bind:items={draft.validationCommands} placeholder="pnpm test" />
          </SettingRow>
          <SettingRow label="Extra network allowlist" hint="Added to the global allowlist." stacked>
            <ListEditor bind:items={draft.allowlist} placeholder="pypi.org" />
          </SettingRow>
        </section>

        <div class="group-label danger-label">Danger zone</div>
        <section class="card danger-card">
          <SettingRow label="Delete repo" hint="Removes its runs, workspaces and repo prompts. The repository itself is not touched.">
            <button class="danger" onclick={remove}><Trash2 size={14} /> Delete repo</button>
          </SettingRow>
        </section>

        {#if dirty}
          <SaveBar {saving} onsave={save} ondiscard={() => (draft = structuredClone($state.snapshot(repo.settings)))} />
        {/if}
      </div>
    {:else if tab === "prompts"}
      <section class="card pad">
        {#key repo.id}
          <PromptEditor scope="repo" repoId={repo.id} />
        {/key}
      </section>
    {/if}
  {/if}
</div>

<style>
  .page {
    max-width: 880px;
  }
  .crumbs {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: 12px;
    color: var(--text-faint);
    margin-bottom: 10px;
  }
  .crumbs a {
    color: var(--text-faint);
  }
  .avatar {
    display: grid;
    place-items: center;
    width: 40px;
    height: 40px;
    border-radius: 10px;
    flex-shrink: 0;
    font-size: 17px;
    font-weight: 600;
    color: var(--accent);
    background: var(--accent-bg);
  }
  .title {
    min-width: 0;
  }
  .subtitle {
    font-size: 12px;
  }
  .bar {
    padding: 0;
    margin-bottom: 20px;
  }
  .bar > button {
    gap: 6px;
  }
  .sections {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .group-label {
    margin-top: 10px;
    font-size: 12px;
    font-weight: 600;
    color: var(--text-dim);
  }
  .group-label:first-child {
    margin-top: 0;
  }
  .danger-label {
    color: var(--err);
  }
  .danger-card {
    border-color: var(--err-border);
  }
  .pad {
    padding: 16px 18px;
  }
  .value {
    max-width: 320px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .w {
    width: 90px !important;
  }
</style>
