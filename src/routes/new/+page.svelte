<script lang="ts">
  import { goto } from "$app/navigation";
  import { page } from "$app/state";
  import { api } from "$lib/api";
  import RoleModelsEditor from "$lib/components/RoleModelsEditor.svelte";
  import { ROLE_LABEL } from "$lib/format";
  import { loadModels, repos, settings } from "$lib/stores.svelte";
  import type { BranchList, Id, RoleModel, RunOverrides } from "$lib/types";

  type PromptKey = "planner" | "implementer" | "reviewer" | "prWriter";
  const PROMPT_KEYS: { key: PromptKey; label: string }[] = [
    { key: "planner", label: ROLE_LABEL.planner },
    { key: "implementer", label: ROLE_LABEL.implementer },
    { key: "reviewer", label: ROLE_LABEL.reviewer },
    { key: "prWriter", label: ROLE_LABEL.pr_writer },
  ];

  let repoId = $state<Id | null>(null);
  let branches = $state<BranchList | null>(null);
  let branchesLoading = $state(false);
  let baseBranch = $state("");
  let title = $state("");
  let prompt = $state("");
  let showOverrides = $state(false);
  let creating = $state(false);
  let overrides = $state<RunOverrides>({
    roles: { planner: null, implementer: null, reviewer: null, prWriter: null },
    prompts: { planner: null, implementer: null, reviewer: null, prWriter: null },
    reviewMaxPasses: null,
  });

  const repo = $derived(repos.list.find((r) => r.id === repoId) ?? null);

  $effect(() => {
    void loadModels();
  });

  // Preselect the repo from ?repo= or the only/first repo.
  $effect(() => {
    if (repoId !== null || repos.list.length === 0) return;
    const fromQuery = Number(page.url.searchParams.get("repo"));
    repoId = repos.list.some((r) => r.id === fromQuery) ? fromQuery : repos.list[0].id;
  });

  $effect(() => {
    const id = repoId;
    if (id === null) return;
    branches = null;
    baseBranch = "";
    branchesLoading = true;
    api
      .listBranches(id)
      .then((b) => {
        if (repoId !== id) return;
        branches = b;
        baseBranch = b.defaultBranch;
      })
      .catch(() => {})
      .finally(() => (branchesLoading = false));
  });

  const inherited = $derived.by(() => {
    const g = settings.value?.roles;
    const r = repo?.settings.roles;
    const pick = (k: PromptKey): RoleModel | null => r?.[k] ?? g?.[k] ?? null;
    return { planner: pick("planner"), implementer: pick("implementer"), reviewer: pick("reviewer"), prWriter: pick("prWriter") };
  });
  const inheritedPasses = $derived(repo?.settings.reviewMaxPasses ?? settings.value?.reviewMaxPasses ?? null);

  const overrideCount = $derived(
    Object.values(overrides.roles).filter(Boolean).length +
      Object.values(overrides.prompts).filter((p) => p?.trim()).length +
      (overrides.reviewMaxPasses !== null ? 1 : 0),
  );

  const canCreate = $derived(!!repoId && !!baseBranch.trim() && !!prompt.trim() && !creating);

  async function create() {
    if (!repoId || !canCreate) return;
    creating = true;
    try {
      const o = $state.snapshot(overrides);
      for (const { key } of PROMPT_KEYS) {
        if (!o.prompts[key]?.trim()) o.prompts[key] = null;
      }
      const run = await api.createRun({
        repoId,
        prompt: prompt.trim(),
        title: title.trim() || null,
        baseBranch: baseBranch.trim(),
        overrides: o,
      });
      void goto(`/runs/${run.id}`);
    } finally {
      creating = false;
    }
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
      e.preventDefault();
      void create();
    }
  }
</script>

<div class="page">
  <div class="page-header">
    <h1>New run</h1>
  </div>

  {#if repos.loaded && repos.list.length === 0}
    <div class="card empty">
      <p>Add a repository first.</p>
      <a href="/repos"><button class="primary">Go to Repos</button></a>
    </div>
  {:else}
    <div class="form col">
      <div class="grid-2">
        <label class="field">
          <span class="label">Repository</span>
          <select bind:value={repoId}>
            {#each repos.list as r (r.id)}
              <option value={r.id}>{r.name} ({r.kind})</option>
            {/each}
          </select>
        </label>
        <label class="field">
          <span class="label">Base branch</span>
          {#if branches}
            <select bind:value={baseBranch}>
              {#each branches.branches as b (b)}
                <option value={b}>{b}{b === branches.defaultBranch ? " (default)" : ""}</option>
              {/each}
            </select>
          {:else}
            <input
              type="text"
              class="mono"
              bind:value={baseBranch}
              placeholder={branchesLoading ? "Loading branches…" : repo?.defaultBranch ?? "main"}
            />
          {/if}
        </label>
      </div>

      <label class="field">
        <span class="label">Title (optional)</span>
        <input type="text" bind:value={title} placeholder="Derived from the prompt" />
      </label>

      <label class="field">
        <span class="label">Prompt</span>
        <textarea rows="12" bind:value={prompt} {onkeydown} placeholder="Describe the change you want…"></textarea>
        <span class="hint">⌘↩ to start</span>
      </label>

      <div class="card">
        <button class="overrides-head" onclick={() => (showOverrides = !showOverrides)}>
          <span>{showOverrides ? "▾" : "▸"}</span>
          <span>Per-run overrides</span>
          {#if overrideCount > 0}<span class="pill working">{overrideCount} set</span>{/if}
          <span class="faint small">models, thinking, system prompts, review passes</span>
        </button>
        {#if showOverrides}
          <div class="card-body col overrides">
            <div class="field">
              <span class="label">Models & thinking</span>
              <RoleModelsEditor bind:roles={overrides.roles} nullable {inherited} />
            </div>
            <label class="field passes">
              <span class="label">Review max passes</span>
              <input
                type="number"
                min="1"
                value={overrides.reviewMaxPasses ?? ""}
                oninput={(e) => {
                  const n = parseInt(e.currentTarget.value, 10);
                  overrides.reviewMaxPasses = Number.isFinite(n) ? n : null;
                }}
                placeholder={inheritedPasses ? `inherit (${inheritedPasses})` : "inherit"}
              />
            </label>
            <div class="field">
              <span class="label">System prompt overrides</span>
              <span class="hint">Empty = inherit (repo file → repo prompt → global prompt).</span>
              {#each PROMPT_KEYS as { key, label } (key)}
                <details class="prompt">
                  <summary>
                    {label}
                    {#if overrides.prompts[key]?.trim()}<span class="pill working">override</span>{/if}
                  </summary>
                  <textarea
                    class="code"
                    rows="8"
                    value={overrides.prompts[key] ?? ""}
                    oninput={(e) => (overrides.prompts[key] = e.currentTarget.value || null)}
                    placeholder="Inherit"
                  ></textarea>
                </details>
              {/each}
            </div>
          </div>
        {/if}
      </div>

      <div class="row">
        <button class="primary" disabled={!canCreate} onclick={create}>{creating ? "Starting…" : "Start run"}</button>
        <span class="faint small">The planner starts right away; you review the plan before any code is written.</span>
      </div>
    </div>
  {/if}
</div>

<style>
  .form {
    gap: 14px;
    max-width: 860px;
  }
  .overrides-head {
    width: 100%;
    background: none;
    border: none;
    padding: 9px 12px;
    gap: 8px;
  }
  .overrides-head:hover:not(:disabled) {
    background: var(--bg-hover);
  }
  .overrides {
    border-top: 1px solid var(--border);
    gap: 14px;
  }
  .passes {
    max-width: 200px;
  }
  .prompt {
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    padding: 6px 10px;
  }
  .prompt summary {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .prompt textarea {
    margin-top: 8px;
  }
</style>
