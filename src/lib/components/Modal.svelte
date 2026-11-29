<script lang="ts">
  import type { Snippet } from "svelte";
  import { X } from "@lucide/svelte";

  let {
    title,
    onclose,
    children,
    footer,
    width = "560px",
  }: { title: string; onclose: () => void; children: Snippet; footer?: Snippet; width?: string } = $props();

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Escape") onclose();
  }
</script>

<svelte:window {onkeydown} />

<div class="backdrop">
  <div class="modal card" style:width role="dialog" aria-modal="true" aria-label={title}>
    <div class="card-head">
      <h2>{title}</h2>
      <span class="spacer"></span>
      <button class="icon-btn small" onclick={onclose} aria-label="Close"><X size={15} /></button>
    </div>
    <div class="body">{@render children()}</div>
    {#if footer}
      <div class="foot">{@render footer()}</div>
    {/if}
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    background: var(--overlay);
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 500;
    animation: fade-in-plain var(--dur) var(--ease) both;
  }
  .modal {
    animation: modal-in var(--dur) var(--ease) both;
    border-radius: var(--radius-lg);
    max-width: calc(100vw - 48px);
    max-height: calc(100vh - 48px);
    display: flex;
    flex-direction: column;
    box-shadow: var(--shadow-lg);
  }
  @keyframes modal-in {
    from {
      opacity: 0;
      transform: translateY(6px) scale(0.98);
    }
  }
  @keyframes fade-in-plain {
    from {
      opacity: 0;
    }
  }
  .body {
    padding: 18px;
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .foot {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    padding: 12px 18px;
    border-top: 1px solid var(--border);
  }
</style>
