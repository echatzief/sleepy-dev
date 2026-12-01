<script lang="ts">
  import {
    ArrowUp,
    ChevronRight,
    FolderGit2,
    GitBranch,
    KeyRound,
    LoaderCircle,
    SlidersHorizontal,
    Tag,
  } from "@lucide/svelte";
  import { goto } from "$app/navigation";
  import { page } from "$app/state";
  import { api } from "$lib/api";
  import RoleModelsEditor from "$lib/components/RoleModelsEditor.svelte";
  import { ROLE_LABEL, modKey, shortcut } from "$lib/format";
  import { hosts, loadModels, repos, settings } from "$lib/stores.svelte";
  import type {
    BranchList,
    ChangeType,
    Id,
    RoleModel,
    RunOverrides,
  } from "$lib/types";

  const CHANGE_TYPES: { value: ChangeType; label: string }[] = [
    { value: "feature", label: "Feature" },
    { value: "bug", label: "Bug" },
    { value: "tc", label: "Tech core" },
  ];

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
  let changeType = $state<ChangeType>("feature");
  let title = $state("");
  let prompt = $state("");
  let showAdvanced = $state(false);
  let creating = $state(false);
  let textarea = $state<HTMLTextAreaElement>();
  let overrides = $state<RunOverrides>({
    roles: { planner: null, implementer: null, reviewer: null, prWriter: null },
    prompts: {
      planner: null,
      implementer: null,
      reviewer: null,
      prWriter: null,
    },
    reviewMaxPasses: null,
    stages: { planner: true, reviewer: true, pullRequest: true },
    credentialsAccountId: null,
  });

  const repo = $derived(repos.list.find((r) => r.id === repoId) ?? null);

  $effect(() => {
    void loadModels();
  });

  $effect(() => {
    if (repoId !== null || repos.list.length === 0) return;
    const fromQuery = Number(page.url.searchParams.get("repo"));
    repoId = repos.list.some((r) => r.id === fromQuery)
      ? fromQuery
      : repos.list[0].id;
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

  $effect(() => {
    if (overrides.credentialsAccountId !== null || hosts.list.length === 0) return;
    overrides.credentialsAccountId = repo?.hostAccountId ?? hosts.list[0].id;
  });

  // Auto-grow the prompt box with its content.
  $effect(() => {
    void prompt;
    if (!textarea) return;
    textarea.style.height = "auto";
    textarea.style.height = `${Math.min(textarea.scrollHeight, 520)}px`;
  });

  const inherited = $derived.by(() => {
    const g = settings.value?.roles;
    const r = repo?.settings.roles;
    const pick = (k: PromptKey): RoleModel | null => r?.[k] ?? g?.[k] ?? null;
    return {
      planner: pick("planner"),
      implementer: pick("implementer"),
      reviewer: pick("reviewer"),
      prWriter: pick("prWriter"),
    };
  });
  const inheritedPasses = $derived(
    repo?.settings.reviewMaxPasses ?? settings.value?.reviewMaxPasses ?? null,
  );

  const overrideCount = $derived(
    Object.values(overrides.roles).filter(Boolean).length +
      Object.values(overrides.prompts).filter((p) => p?.trim()).length +
      (overrides.reviewMaxPasses !== null ? 1 : 0) +
      Object.values(overrides.stages).filter((on) => !on).length +
      (title.trim() ? 1 : 0),
  );

  const canCreate = $derived(
    !!repoId && !!baseBranch.trim() && !!prompt.trim() && !creating,
  );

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
        changeType,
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

<div class="composer-page">
  {#if repos.loaded && repos.list.length === 0}
    <div class="intro">
      <h1>Add a repository first</h1>
      <p class="dim">
        Runs work on one of your repositories. Add a local checkout or a remote
        to get started.
      </p>
      <a href="/repos"
        ><button class="primary"><FolderGit2 size={15} /> Go to Repos</button
        ></a
      >
    </div>
  {:else}
    <div class="intro">
      <h1>What should the agent build?</h1>
      {#if overrides.stages.planner}
        <p class="dim">
          The planner starts right away — you review the plan before any code is
          written.
        </p>
      {:else}
        <p class="dim">
          The implementer starts right away — your prompt is the plan.
        </p>
      {/if}
    </div>

    <div class="composer">
      <!-- svelte-ignore a11y_autofocus -->
      <textarea
        bind:this={textarea}
        bind:value={prompt}
        {onkeydown}
        rows="4"
        autofocus
        placeholder="Describe the change you want — the more context, the better the plan…"
      ></textarea>
      <span class="faint small hint"><kbd>{modKey}</kbd> <kbd>↵</kbd></span>
    </div>
    <div class="bar">
      <div class="controls">
        <label class="chip" title="Repository">
          <FolderGit2 size={14} />
          <select bind:value={repoId}>
            {#each repos.list as r (r.id)}
              <option value={r.id}>{r.name}</option>
            {/each}
          </select>
        </label>
        <label class="chip" title="Change type (branch prefix)">
          <Tag size={14} />
          <select bind:value={changeType}>
            {#each CHANGE_TYPES as t (t.value)}
              <option value={t.value}>{t.label}</option>
            {/each}
          </select>
        </label>
        <label class="chip" title="Base branch">
          {#if branchesLoading}<LoaderCircle
              size={14}
              class="spin"
            />{:else}<GitBranch size={14} />{/if}
          {#if branches}
            <select bind:value={baseBranch} class="mono">
              {#each branches.branches as b (b)}
                <option value={b}
                  >{b}{b === branches.defaultBranch ? " (default)" : ""}</option
                >
              {/each}
            </select>
          {:else}
            <input
              type="text"
              class="mono"
              bind:value={baseBranch}
              placeholder={branchesLoading
                ? "Loading…"
                : (repo?.defaultBranch ?? "main")}
            />
          {/if}
        </label>
        {#if hosts.list.length > 1}
          <label
            class="chip"
            title="Git account used by agents to clone private repos"
          >
            <KeyRound size={14} />
            <select bind:value={overrides.credentialsAccountId}>
              {#each hosts.list as a (a.id)}
                <option value={a.id}>{a.label}</option>
              {/each}
            </select>
          </label>
        {/if}
        <button
          class="chip ghost-chip"
          class:on={showAdvanced}
          onclick={() => (showAdvanced = !showAdvanced)}
        >
          <SlidersHorizontal size={14} />
          Advanced
          {#if overrideCount > 0}<span class="pill accent">{overrideCount}</span
            >{/if}
        </button>
      </div>
      <button
        class="primary start"
        disabled={!canCreate}
        onclick={create}
        title="Start run ({shortcut('↵')})"
      >
        {#if creating}<LoaderCircle size={15} class="spin" />{:else}<ArrowUp
            size={15}
            strokeWidth={2.5}
          />{/if}
        Start run
      </button>
    </div>
    {#if showAdvanced}
      <div class="advanced fade-in">
        <label class="field">
          <span class="label">Title</span>
          <input
            type="text"
            bind:value={title}
            placeholder="Derived from the prompt"
          />
        </label>
        <div class="field">
          <span class="label">Stages</span>
          <div class="stages">
            <label
              ><input type="checkbox" bind:checked={overrides.stages.planner} />
              Plan</label
            >
            <label><input type="checkbox" checked disabled /> Implement</label>
            <label
              ><input
                type="checkbox"
                bind:checked={overrides.stages.reviewer}
              /> Review</label
            >
            <label
              ><input
                type="checkbox"
                bind:checked={overrides.stages.pullRequest}
              /> Pull request</label
            >
          </div>
          {#if !overrides.stages.planner}
            <span class="dim small">Your prompt is used as the plan.</span>
          {/if}
          {#if !overrides.stages.pullRequest}
            <span class="dim small"
              >Approving the changes pushes the branch without opening a PR.</span
            >
          {/if}
        </div>
        <div class="field">
          <span class="label">Models & thinking</span>
          <RoleModelsEditor bind:roles={overrides.roles} nullable {inherited} />
        </div>
        {#if overrides.stages.reviewer}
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
              placeholder={inheritedPasses
                ? `inherit (${inheritedPasses})`
                : "inherit"}
            />
          </label>
        {/if}
        <div class="field">
          <span class="label">System prompt overrides</span>
          <span class="hint"
            >Empty = inherit (repo file → repo prompt → global prompt).</span
          >
          {#each PROMPT_KEYS as { key, label } (key)}
            <details class="prompt">
              <summary>
                <ChevronRight size={13} class="chev" />
                {label}
                {#if overrides.prompts[key]?.trim()}<span class="pill accent"
                    >override</span
                  >{/if}
              </summary>
              <textarea
                class="code"
                rows="8"
                value={overrides.prompts[key] ?? ""}
                oninput={(e) =>
                  (overrides.prompts[key] = e.currentTarget.value || null)}
                placeholder="Inherit"></textarea>
            </details>
          {/each}
        </div>
      </div>
    {/if}
  {/if}
</div>

<style>
  .stages {
    display: flex;
    gap: 16px;
    flex-wrap: wrap;
  }
  .stages label {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .composer-page {
    max-width: 760px;
    margin: 0 auto;
    padding: 12vh 24px 64px;
    display: flex;
    flex-direction: column;
    gap: 20px;
  }
  .intro {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    text-align: center;
  }
  .intro h1 {
    font-size: 26px;
    letter-spacing: -0.025em;
  }
  .intro p {
    margin: 0 0 8px;
  }
  .composer {
    display: flex;
    flex-direction: column;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-lg);
    background: var(--bg-elev);
    box-shadow: var(--shadow-md);
    transition:
      border-color var(--dur-fast) var(--ease),
      box-shadow var(--dur-fast) var(--ease);
  }
  .composer:focus-within {
    border-color: var(--accent);
    box-shadow: var(--ring), var(--shadow-md);
  }
  .composer textarea {
    display: block;
    border: none;
    background: transparent;
    box-shadow: none;
    resize: none;
    padding: 16px 18px 8px;
    font-size: 14.5px;
    line-height: 1.6;
    min-height: 120px;
  }
  .composer textarea:focus {
    box-shadow: none;
  }
  .composer .hint {
    align-self: flex-end;
    padding: 0 18px 10px;
  }
  .bar {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    padding: 0 2px;
  }
  .controls {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
    flex: 1 1 auto;
    min-width: 0;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 28px;
    padding: 0 4px 0 10px;
    border-radius: var(--radius-full);
    border: 1px solid var(--border);
    background: var(--bg-elev-2);
    color: var(--text-dim);
    font-size: 12px;
    font-weight: 500;
    max-width: 220px;
  }
  .chip:hover {
    color: var(--text);
    border-color: var(--border-strong);
  }
  .chip select,
  .chip input {
    appearance: none;
    border: none;
    background: transparent;
    box-shadow: none;
    padding: 0 8px 0 0;
    height: 26px;
    font-size: 12px;
    color: var(--text);
    min-width: 0;
    max-width: 170px;
    text-overflow: ellipsis;
    cursor: pointer;
  }
  .chip input {
    width: 110px;
    cursor: text;
  }
  .chip select:focus,
  .chip input:focus {
    box-shadow: none;
  }
  .ghost-chip {
    padding: 0 10px;
    box-shadow: none;
  }
  .ghost-chip.on {
    color: var(--text);
    border-color: var(--border-strong);
    background: var(--bg-active);
  }
  .hint {
    display: inline-flex;
    gap: 2px;
  }
  .start {
    height: 32px;
    border-radius: var(--radius-full);
    padding: 0 14px 0 12px;
  }
  .advanced {
    display: flex;
    flex-direction: column;
    gap: 18px;
    padding: 18px;
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--bg-elev);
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
    list-style: none;
  }
  .prompt summary::-webkit-details-marker {
    display: none;
  }
  .prompt :global(.chev) {
    color: var(--text-faint);
    transition: transform var(--dur-fast) var(--ease);
  }
  .prompt[open] :global(.chev) {
    transform: rotate(90deg);
  }
  .prompt textarea {
    margin-top: 8px;
  }
</style>
