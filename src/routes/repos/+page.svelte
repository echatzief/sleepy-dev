<script lang="ts">
  import { goto } from "$app/navigation";
  import { open } from "@tauri-apps/plugin-dialog";
  import { api } from "$lib/api";
  import { ago } from "$lib/format";
  import { hosts, loadRepos, repos } from "$lib/stores.svelte";
  import { toast } from "$lib/toast.svelte";
  import type { AddRepoInput, Id } from "$lib/types";
  import Modal from "$lib/components/Modal.svelte";

  let adding = $state<"local" | "remote" | null>(null);
  let localPath = $state("");
  let remoteUrl = $state("");
  let hostAccountId = $state<Id | null>(null);
  let name = $state("");
  let busy = $state(false);

  function hostLabel(id: Id | null) {
    if (id === null) return "";
    return hosts.list.find((h) => h.id === id)?.label ?? `#${id}`;
  }

  function start(kind: "local" | "remote") {
    adding = kind;
    localPath = "";
    remoteUrl = "";
    hostAccountId = null;
    name = "";
    if (kind === "local") void pickFolder();
  }

  async function pickFolder() {
    const picked = await open({ directory: true, multiple: false, title: "Choose a git repository" });
    if (typeof picked === "string") localPath = picked;
  }

  async function add() {
    if (!adding) return;
    const input: AddRepoInput = {
      kind: adding,
      localPath: adding === "local" ? localPath : null,
      remoteUrl: adding === "remote" ? remoteUrl.trim() : null,
      hostAccountId,
      name: name.trim() || null,
    };
    busy = true;
    try {
      const repo = await api.addRepo(input);
      toast(`Added ${repo.name}`, "success");
      adding = null;
      await loadRepos();
      void goto(`/repos/${repo.id}`);
    } finally {
      busy = false;
    }
  }
</script>

<div class="page">
  <div class="page-header">
    <h1>Repos</h1>
    <span class="spacer"></span>
    <button onclick={() => start("local")}>Add local folder</button>
    <button onclick={() => start("remote")}>Add remote</button>
  </div>

  {#if repos.loaded && repos.list.length === 0}
    <div class="card empty">
      <p>No repos yet. Add a local git checkout or a remote GitHub/GitLab repository.</p>
    </div>
  {:else}
    <div class="card">
      <table class="table">
        <thead>
          <tr><th>Name</th><th>Kind</th><th>Location</th><th>Default branch</th><th>Host account</th><th>Added</th></tr>
        </thead>
        <tbody>
          {#each repos.list as repo (repo.id)}
            <tr class="clickable" onclick={() => goto(`/repos/${repo.id}`)}>
              <td><a href="/repos/{repo.id}">{repo.name}</a></td>
              <td><span class="pill">{repo.kind}</span></td>
              <td class="mono dim truncate loc" title={repo.localPath ?? repo.remoteUrl ?? ""}>
                {repo.localPath ?? repo.remoteUrl}
              </td>
              <td class="mono dim">{repo.defaultBranch}</td>
              <td class="dim">{hostLabel(repo.hostAccountId) || "—"}</td>
              <td class="dim">{ago(repo.createdAt)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
</div>

{#if adding}
  <Modal title={adding === "local" ? "Add local repository" : "Add remote repository"} onclose={() => (adding = null)}>
    {#if adding === "local"}
      <div class="field">
        <span class="label">Folder</span>
        <div class="row">
          <input type="text" class="mono grow" bind:value={localPath} placeholder="/path/to/checkout" />
          <button onclick={pickFolder}>Browse…</button>
        </div>
        <span class="hint">Must be a git work tree. Runs work in their own worktree; your checkout is untouched.</span>
      </div>
    {:else}
      <label class="field">
        <span class="label">Repository URL</span>
        <input type="url" class="mono" bind:value={remoteUrl} placeholder="https://github.com/owner/repo.git" />
      </label>
    {/if}
    <label class="field">
      <span class="label">Host account {adding === "local" ? "(for PRs)" : ""}</span>
      <select bind:value={hostAccountId}>
        <option value={null}>Auto-detect from URL</option>
        {#each hosts.list as h (h.id)}
          <option value={h.id}>{h.label} — {h.baseUrl} ({h.username})</option>
        {/each}
      </select>
      {#if hosts.list.length === 0}
        <span class="hint">No host accounts yet — add one in <a href="/settings">Settings</a> to open PRs.</span>
      {/if}
    </label>
    <label class="field">
      <span class="label">Name (optional)</span>
      <input type="text" bind:value={name} placeholder="Derived from the folder / URL" />
    </label>
    {#snippet footer()}
      <button onclick={() => (adding = null)}>Cancel</button>
      <button
        class="primary"
        onclick={add}
        disabled={busy || (adding === "local" ? !localPath.trim() : !remoteUrl.trim())}
      >
        {busy ? "Adding…" : "Add repo"}
      </button>
    {/snippet}
  </Modal>
{/if}

<style>
  .loc {
    max-width: 360px;
  }
  .grow {
    flex: 1;
  }
</style>
