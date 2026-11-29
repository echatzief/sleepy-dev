<script lang="ts">
  import { page } from "$app/state";
  import { FolderGit2, LayoutList, Monitor, Moon, MoonStar, Plus, Settings, Sun } from "@lucide/svelte";
  import { ago, needsAttention, runGroup, statusTone, STATUS_LABEL } from "$lib/format";
  import { runs } from "$lib/stores.svelte";
  import { cycleTheme, theme } from "$lib/theme.svelte";
  import StatusIcon from "./StatusIcon.svelte";

  // Only what needs the user now; completed/abandoned runs live on the Runs page.
  const sections = $derived([
    { key: "attention", label: "Needs attention", runs: runs.list.filter((r) => runGroup(r.status) === "attention") },
    { key: "working", label: "Running", runs: runs.list.filter((r) => runGroup(r.status) === "working") },
  ]);

  const attentionCount = $derived(runs.list.filter((r) => needsAttention(r.status)).length);
  const path = $derived(page.url.pathname);

  const nav = [
    { href: "/", label: "Runs", icon: LayoutList },
    { href: "/repos", label: "Repos", icon: FolderGit2 },
    { href: "/settings", label: "Settings", icon: Settings },
  ];

  const THEME_LABEL = { system: "System", light: "Light", dark: "Dark" } as const;

  function isActive(href: string) {
    return href === "/" ? path === "/" : path.startsWith(href);
  }
</script>

<aside class="sidebar">
  <div class="brand">
    <span class="logo"><MoonStar size={15} strokeWidth={2.2} /></span>
    <span class="name">SleepyDev</span>
  </div>

  <a href="/new" class="new-run" class:active={path === "/new"}>
    <Plus size={15} strokeWidth={2.4} />
    <span>New run</span>
    <kbd>⌘N</kbd>
  </a>

  <nav>
    {#each nav as item (item.href)}
      <a href={item.href} class:active={isActive(item.href)}>
        <item.icon size={16} />
        <span>{item.label}</span>
        {#if item.href === "/" && attentionCount > 0}
          <span class="count" title="{attentionCount} need attention">{attentionCount}</span>
        {/if}
      </a>
    {/each}
  </nav>

  <div class="runs">
    {#each sections as section (section.key)}
      {#if section.runs.length > 0}
        <div class="section-head">{section.label}</div>
        {#each section.runs as run (run.id)}
          {@const tone = statusTone(run.status)}
          <a class="run fade-in" href="/runs/{run.id}" class:active={path === `/runs/${run.id}`}>
            <StatusIcon status={run.status} size={14} />
            <span class="run-main">
              <span class="title truncate">{run.title}</span>
              <span class="meta truncate">
                {#if tone === "attention" || tone === "failed"}
                  <span class={tone}>{STATUS_LABEL[run.status]}</span> ·
                {/if}
                {run.repoName} · {ago(run.updatedAt)}
              </span>
            </span>
          </a>
        {/each}
      {/if}
    {/each}
    {#if runs.loaded && sections.every((s) => s.runs.length === 0)}
      <div class="idle">
        <Moon size={16} />
        <span>All quiet. Nothing needs you right now.</span>
      </div>
    {/if}
  </div>

  <div class="foot">
    <button class="ghost small theme" onclick={cycleTheme} title="Theme: {THEME_LABEL[theme.pref]} (click to change)">
      {#if theme.pref === "system"}<Monitor size={14} />{:else if theme.pref === "light"}<Sun size={14} />{:else}<Moon
          size={14}
        />{/if}
      <span>{THEME_LABEL[theme.pref]}</span>
    </button>
  </div>
</aside>

<style>
  .sidebar {
    width: var(--sidebar-w);
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    background: var(--bg-sidebar);
    border-right: 1px solid var(--border);
    min-height: 0;
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 16px 16px 14px;
  }
  .logo {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border-radius: 7px;
    color: #fff;
    background: linear-gradient(135deg, #7c85f0 0%, #5e6ad2 55%, #4a3fb5 100%);
    box-shadow:
      0 1px 2px rgba(0, 0, 0, 0.2),
      inset 0 1px 0 rgba(255, 255, 255, 0.25);
  }
  .name {
    font-weight: 650;
    font-size: 14px;
    letter-spacing: -0.01em;
  }
  .new-run {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0 10px 10px;
    height: 32px;
    padding: 0 10px;
    border-radius: var(--radius-sm);
    background: var(--bg-elev);
    border: 1px solid var(--border-strong);
    box-shadow: var(--shadow-xs);
    color: var(--text);
    font-weight: 500;
    transition: background-color var(--dur-fast) var(--ease);
  }
  .new-run :global(svg) {
    color: var(--accent);
  }
  .new-run kbd {
    margin-left: auto;
  }
  .new-run:hover,
  .new-run.active {
    background: var(--bg-hover);
    text-decoration: none;
  }
  nav {
    display: flex;
    flex-direction: column;
    gap: 1px;
    padding: 0 10px 12px;
  }
  nav a {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 30px;
    padding: 0 10px;
    border-radius: var(--radius-sm);
    color: var(--text-dim);
    font-weight: 500;
    transition:
      background-color var(--dur-fast) var(--ease),
      color var(--dur-fast) var(--ease);
  }
  nav a :global(svg) {
    color: var(--text-faint);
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
  nav a.active :global(svg) {
    color: var(--accent);
  }
  .count {
    margin-left: auto;
    min-width: 18px;
    text-align: center;
    background: var(--warn-bg);
    color: var(--warn);
    font-size: 11px;
    font-weight: 600;
    border-radius: var(--radius-full);
    padding: 0 6px;
    line-height: 18px;
  }
  .runs {
    flex: 1;
    overflow-y: auto;
    padding: 4px 10px 12px;
    border-top: 1px solid var(--border);
  }
  .section-head {
    padding: 12px 10px 6px;
    font-size: 11px;
    font-weight: 600;
    color: var(--text-faint);
  }
  .run {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 6px 10px;
    border-radius: var(--radius-sm);
    color: var(--text);
    min-width: 0;
    transition: background-color var(--dur-fast) var(--ease);
  }
  .run :global(.status-icon) {
    margin-top: 2px;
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
    font-weight: 500;
  }
  .meta {
    font-size: 11.5px;
    color: var(--text-faint);
  }
  .meta .attention {
    color: var(--warn);
  }
  .meta .failed {
    color: var(--err);
  }
  .idle {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    padding: 28px 16px;
    text-align: center;
    color: var(--text-faint);
    font-size: 12px;
  }
  .foot {
    padding: 8px 10px;
    border-top: 1px solid var(--border);
  }
  .theme {
    color: var(--text-faint);
  }
</style>
