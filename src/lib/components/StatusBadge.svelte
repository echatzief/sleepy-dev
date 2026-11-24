<script lang="ts">
  import { STATUS_LABEL, statusTone } from "$lib/format";
  import type { RunStatus } from "$lib/types";

  let { status }: { status: RunStatus } = $props();
  const tone = $derived(statusTone(status));
</script>

<span class="pill {tone}">
  {#if tone === "working"}<span class="spinner"></span>{/if}
  {STATUS_LABEL[status]}
</span>

<style>
  .spinner {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    border: 1.5px solid currentColor;
    border-right-color: transparent;
    animation: spin 0.9s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
