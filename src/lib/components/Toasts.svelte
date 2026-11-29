<script lang="ts">
  import { CircleCheck, CircleX, Info, X } from "@lucide/svelte";
  import { dismiss, toasts } from "$lib/toast.svelte";
</script>

<div class="toasts">
  {#each toasts as t (t.id)}
    <div class="toast {t.kind} fade-in" role="status">
      <span class="kind">
        {#if t.kind === "error"}<CircleX size={15} />{:else if t.kind === "success"}<CircleCheck size={15} />{:else}<Info size={15} />{/if}
      </span>
      <span class="msg">{t.message}</span>
      <button class="icon-btn small" onclick={() => dismiss(t.id)} aria-label="Dismiss"><X size={13} /></button>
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
    padding: 10px 8px 10px 12px;
    border-radius: var(--radius);
    background: var(--bg-elev);
    border: 1px solid var(--border-strong);
    box-shadow: var(--shadow-lg);
  }
  .kind {
    display: inline-flex;
    margin-top: 2px;
    color: var(--info);
  }
  .error .kind {
    color: var(--err);
  }
  .success .kind {
    color: var(--ok);
  }
  .msg {
    flex: 1;
    padding-top: 3px;
    white-space: pre-wrap;
    word-break: break-word;
  }
</style>
