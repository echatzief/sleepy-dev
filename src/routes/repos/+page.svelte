<script lang="ts">
  import { goto } from "$app/navigation";
  import { open } from "@tauri-apps/plugin-dialog";
  import { api } from "$lib/api";
  import { ago } from "$lib/format";
  import { hosts, loadRepos, repos, runs } from "$lib/stores.svelte";
  import { toast } from "$lib/toast.svelte";
  import type { AddRepoInput, Id } from "$lib/types";
  import Modal from "$lib/components/Modal.svelte";
  import { ChevronRight, FolderGit2, GitBranch, Globe, HardDrive, Plus } from "@lucide/svelte";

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
    <div>
      <h1>Repos</h1>
      <div class="subtitle">{repos.list.length} repositor{repos.list.length === 1 ? "y" : "ies"}</div>
    </div>
    <span class="spacer"></span>
    <button onclick={() => start("local")}><HardDrive size={14} /> Add local folder</button>
    <button class="primary" onclick={() => start("remote")}><Plus size={15} strokeWidth={2.4} /> Add remote</button>
  </div>

  {#if repos.loaded && repos.list.length === 0}
    <div class="card hero">
      <div class="hero-icon"><FolderGit2 size={22} /></div>
      <h2>Add your first repository</h2>
      <p class="dim">Use a local git checkout or a remote GitHub/GitLab repository. Runs work in their own worktree — your checkout is never touched.</p>
      <div class="row">
        <button onclick={() => start("local")}><HardDrive size={14} /> Local folder</button>
        <button class="primary" onclick={() => start("remote")}><Globe size={14} /> Remote URL</button>
      </div>
    </div>
  {:else}
    <div class="list card">
      {#each repos.list as repo (repo.id)}
        {@const runCount = runs.list.filter((r) => r.repoId === repo.id).length}
        <a class="item" href="/repos/{repo.id}">
          <span class="avatar">{repo.name.slice(0, 1).toUpperCase()}</span>
          <div class="main">
            <div class="name">{repo.name}</div>
            <div class="sub truncate" title={repo.localPath ?? repo.remoteUrl ?? ""}>
              {#if repo.kind === "local"}<HardDrive size={12} />{:else}<Globe size={12} />{/if}
              <span class="mono truncate">{repo.localPath ?? repo.remoteUrl}</span>
            </div>
          </div>
          <span class="meta"><GitBranch size={12} /><span class="mono">{repo.defaultBranch}</span></span>
          <span class="meta host">{hostLabel(repo.hostAccountId) || "No host account"}</span>
          <span class="meta runs">{runCount} run{runCount === 1 ? "" : "s"}</span>
          <span class="meta when">{ago(repo.createdAt)}</span>
          <ChevronRight size={14} class="chev" />
        </a>
      {/each}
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
  .grow {
    flex: 1;
  }
  .list {
    overflow: hidden;
  }
  .item {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 12px 16px;
    color: var(--text);
    border-bottom: 1px solid var(--border);
    transition: background-color var(--dur-fast) var(--ease);
  }
  .item:last-child {
    border-bottom: none;
  }
  .item:hover {
    background: var(--bg-hover);
    text-decoration: none;
  }
  .avatar {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    border-radius: 8px;
    flex-shrink: 0;
    font-weight: 600;
    color: var(--accent);
    background: var(--accent-bg);
  }
  .main {
    flex: 1;
    min-width: 0;
  }
  .name {
    font-weight: 500;
    font-size: 13.5px;
  }
  .sub {
    display: flex;
    align-items: center;
    gap: 5px;
    color: var(--text-faint);
    font-size: 12px;
  }
  .sub .mono {
    font-size: 11.5px;
  }
  .meta {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 12px;
    color: var(--text-dim);
    white-space: nowrap;
  }
  .meta .mono {
    font-size: 11.5px;
  }
  .host {
    width: 140px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .runs {
    width: 56px;
    justify-content: flex-end;
  }
  .when {
    width: 64px;
    justify-content: flex-end;
    color: var(--text-faint);
  }
  .item :global(.chev) {
    color: var(--text-faint);
  }
</style>
