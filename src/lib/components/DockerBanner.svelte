<script lang="ts">
  import { RefreshCw, TriangleAlert } from "@lucide/svelte";
  import { checkDocker, docker } from "$lib/stores.svelte";
</script>

{#if docker.status && !docker.status.available}
  <div class="banner">
    <TriangleAlert size={15} />
    <strong>Docker is unavailable</strong>
    <span class="truncate dim" title={docker.status.error ?? ""}>
      {docker.status.error ?? "Start Docker Desktop to run agents."}
    </span>
    <span class="spacer"></span>
    <button class="small" onclick={checkDocker} disabled={docker.checking}>
      <RefreshCw size={12} class={docker.checking ? "spin" : ""} />
      {docker.checking ? "Checking…" : "Retry"}
    </button>
  </div>
{/if}

<style>
  .banner {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 20px;
    background: var(--err-bg);
    border-bottom: 1px solid var(--err-border);
    color: var(--err);
    min-width: 0;
    font-size: 12.5px;
  }
  .banner .dim {
    min-width: 0;
  }
</style>
