<script lang="ts">
  import { api } from "$lib/api";
  import { confirmAction } from "$lib/confirm";
  import { hosts, loadHosts } from "$lib/stores.svelte";
  import { toast } from "$lib/toast.svelte";
  import type { HostAccount, HostAccountInput, HostKind } from "$lib/types";
  import Modal from "./Modal.svelte";

  const PRESETS: { label: string; kind: HostKind; baseUrl: string }[] = [
    { label: "github.com", kind: "github", baseUrl: "https://github.com" },
    { label: "gitlab.com", kind: "gitlab", baseUrl: "https://gitlab.com" },
    { label: "Azure DevOps", kind: "azure", baseUrl: "https://dev.azure.com/" },
    { label: "Custom (GitHub-compatible)", kind: "github", baseUrl: "" },
    { label: "Custom (GitLab-compatible)", kind: "gitlab", baseUrl: "" },
  ];

  // Labels we treat as auto-filled, so applying a preset may overwrite them.
  const AUTO_LABELS = new Set(["GitHub", "GitLab", ...PRESETS.map((p) => p.label)]);

  const TOKEN_HINTS: Record<HostKind, string> = {
    github: "Needs repo scope (contents + pull requests).",
    gitlab: "Needs api + write_repository scopes.",
    azure: "Needs a PAT with Code (Read & Write) scope.",
  };

  let form = $state<HostAccountInput | null>(null);
  let saving = $state(false);

  function startAdd() {
    form = { id: null, kind: "github", label: "GitHub", baseUrl: "https://github.com", apiUrl: null, token: "" };
  }

  function startEdit(a: HostAccount) {
    form = { id: a.id, kind: a.kind, label: a.label, baseUrl: a.baseUrl, apiUrl: a.apiUrl, token: "" };
  }

  function preset(p: (typeof PRESETS)[number]) {
    if (!form) return;
    form.kind = p.kind;
    form.baseUrl = p.baseUrl;
    form.apiUrl = null;
    if (!form.label.trim() || AUTO_LABELS.has(form.label)) {
      form.label = p.label;
    }
  }

  async function save() {
    if (!form) return;
    saving = true;
    try {
      const input: HostAccountInput = {
        ...form,
        label: form.label.trim(),
        baseUrl: form.baseUrl.trim(),
        apiUrl: form.apiUrl?.trim() || null,
        token: form.token?.trim() || null,
      };
      const saved = await api.saveHostAccount(input);
      toast(`Connected as ${saved.username}`, "success");
      form = null;
      await loadHosts();
    } finally {
      saving = false;
    }
  }

  async function remove(a: HostAccount) {
    if (!(await confirmAction(`Delete host account "${a.label}" and its stored token?`, "Delete account", true))) return;
    await api.deleteHostAccount(a.id);
    await loadHosts();
  }
</script>

<div class="col">
  <div class="row">
    <p class="dim small grow">
      Tokens are verified against the host API and stored in a plaintext file in the app data directory. They are used
      to clone remote repos, push branches and open PRs/MRs.
    </p>
    <button class="primary" onclick={startAdd}>Add account</button>
  </div>
  {#if hosts.list.length === 0}
    <div class="card empty">No host accounts yet.</div>
  {:else}
    <div class="card">
      <table class="table">
        <thead>
          <tr><th>Label</th><th>Kind</th><th>Base URL</th><th>API URL</th><th>User</th><th></th></tr>
        </thead>
        <tbody>
          {#each hosts.list as a (a.id)}
            <tr>
              <td>{a.label}</td>
              <td><span class="pill {a.kind === 'github' ? '' : 'purple'}">{a.kind}</span></td>
              <td class="mono dim">{a.baseUrl}</td>
              <td class="mono dim">{a.apiUrl}</td>
              <td>{a.username}</td>
              <td class="actions">
                <button class="small" onclick={() => startEdit(a)}>Edit</button>
                <button class="small danger" onclick={() => remove(a)}>Delete</button>
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
</div>

{#if form}
  <Modal title={form.id === null ? "Add host account" : "Edit host account"} onclose={() => (form = null)}>
    <div class="row presets">
      <span class="dim small">Presets:</span>
      {#each PRESETS as p (p.label)}
        <button class="small" onclick={() => preset(p)}>{p.label}</button>
      {/each}
    </div>
    <div class="grid-2">
      <label class="field">
        <span class="label">Kind</span>
        <select bind:value={form.kind}>
          <option value="github">GitHub</option>
          <option value="gitlab">GitLab</option>
          <option value="azure">Azure DevOps</option>
        </select>
      </label>
      <label class="field">
        <span class="label">Label</span>
        <input type="text" bind:value={form.label} />
      </label>
    </div>
    <label class="field">
      <span class="label">Base URL</span>
      <input
        type="url"
        class="mono"
        bind:value={form.baseUrl}
        placeholder={form.kind === "azure" ? "https://dev.azure.com/your-org" : "https://github.example.com"}
      />
      <span class="hint">
        {form.kind === "azure"
          ? "Your Azure DevOps organization URL (https://dev.azure.com/{org})."
          : "Web URL of the host; self-hosted instances are supported."}
      </span>
    </label>
    {#if form.kind !== "azure"}
      <label class="field">
        <span class="label">API URL (optional)</span>
        <input
          type="url"
          class="mono"
          value={form.apiUrl ?? ""}
          oninput={(e) => form && (form.apiUrl = e.currentTarget.value || null)}
          placeholder="Derived from the base URL"
        />
      </label>
    {/if}
    <label class="field">
      <span class="label">Access token</span>
      <input
        type="password"
        value={form.token ?? ""}
        oninput={(e) => form && (form.token = e.currentTarget.value)}
        placeholder={form.id === null ? "Personal access token" : "Leave empty to keep the stored token"}
        autocomplete="off"
      />
      <span class="hint">{TOKEN_HINTS[form.kind]}</span>
    </label>
    {#snippet footer()}
      <button onclick={() => (form = null)}>Cancel</button>
      <button class="primary" onclick={save} disabled={saving}>{saving ? "Verifying…" : "Save"}</button>
    {/snippet}
  </Modal>
{/if}

<style>
  .grow {
    flex: 1;
    margin: 0;
  }
  .actions {
    text-align: right;
    white-space: nowrap;
  }
  .presets {
    flex-wrap: wrap;
    row-gap: 0.4rem;
  }
  .presets button {
    white-space: nowrap;
  }
</style>
