<script lang="ts">
  import type { Snippet } from "svelte";

  // Popover anchored to its trigger. Closes on outside click, Escape, or when an item calls `close`.
  let {
    trigger,
    children,
    align = "left",
    open = $bindable(false),
  }: {
    trigger: Snippet<[{ toggle: () => void; open: boolean }]>;
    children: Snippet<[{ close: () => void }]>;
    align?: "left" | "right";
    open?: boolean;
  } = $props();

  let root = $state<HTMLElement>();

  const toggle = () => (open = !open);
  const close = () => (open = false);

  function onclick(e: MouseEvent) {
    if (open && root && !root.contains(e.target as Node)) close();
  }
  function onkeydown(e: KeyboardEvent) {
    if (open && e.key === "Escape") close();
  }
</script>

<svelte:window {onclick} {onkeydown} />

<div class="dropdown" bind:this={root}>
  {@render trigger({ toggle, open })}
  {#if open}
    <div class="menu {align}" role="menu">
      {@render children({ close })}
    </div>
  {/if}
</div>

<style>
  .dropdown {
    position: relative;
    display: inline-flex;
  }
  .menu {
    position: absolute;
    top: calc(100% + 6px);
    z-index: 50;
    min-width: 200px;
    padding: 4px;
    display: flex;
    flex-direction: column;
    gap: 1px;
    background: var(--bg-elev);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius);
    box-shadow: var(--shadow-lg);
    animation: fade-in var(--dur-fast) var(--ease) both;
  }
  .menu.left {
    left: 0;
  }
  .menu.right {
    right: 0;
  }
  .menu :global(.menu-item) {
    justify-content: flex-start;
    width: 100%;
    height: 30px;
    padding: 0 10px;
    border: none;
    background: transparent;
    box-shadow: none;
    font-weight: 400;
    color: var(--text);
  }
  .menu :global(.menu-item:hover:not(:disabled)) {
    background: var(--bg-hover);
  }
  .menu :global(.menu-item.danger) {
    color: var(--err);
  }
  .menu :global(.menu-item.danger:hover:not(:disabled)) {
    background: var(--err-bg);
  }
  .menu :global(.menu-sep) {
    height: 1px;
    margin: 4px 2px;
    background: var(--border);
  }
</style>
