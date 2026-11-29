<script lang="ts">
  import { GitBranch, Plus, Search, Sparkles } from "@lucide/svelte";
  import PipelineProgress from "$lib/components/PipelineProgress.svelte";
  import StatusBadge from "$lib/components/StatusBadge.svelte";
  import StatusIcon from "$lib/components/StatusIcon.svelte";
  import { ago, cost, RUN_GROUPS, runGroup, tokens, usageTitle, type RunGroupKey } from "$lib/format";
  import { runs } from "$lib/stores.svelte";

  let query = $state("");
  let chip = $state<RunGroupKey | "all">("all");

  const matching = $derived.by(() => {
    const q = query.trim().toLowerCase();
    if (!q) return runs.list;
    return runs.list.filter(
      (r) =>
        r.title.toLowerCase().includes(q) ||
        r.repoName.toLowerCase().includes(q) ||
        r.branch.toLowerCase().includes(q) ||
        r.status.includes(q),
    );
  });

  const counts = $derived.by(() => {
    const c: Record<RunGroupKey, number> = { attention: 0, working: 0, done: 0, abandoned: 0 };
    for (const r of matching) c[runGroup(r.status)]++;
    return c;
  });

  const groups = $derived(
    RUN_GROUPS.filter((g) => chip === "all" || g.key === chip)
      .map((g) => ({ ...g, runs: matching.filter((r) => runGroup(r.status) === g.key) }))
      .filter((g) => g.runs.length > 0),
  );
</script>

<div class="page wide">
  <div class="page-header">
    <div>
      <h1>Runs</h1>
      <div class="subtitle">
        {runs.list.length} run{runs.list.length === 1 ? "" : "s"}{#if counts.attention}
          · <span class="attn">{counts.attention} need{counts.attention === 1 ? "s" : ""} you</span>{/if}
      </div>
    </div>
    <span class="spacer"></span>
    <a href="/new"><button class="primary"><Plus size={15} strokeWidth={2.4} /> New run</button></a>
  </div>

  {#if runs.loaded && runs.list.length === 0}
    <div class="card hero">
      <div class="hero-icon"><Sparkles size={22} /></div>
      <h2>Start your first run</h2>
      <p class="dim">Give an agent a repo and a prompt. It plans, implements, reviews and opens a PR — you approve each step.</p>
      <a href="/new"><button class="primary"><Plus size={15} strokeWidth={2.4} /> New run</button></a>
    </div>
  {:else}
    <div class="toolbar">
      <div class="chips">
        <button class="chip" class:active={chip === "all"} onclick={() => (chip = "all")}>
          All <span class="n">{matching.length}</span>
        </button>
        {#each RUN_GROUPS as g (g.key)}
          <button class="chip {g.key}" class:active={chip === g.key} onclick={() => (chip = g.key)}>
            {g.label} <span class="n">{counts[g.key]}</span>
          </button>
        {/each}
      </div>
      <span class="spacer"></span>
      <label class="search">
        <Search size={14} />
        <input type="search" placeholder="Search runs…" bind:value={query} />
      </label>
    </div>

    {#each groups as g (g.key)}
      <section class="group">
        <div class="group-head">
          <span>{g.label}</span>
          <span class="faint">{g.runs.length}</span>
        </div>
        <div class="list card">
          {#each g.runs as run (run.id)}
            <a class="item" href="/runs/{run.id}">
              <StatusIcon status={run.status} />
              <div class="main">
                <div class="title truncate">{run.title}</div>
                <div class="sub truncate">
                  <span>{run.repoName}</span>
                  <span class="sep">·</span>
                  <GitBranch size={12} />
                  <span class="mono branch truncate" title={run.branch}>{run.branch}</span>
                </div>
              </div>
              <div class="usage faint small" title={usageTitle(run.usage)}>
                {tokens(run.usage.input + run.usage.output)} tok · {cost(run.usage.cost)}
              </div>
              <PipelineProgress status={run.status} />
              <div class="badge"><StatusBadge status={run.status} /></div>
              <div class="when faint small" title={run.updatedAt}>{ago(run.updatedAt)}</div>
            </a>
          {/each}
        </div>
      </section>
    {:else}
      <div class="empty">No runs match.</div>
    {/each}
  {/if}
</div>

<style>
  .wide {
    max-width: 1200px;
  }
  .attn {
    color: var(--warn);
  }
  .toolbar {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-bottom: 20px;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .chip {
    height: 28px;
    padding: 0 12px;
    border-radius: var(--radius-full);
    background: transparent;
    box-shadow: none;
    border-color: var(--border);
    color: var(--text-dim);
  }
  .chip .n {
    color: var(--text-faint);
    font-weight: 400;
  }
  .chip.active {
    background: var(--bg-active);
    border-color: var(--border-strong);
    color: var(--text);
  }
  .chip.attention.active {
    background: var(--warn-bg);
    border-color: transparent;
    color: var(--warn);
  }
  .chip.working.active {
    background: var(--info-bg);
    border-color: transparent;
    color: var(--info);
  }
  .chip.done.active {
    background: var(--ok-bg);
    border-color: transparent;
    color: var(--ok);
  }
  .search {
    position: relative;
    display: flex;
    align-items: center;
    color: var(--text-faint);
  }
  .search :global(svg) {
    position: absolute;
    left: 10px;
    pointer-events: none;
  }
  .search input {
    width: 240px;
    padding-left: 30px;
    border-radius: var(--radius-full);
  }
  .group {
    margin-bottom: 24px;
  }
  .group-head {
    display: flex;
    gap: 8px;
    padding: 0 4px 8px;
    font-size: 12px;
    font-weight: 600;
    color: var(--text-dim);
  }
  .list {
    overflow: hidden;
  }
  .item {
    display: flex;
    align-items: center;
    gap: 14px;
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
  .main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .title {
    font-weight: 500;
    font-size: 13.5px;
  }
  .sub {
    display: flex;
    align-items: center;
    gap: 5px;
    font-size: 12px;
    color: var(--text-faint);
  }
  .sep {
    opacity: 0.6;
  }
  .branch {
    font-size: 11.5px;
    max-width: 320px;
  }
  .usage {
    opacity: 0;
    transition: opacity var(--dur-fast) var(--ease);
    white-space: nowrap;
  }
  .item:hover .usage {
    opacity: 1;
  }
  .badge {
    width: 128px;
    display: flex;
    justify-content: flex-end;
  }
  .when {
    width: 64px;
    text-align: right;
    white-space: nowrap;
  }
  .hero {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    padding: 56px 32px;
    text-align: center;
  }
  .hero p {
    max-width: 420px;
    margin: 0 0 8px;
  }
  .hero-icon {
    display: grid;
    place-items: center;
    width: 48px;
    height: 48px;
    border-radius: 14px;
    color: var(--accent);
    background: var(--accent-bg);
    margin-bottom: 4px;
  }
</style>
