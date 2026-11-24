<script lang="ts">
  import { page } from "$app/state";
  import { ago, needsAttention, statusTone, STATUS_LABEL } from "$lib/format";
  import { runs } from "$lib/stores.svelte";
  import type { Run } from "$lib/types";

  const groups = $derived.by(() => {
    const g = { attention: [] as Run[], working: [] as Run[], done: [] as Run[], abandoned: [] as Run[] };
    for (const r of runs.list) {
      const tone = statusTone(r.status);
      if (tone === "attention" || tone === "failed") g.attention.push(r);
      else if (tone === "working") g.working.push(r);
      else if (tone === "done") g.done.push(r);
      else g.abandoned.push(r);
    }
    return [
      { key: "attention", label: "Needs attention", runs: g.attention },
      { key: "working", label: "Running", runs: g.working },
      { key: "done", label: "Completed", runs: g.done },
      { key: "abandoned", label: "Abandoned", runs: g.abandoned },
    ];
  });

  const attentionCount = $derived(runs.list.filter((r) => needsAttention(r.status)).length);
  const path = $derived(page.url.pathname);
  let collapsed = $state<Record<string, boolean>>({ abandoned: true });

  const nav = [
    { href: "/", label: "Runs", icon: "▤" },
    { href: "/new", label: "New run", icon: "+" },
    { href: "/repos", label: "Repos", icon: "⌥" },
    { href: "/settings", label: "Settings", icon: "⚙" },
  ];

  function isActive(href: string) {
    return href === "/" ? path === "/" : path.startsWith(href);
  }
</script>

<aside class="sidebar">
  <div class="brand">
    <span class="logo">◆</span>
    <span>jobless-developer</span>
  </div>
  <nav>
    {#each nav as item (item.href)}
      <a href={item.href} class:active={isActive(item.href)}>
        <span class="icon">{item.icon}</span>
        <span>{item.label}</span>
        {#if item.href === "/" && attentionCount > 0}
          <span class="count">{attentionCount}</span>
        {/if}
      </a>
    {/each}
  </nav>

  <div class="runs">
    {#each groups as group (group.key)}
      {#if group.runs.length > 0}
        <button class="group-head" onclick={() => (collapsed[group.key] = !collapsed[group.key])}>
          <span class="caret">{collapsed[group.key] ? "▸" : "▾"}</span>
          <span>{group.label}</span>
          <span class="faint">{group.runs.length}</span>
        </button>
        {#if !collapsed[group.key]}
          {#each group.runs as run (run.id)}
            {@const tone = statusTone(run.status)}
            <a class="run" href="/runs/{run.id}" class:active={path === `/runs/${run.id}`}>
              <span class="dot {tone}" title={STATUS_LABEL[run.status]}></span>
              <span class="run-main">
                <span class="title truncate">{run.title}</span>
                <span class="meta truncate">
                  {run.repoName} · {ago(run.updatedAt)}
                </span>
              </span>
              {#if tone === "attention" || tone === "failed"}
                <span class="pill {tone}">{STATUS_LABEL[run.status]}</span>
              {/if}
            </a>
          {/each}
        {/if}
      {/if}
    {/each}
    {#if runs.loaded && runs.list.length === 0}
      <div class="faint small none">No runs yet.</div>
    {/if}
  </div>
</aside>

<style>
  .sidebar {
    width: var(--sidebar-w);
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    background: var(--bg-elev);
    border-right: 1px solid var(--border);
    min-height: 0;
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 14px 14px 10px;
    font-weight: 600;
    letter-spacing: 0.01em;
  }
  .logo {
    color: var(--accent);
  }
  nav {
    display: flex;
    flex-direction: column;
    padding: 0 6px 8px;
    border-bottom: 1px solid var(--border);
  }
  nav a {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 5px 8px;
    border-radius: var(--radius-sm);
    color: var(--text-dim);
  }
  nav a:hover {
    background: var(--bg-hover);
    color: var(--text);
    text-decoration: none;
  }
  nav a.active {
    background: var(--bg-active);
    color: var(--text);
  }
  .icon {
    width: 16px;
    text-align: center;
    color: var(--text-faint);
  }
  .count {
    margin-left: auto;
    background: var(--warn);
    color: #1a1400;
    font-size: 10px;
    font-weight: 700;
    border-radius: 8px;
    padding: 0 6px;
    line-height: 16px;
  }
  .runs {
    flex: 1;
    overflow-y: auto;
    padding: 6px 6px 12px;
  }
  .group-head {
    width: 100%;
    background: none;
    border: none;
    padding: 8px 6px 4px;
    font-size: 11px;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--text-faint);
    font-weight: 600;
  }
  .group-head:hover:not(:disabled) {
    background: none;
    color: var(--text-dim);
  }
  .caret {
    width: 10px;
  }
  .run {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 5px 8px;
    border-radius: var(--radius-sm);
    color: var(--text);
    min-width: 0;
  }
  .run:hover {
    background: var(--bg-hover);
    text-decoration: none;
  }
  .run.active {
    background: var(--bg-active);
  }
  .run-main {
    display: flex;
    flex-direction: column;
    min-width: 0;
    flex: 1;
  }
  .title {
    font-size: 12.5px;
  }
  .meta {
    font-size: 11px;
    color: var(--text-faint);
  }
  .dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    flex-shrink: 0;
    background: var(--text-faint);
  }
  .dot.attention {
    background: var(--warn);
  }
  .dot.working {
    background: var(--accent);
    animation: pulse 1.4s ease-in-out infinite;
  }
  .dot.done {
    background: var(--ok);
  }
  .dot.failed {
    background: var(--err);
  }
  @keyframes pulse {
    50% {
      opacity: 0.35;
    }
  }
  .none {
    padding: 8px;
  }
</style>
