<script lang="ts">
  import { dismiss, toasts } from "$lib/toast.svelte";
</script>

<div class="toasts">
  {#each toasts as t (t.id)}
    <div class="toast {t.kind}" role="status">
      <span class="msg">{t.message}</span>
      <button class="ghost small" onclick={() => dismiss(t.id)} aria-label="Dismiss">✕</button>
    </div>
  {/each}
</div>

<style>
  .toasts {
    position: fixed;
    right: 16px;
    bottom: 16px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    z-index: 1000;
    max-width: 440px;
  }
  .toast {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    padding: 9px 10px 9px 12px;
    border-radius: var(--radius);
    background: var(--bg-elev-2);
    border: 1px solid var(--border-strong);
    border-left-width: 3px;
    box-shadow: 0 6px 24px rgba(0, 0, 0, 0.4);
  }
  .toast.error {
    border-left-color: var(--err);
  }
  .toast.success {
    border-left-color: var(--ok);
  }
  .toast.info {
    border-left-color: var(--accent);
  }
  .msg {
    flex: 1;
    white-space: pre-wrap;
    word-break: break-word;
  }
</style>
